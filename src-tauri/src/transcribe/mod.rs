//! Text of audio and video files (docs/transcribe.md): a queue worked off one file at a time by the
//! model of dictation. `media` gives the sound, `cut` the pieces, `dictation::engine` the words.
//! The transcripts live in memory until the app quits; nothing is written unless the user saves it.

mod cut;
#[cfg(windows)]
mod drop;
mod media;
#[cfg(windows)]
mod media_win;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager};

use crate::dictation::{engine, polish, session};
use crate::model::*;
use crate::{events, i18n_native, logx, picker, settings};
use cut::Cutter;
use media::Media;

#[cfg(windows)]
pub use drop::accept_drops;
#[cfg(target_os = "macos")]
pub use media::Blocks;

#[cfg(target_os = "macos")]
use crate::mac::media::Awake;

/// Elsewhere the page asks for them itself: [`transcribe_drop`].
#[cfg(not(windows))]
pub fn accept_drops(_: &AppHandle, _: &tauri::WebviewWindow) {}

struct Job {
    path: PathBuf,
    view: Transcript,
    /// What the text was made of.
    source: Option<Source>,
}

/// The same file with the same settings gives the same text.
#[derive(Clone, PartialEq)]
struct Source {
    bytes: u64,
    modified: SystemTime,
    settings: DictationSettings,
}

impl Source {
    fn of(app: &AppHandle, path: &Path) -> Option<Source> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Source { bytes: meta.len(), modified: meta.modified().ok()?, settings: settings::get(app).dictation })
    }
}

fn waits(t: &Transcript) -> bool {
    matches!(t.state, TranscriptState::Queued | TranscriptState::Running)
}

struct Queue {
    jobs: Vec<Job>,
    last_id: u32,
    /// The thread that works it off exists.
    working: bool,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue { jobs: Vec::new(), last_id: 0, working: false });

/// Puts files into the queue; a file that already waits there is not taken twice.
pub fn add(app: &AppHandle, paths: Vec<PathBuf>) {
    for path in paths {
        let view = {
            let mut q = QUEUE.lock();
            if q.jobs.iter().any(|j| j.path == path && waits(&j.view)) {
                continue;
            }
            q.push(path, None, false)
        };
        events::transcribe_changed(app, &view);
    }
    start(app);
}

/// An AI agent asks for a file. `false` = it is there already: it waits, or its text is ready and
/// neither the file nor the settings of recognition have changed since.
pub fn add_for_agent(app: &AppHandle, path: PathBuf) -> (u32, bool) {
    let source = Source::of(app, &path);
    let view = {
        let mut q = QUEUE.lock();
        let ready = |j: &Job| j.view.state == TranscriptState::Done && source.is_some() && j.source == source;
        if let Some(j) = q.jobs.iter().rev().find(|j| j.path == path && (waits(&j.view) || ready(j))) {
            return (j.view.id, false);
        }
        q.push(path, source, true)
    };
    events::transcribe_changed(app, &view);
    start(app);
    (view.id, true)
}

/// A file and how many are to be worked off before it; without the text it is cheap to ask often.
pub fn look(id: u32, text: bool) -> Option<(Transcript, usize)> {
    let q = QUEUE.lock();
    let at = q.jobs.iter().position(|j| j.view.id == id)?;
    let t = &q.jobs[at].view;
    let before = |(i, j): &(usize, &Job)| *i != at && (j.view.state == TranscriptState::Running || (*i < at && j.view.state == TranscriptState::Queued));
    let ahead = if t.state == TranscriptState::Queued { q.jobs.iter().enumerate().filter(before).count() } else { 0 };
    let segments = if text { t.segments.clone() } else { Vec::new() };
    Some((Transcript { segments, name: t.name.clone(), ..*t }, ahead))
}

/// The agent does not need it any more: the file stays in the list, the work ends after the
/// current piece.
pub fn stop(app: &AppHandle, id: u32) {
    change_if(app, id, waits, |t| {
        t.state = TranscriptState::Error;
        t.error = Some(TranscriptError::Stopped);
    });
}

impl Queue {
    fn push(&mut self, path: PathBuf, source: Option<Source>, from_agent: bool) -> Transcript {
        self.last_id += 1;
        let view = Transcript {
            id: self.last_id,
            name: path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(),
            state: TranscriptState::Queued,
            done_ms: 0,
            duration_ms: 0,
            error: None,
            segments: Vec::new(),
            from_agent,
        };
        self.jobs.push(Job { path, view: view.clone(), source });
        view
    }
}

/// A file is being worked on or waits.
pub fn busy() -> bool {
    QUEUE.lock().working
}

fn start(app: &AppHandle) {
    {
        let mut q = QUEUE.lock();
        if q.working || !q.jobs.iter().any(|j| j.view.state == TranscriptState::Queued) {
            return;
        }
        q.working = true;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-transcribe".into()).spawn(move || work(&app));
    if let Err(e) = spawned {
        QUEUE.lock().working = false;
        logx::warn("transcribe", &format!("thread: {e}"));
    }
}

fn work(app: &AppHandle) {
    let _awake = Awake::new();
    loop {
        let next = {
            let mut q = QUEUE.lock();
            let job = q.jobs.iter().find(|j| j.view.state == TranscriptState::Queued).map(|j| (j.view.id, j.path.clone(), j.view.from_agent));
            // Decided under the lock: a file added now either is seen here or starts a new thread.
            q.working = job.is_some();
            job
        };
        let Some((id, path, for_agent)) = next else { break };
        let source = Source::of(app, &path);
        if !change_if(app, id, |t| t.state == TranscriptState::Queued, |t| t.state = TranscriptState::Running) {
            continue; // removed or stopped this very moment
        }
        if let Some(job) = QUEUE.lock().jobs.iter_mut().find(|j| j.view.id == id) {
            job.source = source;
        }
        // A decoder that trips over a broken file costs that file only.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| transcribe(app, id, &path)))
            .unwrap_or(Err(TranscriptError::Damaged));
        let there = change(app, id, |t| {
            t.error = result.err();
            // What was recognised before a file broke off is worth keeping.
            let broken = t.error.is_some_and(|e| e != TranscriptError::Damaged || t.segments.is_empty());
            t.state = if broken { TranscriptState::Error } else { TranscriptState::Done };
        });
        if let Err(e) = result {
            logx::warn("transcribe", &format!("{e:?}"));
        }
        // An agent tells the user itself.
        if there && !for_agent && result != Err(TranscriptError::NoModel) && !window_visible(app) {
            picker::hud::show(app, HudKind::TranscriptReady, None);
        }
    }
}

/// Changes the job that is being worked on; `false` = the user has removed it, or an agent has
/// stopped it.
fn change(app: &AppHandle, id: u32, f: impl FnOnce(&mut Transcript)) -> bool {
    change_if(app, id, |t| t.state == TranscriptState::Running, f)
}

/// Changes a job and tells the window.
fn change_if(app: &AppHandle, id: u32, is: impl Fn(&Transcript) -> bool, f: impl FnOnce(&mut Transcript)) -> bool {
    let view = {
        let mut q = QUEUE.lock();
        let Some(job) = q.jobs.iter_mut().find(|j| j.view.id == id && is(&j.view)) else { return false };
        f(&mut job.view);
        job.view.clone()
    };
    events::transcribe_changed(app, &view);
    true
}

/// Blocking. `Ok` also when the job was removed or stopped meanwhile.
fn transcribe(app: &AppHandle, id: u32, path: &Path) -> Result<(), TranscriptError> {
    if !engine::is_ready(app) {
        return Err(TranscriptError::NoModel);
    }
    let mut media = Media::open(path)?;
    change(app, id, |t| t.duration_ms = media.duration_ms());
    let mut cutter = Cutter::default();
    let mut more = true;
    let mut broken = false;
    // Without it the model would be unloaded between two pieces (`unload_after_min = 0`).
    let mut held = None;
    let mut heard = false;
    while more || !cutter.buf.is_empty() {
        while more && !cutter.full() {
            more = media.next(&mut cutter.buf).unwrap_or_else(|e| {
                logx::warn("transcribe", &format!("the file broke off: {e}"));
                broken = true;
                false
            });
        }
        let piece = cutter.take();
        let done_ms = cutter.position_ms();
        let mut segment = None;
        if let Some(piece) = piece {
            // The microphone goes first: dictation must not wait for an hour of video.
            while session::busy() {
                std::thread::sleep(Duration::from_millis(200));
            }
            drop(held.replace(engine::hold(app).map_err(failure)?));
            segment = match engine::transcribe(app, &piece.samples) {
                Ok(r) => {
                    let text = clean(&r.text, &settings::get(app).dictation);
                    (!text.is_empty()).then_some(TranscriptSegment { start_ms: piece.start_ms, end_ms: piece.end_ms, text })
                }
                Err(DictationErrorCode::NoSpeech) => None,
                Err(e) => return Err(failure(e)),
            };
        }
        heard |= segment.is_some();
        let there = change(app, id, |t| {
            t.done_ms = done_ms;
            t.segments.extend(segment);
        });
        if !there {
            return Ok(());
        }
    }
    match (broken, heard) {
        (true, _) => Err(TranscriptError::Damaged),
        (false, false) => Err(TranscriptError::NoSpeech),
        (false, true) => Ok(()),
    }
}

fn failure(e: DictationErrorCode) -> TranscriptError {
    match e {
        DictationErrorCode::NoModel => TranscriptError::NoModel,
        _ => TranscriptError::ModelFailed,
    }
}

/// The text rules of dictation, without the commands: "new line" in a film is something said.
fn clean(text: &str, s: &DictationSettings) -> String {
    let rules = DictationSettings { voice_commands: false, ..s.clone() };
    polish::local(text, &rules).trim().to_string()
}

fn window_visible(app: &AppHandle) -> bool {
    app.get_webview_window(events::SETTINGS).is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

/// While it lives, the computer does not fall asleep (the display may).
/// https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-setthreadexecutionstate
#[cfg(windows)]
struct Awake;

#[cfg(windows)]
impl Awake {
    fn new() -> Awake {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        // SAFETY: a plain call; the state belongs to this thread and ends with it.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Awake
    }
}

#[cfg(windows)]
impl Drop for Awake {
    fn drop(&mut self) {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
        // SAFETY: see `new`.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(not(native))]
struct Awake;

#[cfg(not(native))]
impl Awake {
    fn new() -> Awake {
        Awake
    }
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// What the dialog shows first; everything else is one click away under "All files".
const EXTENSIONS: [&str; 36] = [
    "mp3", "m4a", "aac", "wav", "flac", "ogg", "oga", "opus", "wma", "aif", "aiff", "caf", "amr", "m4b", "mp2", "weba", "ac3", "mka", //
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "3gp", "3g2", "ts", "mts", "m2ts", "mpg", "mpeg", "vob", "flv", "ogv",
];

/// Native dialog for one or more files; what is chosen goes into the queue.
#[tauri::command]
pub async fn transcribe_pick(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_dialog::DialogExt;
    let lang = i18n_native::resolve(settings::get(&app).general.language);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app
        .dialog()
        .file()
        .set_title(i18n_native::tr(lang, i18n_native::Key::PickMediaTitle))
        .add_filter(i18n_native::tr(lang, i18n_native::Key::PickMediaFilter), &EXTENSIONS)
        .add_filter(i18n_native::tr(lang, i18n_native::Key::PickAnyFilter), &["*"]);
    if let Some(win) = app.get_webview_window(events::SETTINGS) {
        dialog = dialog.set_parent(&win);
    }
    dialog.pick_files(move |picked| {
        let _ = tx.send(picked);
    });
    let picked = rx.await.map_err(|_| "failed: dialog closed".to_string())?.unwrap_or_default();
    add(&app, picked.into_iter().filter_map(|f| f.into_path().ok()).collect());
    Ok(())
}

/// macOS: files were dropped on the page, which cannot see where they are. On Windows the page
/// hands them over itself (`drop.rs`).
#[tauri::command]
pub async fn transcribe_drop(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    add(&app, crate::mac::media::dropped());
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    Ok(())
}

/// Every file of this run of the app, in the order they were added.
#[tauri::command]
pub async fn transcribe_list() -> Result<Vec<Transcript>, String> {
    Ok(QUEUE.lock().jobs.iter().map(|j| j.view.clone()).collect())
}

/// Once more from the beginning.
#[tauri::command]
pub async fn transcribe_retry(app: AppHandle, id: u32) -> Result<(), String> {
    let ended = |t: &Transcript| matches!(t.state, TranscriptState::Done | TranscriptState::Error);
    let again = change_if(&app, id, ended, |t| {
        *t = Transcript { state: TranscriptState::Queued, done_ms: 0, error: None, segments: Vec::new(), from_agent: false, ..t.clone() };
    });
    if !again {
        return Err("not_found: no such file".into());
    }
    start(&app);
    Ok(())
}

/// Forgets a file; one that is being worked on stops after the current piece.
#[tauri::command]
pub async fn transcribe_remove(id: u32) -> Result<(), String> {
    QUEUE.lock().jobs.retain(|j| j.view.id != id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_gives_no_commands() {
        let s = DictationSettings { voice_commands: true, ..Default::default() };
        assert!(polish::local("Привет, новая строка, как дела", &s).contains('\n'));
        assert!(!clean("Привет, новая строка, как дела", &s).contains('\n'));
    }

    /// Every sample is two seconds of a 440 Hz tone (tests/media/README.md).
    fn hear(name: &str) -> Result<(i64, usize), TranscriptError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(name);
        let mut media = Media::open(&path)?;
        let mut out = Vec::new();
        while media.next(&mut out).unwrap() {}
        let crossings = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let hz = crossings * 16_000 / out.len().max(1);
        assert!((425..455).contains(&hz), "{name}: {hz} Hz");
        assert!((1_900..2_200).contains(&(out.len() / 16)), "{name}: {} ms", out.len() / 16);
        Ok((media.duration_ms(), hz))
    }

    #[test]
    fn reads_what_people_have() {
        for name in ["a.mp3", "a.m4a", "voice.ogg", "a.webm", "a.mkv", "a.flac", "a.wav"] {
            let (ms, _) = hear(name).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!((1_900..2_200).contains(&ms), "{name}: {ms} ms");
        }
    }

    #[test]
    fn says_why_a_file_has_no_text() {
        assert_eq!(hear("mute.mp4"), Err(TranscriptError::NoAudio));
        assert_eq!(hear("README.md"), Err(TranscriptError::Unsupported));
        assert_eq!(hear("nothing.mp3"), Err(TranscriptError::Unreadable));
    }

    /// Windows N and some servers have no Media Foundation: there is nothing to test there.
    #[test]
    #[cfg(windows)]
    fn windows_reads_the_rest() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
        if media_win::open(&dir.join("a.wav")).is_err() {
            eprintln!("no Media Foundation here, skipped");
            return;
        }
        for name in ["a.wma", "a.avi"] {
            hear(name).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
        assert_eq!(hear("mute.mp4"), Err(TranscriptError::NoAudio));
    }
}
