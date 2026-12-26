//! What starts a dictation: keys (sided modifiers too), chords, mouse buttons (docs/dictation.md §5).
//!
//! `grammar` (strings ⇄ triggers) and `engine` (the press automaton) are pure; `native` owns the
//! hooks. Three threads: the hook thread decides, `jobs` does the quick work (mask key, hook
//! set-up, recorder events), `session` runs `session::on_trigger`, which may take its time.

pub(crate) mod engine;
pub(crate) mod grammar;
#[cfg(target_os = "macos")]
use crate::mac::triggers as native;
#[cfg(windows)]
mod native;

use super::{polish, session};
use crate::hotkeys::combo;
use crate::model::*;
use crate::{events, hotkeys, logx, paste, settings};
use engine::{Act, Start};
use grammar::{Code, Trigger};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, OnceLock};
use tauri::AppHandle;

pub(crate) enum Job {
    Act(Act),
    /// Settings or the session changed: bring the hooks up to date.
    Sync,
    /// The key of the service was saved or deleted, or has to be looked for: then as `Sync`.
    Key,
}

/// One call of `session::on_trigger`.
struct Call {
    start: Start,
    pressed: bool,
    held_ms: u64,
    /// [`CANCELS`] when it was queued.
    cancels: u64,
}

#[derive(Default)]
struct Want {
    triggers: Vec<(Trigger, Start)>,
    recording: Option<u64>,
}

pub(crate) static SESSION: AtomicBool = AtomicBool::new(false);
pub(crate) static RECORDING: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);
static WANT: Mutex<Want> = Mutex::new(Want { triggers: Vec::new(), recording: None });
static SYNC: Mutex<()> = Mutex::new(());
static START: Mutex<()> = Mutex::new(());
static APP: OnceLock<AppHandle> = OnceLock::new();
static JOBS: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
static CANCELS: AtomicU64 = AtomicU64::new(0);
static RECORDINGS: AtomicU64 = AtomicU64::new(0);
static HELD_MS: AtomicU64 = AtomicU64::new(0);
/// Without it the keys that change the selection are not ours: they stay with other apps.
static HAS_KEY: AtomicBool = AtomicBool::new(false);

/// Spawn the trigger job + session worker threads on first real use (dictation enabled,
/// session active, or trigger recorder started), so disabled dictation costs zero threads.
fn ensure_started() -> Option<&'static mpsc::Sender<Job>> {
    if let Some(tx) = JOBS.get() {
        return Some(tx);
    }
    let _guard = START.lock();
    if let Some(tx) = JOBS.get() {
        return Some(tx);
    }
    let app = APP.get()?;
    let (jobs_tx, jobs) = mpsc::channel::<Job>();
    let (calls_tx, calls) = mpsc::channel::<Call>();
    let (a, b) = (app.clone(), app.clone());
    let spawned = std::thread::Builder::new()
        .name("liqlip-dictation-jobs".into())
        .spawn(move || jobs.into_iter().for_each(|job| run_job(&a, job, &calls_tx)))
        .and_then(|_| std::thread::Builder::new().name("liqlip-dictation-trigger".into()).spawn(move || run_calls(&b, calls)));
    if let Err(e) = spawned {
        logx::warn("dictation", &format!("trigger threads: {e}"));
        return None;
    }
    let _ = JOBS.set(jobs_tx);
    JOBS.get()
}

/// Install what `settings.dictation.triggers` needs and follow settings changes.
pub fn init(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    let current = settings::get(app).dictation;
    if current.enabled {
        follow(&current);
    }
    settings::subscribe(app, |old, new| {
        let keys = |s: &Settings| {
            let d = &s.dictation;
            // The service too: the edit keys work only with a key saved for it.
            (d.enabled, d.triggers.clone(), d.edit_triggers.clone(), d.polish.provider)
        };
        if keys(old) != keys(new) {
            follow(&new.dictation);
        }
    });
}

/// While a session is active Escape is swallowed and cancels it.
pub fn set_session_active(active: bool) {
    if SESSION.swap(active, Ordering::SeqCst) != active {
        if active {
            let _ = ensure_started();
        }
        schedule(Job::Sync); // Escape needs the keyboard hook even if no trigger does
    }
}

/// While the microphone is on, the next press stops it; while an earlier text is still being
/// worked on it starts a new dictation.
pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::SeqCst);
}

/// How long the trigger whose release is being reported was really down. Measured by the hook, so
/// a slow `on_trigger(.., true)` (opening the microphone) does not make a tap look like a hold.
pub fn held_ms() -> u64 {
    HELD_MS.load(Ordering::SeqCst)
}

/// App exit: remove hooks.
pub fn stop() {
    STOPPED.store(true, Ordering::SeqCst);
    if let Err(e) = sync() {
        logx::warn("dictation", &format!("hooks: {e}"));
    }
}

fn schedule(job: Job) {
    if let Some(tx) = JOBS.get() {
        let _ = tx.send(job);
    }
}

/// A key was saved or deleted.
pub fn key_changed() {
    schedule(Job::Key);
}

/// Dictation keys first: the engine takes the first one that fits.
fn wanted(d: &DictationSettings) -> Vec<(Trigger, Start)> {
    if !d.enabled {
        return Vec::new();
    }
    let all = |list: &[DictationTrigger], edit: bool| -> Vec<_> {
        list.iter().filter_map(|t| Some((Trigger::parse(&t.input)?, Start { mode: t.mode, edit }))).collect()
    };
    [all(&d.triggers, false), all(&d.edit_triggers, true)].concat()
}

fn follow(d: &DictationSettings) {
    let triggers = wanted(d);
    let need = !triggers.is_empty();
    WANT.lock().triggers = triggers;
    if need {
        let _ = ensure_started();
    }
    schedule(Job::Key);
}

/// Install / remove the hooks for the current wishes. Not from the hook thread.
fn sync() -> Result<(), String> {
    let _one_at_a_time = SYNC.lock();
    let Some(jobs) = JOBS.get() else { return Ok(()) };
    let want = WANT.lock();
    let live = !STOPPED.load(Ordering::SeqCst);
    let recording = want.recording.filter(|_| live);
    let has_key = HAS_KEY.load(Ordering::SeqCst);
    let triggers: Vec<_> = want.triggers.iter().filter(|(_, s)| live && (has_key || !s.edit)).copied().collect();
    drop(want);
    let is_mouse = |t: &Trigger| matches!(t.main, Some(Code::Mouse(_)));
    let session = live && SESSION.load(Ordering::SeqCst);
    #[cfg(native)]
    return native::apply(
        native::Need {
            keyboard: recording.is_some() || session || triggers.iter().any(|(t, _)| !is_mouse(t)),
            mouse: recording.is_some() || triggers.iter().any(|(t, _)| is_mouse(t)),
            triggers,
            capture: recording,
        },
        jobs,
    );
    #[cfg(not(native))]
    {
        let _ = (jobs, recording, triggers, is_mouse, session);
        Ok(())
    }
}

fn run_job(app: &AppHandle, job: Job, calls: &mpsc::Sender<Call>) {
    match job {
        Job::Sync | Job::Key => {
            if matches!(job, Job::Key) {
                // Here, not at the start of the app: a Mac may ask the user about the Keychain.
                let asked = WANT.lock().triggers.iter().any(|(_, s)| s.edit);
                HAS_KEY.store(asked && polish::has_key(app, crate::settings::get(app).dictation.polish.provider), Ordering::SeqCst);
            }
            if let Err(e) = sync() {
                logx::warn("dictation", &format!("hooks: {e}"));
            }
        }
        Job::Act(Act::Mask) => paste::mask_modifier_release(),
        Job::Act(Act::Fire { start, pressed, held_ms }) => {
            let _ = calls.send(Call { start, pressed, held_ms, cancels: CANCELS.load(Ordering::SeqCst) });
        }
        Job::Act(Act::Cancel) => {
            CANCELS.fetch_add(1, Ordering::SeqCst);
            // Not on `session`: that thread may be busy with the very start we are cancelling.
            let app = app.clone();
            std::thread::spawn(move || session::cancel(&app));
        }
        Job::Act(Act::Captured(input)) => {
            events::dictation_trigger_captured(app, &TriggerCaptured { input });
            end_recording();
        }
    }
}

fn run_calls(app: &AppHandle, calls: mpsc::Receiver<Call>) {
    let current = |c: &Call| CANCELS.load(Ordering::SeqCst) == c.cancels;
    for c in calls {
        if !current(&c) {
            continue; // cancelled before it began
        }
        HELD_MS.store(c.held_ms, Ordering::SeqCst);
        session::on_trigger(app, c.start, c.pressed);
        if c.pressed && !current(&c) {
            session::cancel(app); // cancelled while it was starting
        }
    }
}

fn end_recording() {
    if WANT.lock().recording.take().is_some() {
        hotkeys::mute(false);
        schedule(Job::Sync);
    }
}

// ── Settings ────────────────────────────────────────────────────────────────

/// `settings_set`, before the hotkeys are applied: triggers that do not parse, repeat each other or
/// a Liqlip hotkey keep their previous value (`dictation.triggers`). A hotkey changed to a chord
/// that is already a trigger is the one that goes back (`hotkeys.<name>`).
pub fn check_settings(prev: &Settings, next: &mut Settings, errors: &mut Vec<SettingsError>) {
    let parse = |list: &[DictationTrigger]| list.iter().map(|t| Trigger::parse(&t.input)).collect::<Vec<_>>();
    for edit in [false, true] {
        let list = |s: &Settings| if edit { s.dictation.edit_triggers.clone() } else { s.dictation.triggers.clone() };
        if list(next) == list(prev) {
            continue;
        }
        // One key cannot do two things: the other list counts too, and the changed one gives way.
        let others = parse(&if edit { next.dictation.triggers.clone() } else { next.dictation.edit_triggers.clone() });
        let parsed = parse(&list(next));
        let hotkeys = combo::strings(&next.hotkeys).map(combo::parse);
        let clash = |t: &Trigger| hotkeys.iter().flatten().any(|c| t.overlaps_hotkey(c));
        let code = if parsed.iter().any(Option::is_none)
            || parsed.iter().enumerate().any(|(i, a)| parsed[..i].iter().flatten().any(|b| a.is_some_and(|a| a.overlaps(b))))
            || parsed.iter().flatten().any(|a| others.iter().flatten().any(|b| a.overlaps(b)))
        {
            Some(SettingsErrorCode::Invalid)
        } else {
            parsed.iter().flatten().any(clash).then_some(SettingsErrorCode::Taken)
        };
        if let Some(code) = code {
            let field = if edit {
                next.dictation.edit_triggers = prev.dictation.edit_triggers.clone();
                "dictation.editTriggers"
            } else {
                next.dictation.triggers = prev.dictation.triggers.clone();
                "dictation.triggers"
            };
            errors.push(SettingsError { field: field.into(), code });
        }
    }
    let triggers = [parse(&next.dictation.triggers), parse(&next.dictation.edit_triggers)].concat();
    let changed: Vec<&str> = combo::FIELDS
        .iter()
        .zip(combo::strings(&prev.hotkeys).into_iter().zip(combo::strings(&next.hotkeys)))
        .filter(|(_, (old, new))| {
            old != new && combo::parse(new).is_some_and(|c| triggers.iter().flatten().any(|t| t.overlaps_hotkey(&c)))
        })
        .map(|(field, _)| *field)
        .collect();
    for field in changed {
        settings::revert_hotkey(&mut next.hotkeys, &prev.hotkeys, field);
        errors.push(SettingsError { field: field.into(), code: SettingsErrorCode::Taken });
    }
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Record a key, chord or mouse button → `dictation:trigger_captured`.
#[tauri::command]
pub async fn dictation_trigger_record(app: AppHandle, on: bool) -> Result<(), String> {
    let _ = APP.set(app);
    tauri::async_runtime::spawn_blocking(move || {
        if !on {
            end_recording();
            return Ok(());
        }
        if ensure_started().is_none() {
            return Err("failed: trigger threads".into());
        }
        hotkeys::mute(true);
        WANT.lock().recording = Some(RECORDINGS.fetch_add(1, Ordering::SeqCst) + 1);
        sync().inspect_err(|_| end_recording()).map_err(|e| format!("failed: {e}"))
    })
    .await
    .map_err(|e| format!("failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(triggers: &[&str]) -> Settings {
        let mut s = Settings::default();
        s.dictation.edit_triggers = Vec::new();
        s.dictation.triggers =
            triggers.iter().map(|t| DictationTrigger { input: t.to_string(), mode: TriggerMode::Auto }).collect();
        s
    }

    fn check(prev: &Settings, mut next: Settings) -> (Settings, Vec<(String, SettingsErrorCode)>) {
        let mut errors = Vec::new();
        check_settings(prev, &mut next, &mut errors);
        (next, errors.into_iter().map(|e| (e.field, e.code)).collect())
    }

    #[test]
    fn default_triggers_pass() {
        assert!(check(&with(&[]), Settings::default()).1.is_empty());
        assert!(check(&with(&[]), with(&["RAlt", "F13", "Mouse4", "Ctrl + Alt + LShift"])).1.is_empty());
    }

    #[test]
    fn bad_triggers_keep_the_previous_ones() {
        let prev = with(&["RCtrl"]);
        let hotkey = Settings::default().hotkeys.summon;
        for (bad, code) in [
            (vec!["RCtrl", "A"], SettingsErrorCode::Invalid),
            (vec!["Alt + F13", "RAlt + F13"], SettingsErrorCode::Invalid),
            (vec![hotkey.as_str()], SettingsErrorCode::Taken),
        ] {
            let (next, errors) = check(&prev, with(&bad));
            assert_eq!(errors, [("dictation.triggers".to_string(), code)], "{bad:?}");
            assert_eq!(next.dictation.triggers, prev.dictation.triggers);
        }
    }

    #[test]
    fn one_key_cannot_dictate_and_edit() {
        let edit = |input: &str| vec![DictationTrigger { input: input.into(), mode: TriggerMode::Hold }];
        let prev = Settings { dictation: DictationSettings { edit_triggers: edit("RCtrl"), ..with(&["RAlt"]).dictation }, ..Settings::default() };
        // The list that was changed gives way.
        let mut next = prev.clone();
        next.dictation.edit_triggers = edit("RAlt");
        let (next, errors) = check(&prev, next);
        assert_eq!(errors, [("dictation.editTriggers".to_string(), SettingsErrorCode::Invalid)]);
        assert_eq!(next.dictation, prev.dictation);
        let mut next = prev.clone();
        next.dictation.triggers = edit("RCtrl");
        let (next, errors) = check(&prev, next);
        assert_eq!(errors, [("dictation.triggers".to_string(), SettingsErrorCode::Invalid)]);
        assert_eq!(next.dictation, prev.dictation);
        let mut next = prev.clone();
        next.dictation.edit_triggers = edit("F14");
        assert!(check(&prev, next).1.is_empty());
    }

    #[test]
    fn both_lists_are_watched_while_dictation_is_on() {
        let mut d = with(&["RAlt"]).dictation;
        d.edit_triggers = vec![DictationTrigger { input: "RCtrl".into(), mode: TriggerMode::Hold }];
        assert!(wanted(&d).is_empty());
        d.enabled = true;
        let starts: Vec<_> = wanted(&d).into_iter().map(|(_, s)| (s.mode, s.edit)).collect();
        assert_eq!(starts, [(TriggerMode::Auto, false), (TriggerMode::Hold, true)]);
    }

    #[test]
    fn a_hotkey_cannot_take_a_trigger() {
        let prev = with(&["Ctrl + F13"]);
        let mut next = prev.clone();
        next.hotkeys.pause_toggle = "Ctrl + F13".into();
        let (next, errors) = check(&prev, next);
        assert_eq!(errors, [("hotkeys.pauseToggle".to_string(), SettingsErrorCode::Taken)]);
        assert_eq!(next.hotkeys, prev.hotkeys);
        assert_eq!(next.dictation.triggers, prev.dictation.triggers);
    }
}
