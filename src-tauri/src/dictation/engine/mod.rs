//! Speech recognition: model catalog, downloads, loaded engine, streaming.
//! See docs/dictation.md.
//!
//! ```text
//! session ── open_stream / transcribe ──▶ mod (which model, when) ──▶ host ══ pipes ══▶ worker
//!                                                                      worker: vad + stream
//!                                                                      + sherpa | ort_nemo
//! ```
//! One model is loaded at a time, in a process of its own (`worker` says why); TinyASR runs on
//! a thread of the app (`inside`), behind the same `host::Worker`. A thread here
//! owns everything that happens by itself: status events, unloading, reacting to settings.

pub mod catalog;
mod catalog_data;
mod download;
mod features;
pub mod files;
mod gpu;
mod host;
mod inside;
pub use inside::likely;
pub mod models;
mod ort_nemo;
mod proto;
mod sherpa;
mod stream;
mod tiny;
mod vad;
mod wire;
pub mod worker;

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod load_test;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager};

use crate::model::*;
use crate::{events, i18n_native, logx, settings};
use catalog::Arch;
use host::{HostStream, State, Worker};
use wire::LoadSpec;

/// Recognition result; `text` is as the model gave it (rules run later, in `polish`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SttResult {
    pub text: String,
    pub ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamUpdate {
    /// Text that will not change any more (grows only).
    pub committed: String,
    /// The current guess after it, with the space between them when one is due.
    pub tentative: String,
}

/// Live recognition of one dictation. True streaming models decode as audio comes; the other
/// models are fed by voice-activity segments (a segment is committed at a pause).
pub trait SttStream: Send {
    /// 16 kHz mono; may block while decoding (called on the session's worker, not on audio).
    fn accept(&mut self, samples: &[f32]);
    fn update(&mut self) -> StreamUpdate;
    /// Decode the rest and return the whole text.
    fn finish(self: Box<Self>) -> Result<SttResult, DictationErrorCode>;
}

#[derive(Default)]
struct Core {
    worker: Option<Arc<Worker>>,
    /// The video card crashed or hung with this one: it runs on the CPU until the app restarts.
    cpu_only: Option<LoadSpec>,
    last_used: Option<Instant>,
    /// Something was recognised since the model was loaded.
    worked: bool,
}

static CORE: Mutex<Option<Core>> = Mutex::new(None);
static BELL: OnceLock<Sender<Ring>> = OnceLock::new();

enum Ring {
    Status,
    Settings,
    Used,
}

fn ring(r: Ring) {
    if let Some(b) = BELL.get() {
        let _ = b.send(r);
    }
}

fn core<T>(f: impl FnOnce(&mut Core) -> T) -> T {
    f(CORE.lock().get_or_insert_with(Core::default))
}

/// A model that failed is not tried again this soon: one press asks for it several times.
const RETRY_AFTER: Duration = Duration::from_secs(3);
/// `unload_after_min = 0` and the dictation it was loaded for never came.
const UNUSED: Duration = Duration::from_secs(60);

pub fn init(app: &AppHandle) {
    let (tx, rx) = channel();
    if BELL.set(tx).is_err() {
        return;
    }
    settings::subscribe(app, |prev, next| {
        if prev.dictation != next.dictation {
            ring(Ring::Settings);
        }
    });
    let handle = app.clone();
    std::thread::spawn(move || caretaker(&handle, &rx));
    let s = settings::get(app).dictation;
    if s.enabled && s.preload {
        warm(app);
    }
}

/// The active model is downloaded (it may still have to be loaded).
pub fn is_ready(app: &AppHandle) -> bool {
    wanted(app).is_ok()
}

/// Why the active model cannot be used yet: it is on its way, or there is none.
pub fn missing(app: &AppHandle) -> DictationErrorCode {
    let coming = catalog::find(&settings::get(app).dictation.model)
        .is_some_and(|e| matches!(models::state(app, e), SttModelState::Downloading | SttModelState::Verifying));
    if coming { DictationErrorCode::ModelLoading } else { DictationErrorCode::NoModel }
}

/// Start loading the active model in the background (called when a dictation starts).
pub fn warm(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = ready(&app);
    });
}

/// Keeps the loaded model in memory while it lives.
pub struct Held {
    _worker: Arc<Worker>,
}

/// Blocking: loads the model if needed.
pub fn hold(app: &AppHandle) -> Result<Held, DictationErrorCode> {
    ready(app).map(|w| Held { _worker: w })
}

/// Blocking: loads the model if needed, then recognises 16 kHz mono audio.
pub fn transcribe(app: &AppHandle, samples: &[f32]) -> Result<SttResult, DictationErrorCode> {
    let mut s = Stream { app: app.clone(), host: HostStream::open(ready(app)?, false) };
    s.accept(samples);
    s.end()
}

/// Blocking: loads the model if needed, then opens a live stream.
pub fn open_stream(app: &AppHandle) -> Result<Box<dyn SttStream>, DictationErrorCode> {
    Ok(Box::new(Stream { app: app.clone(), host: HostStream::open(ready(app)?, true) }))
}

/// App exit: stop downloads (keeping partial files) and free native handles.
pub fn stop(_app: &AppHandle) {
    models::stop();
    unload();
}

/// Let go of the model and its process; the next dictation loads them again.
pub fn release(_app: &AppHandle) {
    unload();
}

fn unload() -> Option<Arc<Worker>> {
    // Closed outside the lock: closing reports the status, which takes it.
    let worker = core(|c| c.worker.take());
    if let Some(w) = &worker {
        w.close();
    }
    worker
}

struct Stream {
    app: AppHandle,
    host: HostStream,
}

impl Stream {
    fn end(&mut self) -> Result<SttResult, DictationErrorCode> {
        let mut result = self.host.finish();
        if result == Err(DictationErrorCode::ModelFailed) {
            // The process died with the speech in it: once more, without the video card. (Or the
            // user freed the memory meanwhile: then simply once more.)
            if matches!(self.host.worker.state(), State::Failed(_)) {
                avoid_gpu(&self.host.worker.spec);
            }
            let samples = std::mem::take(&mut self.host.samples);
            let started = Instant::now();
            self.host = HostStream::open(ready(&self.app)?, false);
            self.host.accept(&samples);
            result = self.host.finish().map(|(text, _)| (text, started.elapsed().as_millis() as i64));
        }
        core(|c| {
            c.last_used = Some(Instant::now());
            c.worked = true;
        });
        match result? {
            (text, _) if text.is_empty() => Err(DictationErrorCode::NoSpeech),
            (text, ms) => Ok(SttResult { text, ms }),
        }
    }
}

impl SttStream for Stream {
    fn accept(&mut self, samples: &[f32]) {
        self.host.accept(samples);
    }

    fn update(&mut self) -> StreamUpdate {
        self.host.update()
    }

    fn finish(mut self: Box<Self>) -> Result<SttResult, DictationErrorCode> {
        self.end()
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // The caretaker looks again when the stream is gone (`unload_after_min = 0`).
        ring(Ring::Used);
    }
}

fn avoid_gpu(spec: &LoadSpec) {
    if spec.device != DictationDevice::Cpu {
        core(|c| c.cpu_only = Some(spec.clone()));
    }
}

/// Folder of the runtime files that ship with the app.
fn resources(app: &AppHandle) -> PathBuf {
    app.path().resource_dir().unwrap_or_default().join("stt")
}

/// What should be loaded, by the settings.
fn wanted(app: &AppHandle) -> Result<LoadSpec, DictationErrorCode> {
    let all = settings::get(app);
    let interface = match i18n_native::resolve(all.general.language) {
        i18n_native::Lang::Ru => "ru",
        i18n_native::Lang::En => "en",
    };
    let s = all.dictation;
    let entry = catalog::find(&s.model).ok_or(DictationErrorCode::NoModel)?;
    let dir = files::ready_dir(app, entry.id).ok_or(DictationErrorCode::NoModel)?;
    Ok(spec(entry, dir, &s, interface, &resources(app)))
}

fn spec(entry: &catalog::Entry, dir: PathBuf, s: &DictationSettings, interface: &str, res: &Path) -> LoadSpec {
    LoadSpec {
        arch: format!("{:?}", entry.arch),
        dir,
        language: language(entry, &s.language, interface),
        // TinyASR has nothing to move to the video card, so nothing to reload either.
        device: if entry.arch == Arch::TinyAsr { DictationDevice::Cpu } else { s.device },
        threads: s.threads,
        // Only the models that listen to it: a change must not reload the others.
        vocabulary: if matches!(entry.arch, Arch::Qwen3 | Arch::Transducer | Arch::TinyAsr) { s.vocabulary.clone() } else { Vec::new() },
        directml_dir: res.join("directml"),
        vad: res.join("silero_vad.onnx"),
    }
}

/// `""` = the model decides. Canary and Cohere cannot: they get the
/// language of the interface.
fn language(entry: &catalog::Entry, setting: &str, interface: &str) -> String {
    let code = setting.split('-').next().unwrap_or_default();
    if entry.arch == Arch::TinyAsr && !entry.files.iter().any(|f| f.name == "tinylid.bin.gz") {
        // Without the detector: some of these files name languages the model is not made for.
        entry.languages[0].to_string()
    } else if !entry.takes_language {
        String::new()
    } else if code != "auto" && !code.is_empty() {
        code.to_string()
    } else if matches!(entry.arch, Arch::Canary | Arch::Cohere) {
        let pick = [interface, "en"].into_iter().find(|l| entry.languages.contains(l));
        pick.or(entry.languages.first().copied()).unwrap_or("en").to_string()
    } else {
        String::new()
    }
}

/// The worker for the current settings, started if needed (it may still be loading).
fn ensure(app: &AppHandle) -> Result<Arc<Worker>, DictationErrorCode> {
    let spec = wanted(app)?;
    let (worker, old) = core(|c| {
        let spec = if c.cpu_only.as_ref() == Some(&spec) { host::on_cpu(&spec) } else { spec };
        if let Some(w) = c.worker.as_ref().filter(|w| w.spec == spec) {
            // One that had loaded and died later starts again at once: the speech is waiting.
            let hopeless = |t: Instant| t.elapsed() < RETRY_AFTER && w.state() != State::Closed && !w.was_ready();
            if w.ended().is_none_or(hopeless) {
                return (w.clone(), None);
            }
        }
        let w = Arc::new(Worker::start(spec, host::launch, || ring(Ring::Status)));
        c.worked = false;
        c.last_used = Some(Instant::now());
        (w.clone(), c.worker.replace(w))
    });
    if let Some(old) = old {
        retire(old);
    }
    ring(Ring::Status);
    Ok(worker)
}

/// A worker nobody needs any more: a dictation in progress keeps it until it ends.
fn retire(w: Arc<Worker>) {
    if w.state() == State::Loading || Arc::strong_count(&w) == 1 {
        w.close();
    }
}

/// Blocks until the active model is loaded.
fn ready(app: &AppHandle) -> Result<Arc<Worker>, DictationErrorCode> {
    // More than one turn: the settings may change while it loads, or the video card may fail.
    for _ in 0..4 {
        let w = ensure(app)?;
        match w.wait_ready() {
            State::Ready(_) => {
                core(|c| c.last_used = Some(Instant::now()));
                return Ok(w);
            }
            State::Closed | State::Loading => {}
            State::Failed(why) => {
                let gpu = w.spec.device != DictationDevice::Cpu && w.spec.arch().is_some_and(Arch::gpu);
                if !gpu || !matches!(why, "crashed" | "timeout" | "out_of_memory") {
                    return Err(DictationErrorCode::ModelFailed);
                }
                logx::warn("dictation", "trying the CPU");
                avoid_gpu(&w.spec);
            }
        }
    }
    Err(DictationErrorCode::ModelFailed)
}

fn status() -> SttEngineStatus {
    static GPU: OnceLock<Option<String>> = OnceLock::new();
    let gpu_name = GPU.get_or_init(|| gpu::best().map(|a| a.name)).clone();
    let (worker, forced) = core(|c| (c.worker.clone(), c.cpu_only.clone()));
    let mut s = SttEngineStatus {
        state: SttEngineState::Unloaded,
        model: None,
        device: None,
        gpu_name,
        gpu_fallback: false,
        load_ms: 0,
        error: None,
    };
    let Some(w) = worker else { return s };
    // The folder of a model is named by its id, wherever it lies.
    s.model = catalog::CATALOG
        .iter()
        .find(|e| w.spec.dir.ends_with(e.id))
        .map(|e| e.id.to_string());
    match w.state() {
        State::Loading => s.state = SttEngineState::Loading,
        State::Closed => {
            s.model = None;
        }
        State::Failed(why) => {
            s.state = SttEngineState::Error;
            s.error = Some(why.into());
        }
        State::Ready(p) => {
            s.state = SttEngineState::Ready;
            s.device = Some(if p.gpu { DictationDevice::Gpu } else { DictationDevice::Cpu });
            s.gpu_fallback = p.gpu_fallback || forced.is_some_and(|f| host::on_cpu(&f) == w.spec);
            s.load_ms = w.load_ms();
        }
    }
    s
}

/// When to unload, counted from the last use; `None` = never.
fn idle_limit(s: &DictationSettings, worked: bool) -> Option<Duration> {
    match s.unload_after_min {
        ..=-1 => None,
        0 if worked => Some(Duration::ZERO),
        0 if s.preload => None,
        0 => Some(UNUSED),
        n => Some(Duration::from_secs(n as u64 * 60)),
    }
}

fn caretaker(app: &AppHandle, bell: &Receiver<Ring>) {
    let mut sent: Option<SttEngineStatus> = None;
    let mut wait = Duration::from_secs(3600);
    loop {
        match bell.recv_timeout(wait) {
            Ok(Ring::Settings) => follow_settings(app),
            Ok(Ring::Status | Ring::Used) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        wait = unload_idle(app);
        let now = status();
        if sent.as_ref() != Some(&now) {
            events::dictation_engine(app, &now);
            sent = Some(now);
        }
    }
}

fn follow_settings(app: &AppHandle) {
    let s = settings::get(app).dictation;
    let spec = wanted(app).ok().filter(|_| s.enabled);
    let old = core(|c| {
        let stale = c.worker.as_ref().is_some_and(|w| {
            let same = |spec: &LoadSpec| *spec == w.spec || host::on_cpu(spec) == w.spec && c.cpu_only.as_ref() == Some(spec);
            !spec.as_ref().is_some_and(same)
        });
        if stale { c.worker.take() } else { None }
    });
    if let Some(w) = old {
        retire(w);
    }
    if s.preload && spec.is_some() {
        warm(app);
    }
}

/// Unloads a model nobody has used for long enough; returns when to look again.
fn unload_idle(app: &AppHandle) -> Duration {
    const FAR: Duration = Duration::from_secs(3600);
    const SOON: Duration = Duration::from_secs(5);
    let s = settings::get(app).dictation;
    let (old, wait) = core(|c| {
        let Some(w) = &c.worker else { return (None, FAR) };
        let Some(limit) = idle_limit(&s, c.worked) else { return (None, FAR) };
        // A stream or somebody waiting for the model holds it.
        if Arc::strong_count(w) > 1 || w.state() == State::Loading {
            return (None, SOON);
        }
        if matches!(w.state(), State::Failed(_)) {
            return (None, FAR);
        }
        let idle = c.last_used.map_or(Duration::ZERO, |t| t.elapsed());
        match limit.checked_sub(idle) {
            Some(left) if !left.is_zero() => (None, left),
            _ => (c.worker.take(), FAR),
        }
    });
    if let Some(w) = old {
        w.close();
    }
    wait
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// What is loaded and where it runs.
#[tauri::command]
pub async fn dictation_engine_status(_app: AppHandle) -> Result<SttEngineStatus, String> {
    Ok(status())
}

/// Load the active model now.
#[tauri::command]
pub async fn dictation_engine_load(app: AppHandle) -> Result<SttEngineStatus, String> {
    let loaded = tauri::async_runtime::spawn_blocking(move || ready(&app).map(|_| ())).await.map_err(|e| e.to_string())?;
    match loaded {
        Err(DictationErrorCode::NoModel) => Err("no_model".into()),
        // Why it failed is in the status.
        _ => Ok(status()),
    }
}

/// Free the memory. Returns when the process has let go of the model files, so that they can be
/// deleted.
#[tauri::command]
pub async fn dictation_engine_unload(_app: AppHandle) -> Result<(), String> {
    let gone = || unload().inspect(|w| w.wait_gone(Duration::from_secs(3)));
    tauri::async_runtime::spawn_blocking(move || drop(gone())).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(arch: Arch, takes_language: bool) -> catalog::Entry {
        catalog::Entry {
            id: "x",
            name: "x",
            family: SttFamily::Other,
            arch,
            files: &[],
            languages: &["de", "en"],
            language_count: 2,
            takes_language,
            streaming: false,
            punctuation: true,
            recommended: false,
            accuracy: 1,
            speed: 1,
            license: "",
            source_url: "",
            note_en: "",
            note_ru: "",
        }
    }

    #[test]
    fn language_hint() {
        assert_eq!(language(&entry(Arch::Whisper, true), "auto", "ru"), "");
        assert_eq!(language(&entry(Arch::Whisper, true), "ru-RU", "en"), "ru");
        assert_eq!(language(&entry(Arch::Whisper, false), "ru", "en"), "", "an English-only model");
        assert_eq!(language(&entry(Arch::Canary, true), "auto", "ru"), "en", "Russian is not one of its languages");
        assert_eq!(language(&entry(Arch::Canary, true), "de", "ru"), "de");
        assert_eq!(language(&entry(Arch::TinyAsr, false), "auto", "ru"), "de", "a model of one language");
        let tiny = |s: &str| language(catalog::find("tinyasr-en-ru-uk").unwrap(), s, "ru");
        assert_eq!((tiny("auto"), tiny("uk")), (String::new(), "uk".into()));
    }

    #[test]
    fn unloading_follows_the_setting() {
        let s = |unload_after_min, preload| DictationSettings { unload_after_min, preload, ..Default::default() };
        assert_eq!(idle_limit(&s(-1, false), true), None);
        assert_eq!(idle_limit(&s(0, false), true), Some(Duration::ZERO));
        assert_eq!(idle_limit(&s(0, false), false), Some(UNUSED), "loaded, but the dictation was cancelled");
        assert_eq!(idle_limit(&s(0, true), false), None, "preloaded and waiting");
        assert_eq!(idle_limit(&s(10, false), false), Some(Duration::from_secs(600)));
    }
}
