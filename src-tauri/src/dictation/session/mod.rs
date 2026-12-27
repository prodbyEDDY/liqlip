//! Dictation session: trigger → microphone → recogniser → polish → insert.
//! See docs/dictation.md §2–3.
//!
//! [`machine`] decides, this module does. One actor thread owns the machine; triggers, commands
//! and workers only send it events and return. Each effect runs on a thread of its own, so a
//! hung driver, model or target app blocks neither the next key press nor Escape.

pub mod lock;
mod live;
mod kept;
mod recent;
mod machine;
mod steady;
mod trial;

pub use machine::InsertEnd;

use super::audio::{self, AudioEvent, LevelMeter, Recording, SilenceTracker, OUT_RATE};
use super::engine::{self, SttResult};
use super::insert::{self, Text};
use super::sounds::{self, Cue, ToneFilter};
use super::triggers::engine::Start;
use super::{mute, overlay, polish, triggers};
use crate::model::*;
use crate::{events, logx, paste, settings};
use live::Pieces;
use machine::{Cfg, Effect, Event, Machine, Notice, Recognized, View};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

/// People let the key go on the last syllable.
const TAIL: Duration = Duration::from_millis(80);
/// `dictation:partial` at most 15 times a second.
const PARTIAL_EVERY: Duration = Duration::from_millis(67);
/// While something runs the actor looks around at least this often (lock screen, sleep).
const HEARTBEAT: Duration = Duration::from_millis(500);

/// The app is asked for its selection at the key press; by the end of the speech it has answered.
const SELECTION_WAIT: Duration = Duration::from_secs(6);
/// A card with "Replace" waits for a decision, not only to be read.
const ASK_MS: machine::Ms = 60_000;

enum Msg {
    Event { at: machine::Ms, event: Event, window: isize },
    ReserveId(Sender<u32>),
}

struct Hub {
    app: AppHandle,
    tx: Mutex<Sender<Msg>>,
    epoch: Instant,
    takes: Mutex<HashMap<u32, Arc<Take>>>,
    state: Mutex<DictationState>,
    /// The session that is recording now, 0 = none: a closing one must neither unmute nor beep
    /// into it.
    recording: AtomicU32,
    /// `polish`'s own word for its failure.
    polish_notice: Mutex<Option<String>>,
    /// The text of the open card; gone with it.
    card: Mutex<Option<Card>>,
    /// A second click while the first one replaces does nothing.
    replacing: AtomicBool,
    recent: Mutex<recent::Recent>,
}

struct Card {
    shown: DictationCard,
    /// The text as it goes into the document: with the spaces around the selection.
    text: String,
    /// Where it can go: the window and what was selected in it.
    over: Option<(isize, String)>,
    restore_clipboard: bool,
}

static HUB: OnceLock<Hub> = OnceLock::new();

/// Everything of one dictation outside the machine.
struct Take {
    id: u32,
    settings: DictationSettings,
    /// The speech says what to do with [`Take::selection`].
    edit: bool,
    /// The text that was selected at the key press.
    selection: OnceLock<String>,
    pressed: Instant,
    /// The window in front at the key press.
    window: isize,
    target: Mutex<Option<TargetInfo>>,
    cancelled: AtomicBool,
    /// The microphone is closed: the live stream may finish.
    ended: AtomicBool,
    lost: AtomicBool,
    /// Unix ms of the first sample.
    started_at: AtomicI64,
    /// How long after the start sound the first sample was taken.
    tone: OnceLock<Duration>,
    mic: Mutex<Mic>,
    /// Shared, not locked while the model works: a cancelled dictation is kept at once.
    samples: Mutex<Arc<Vec<f32>>>,
    /// `settings` with the preset of the app the text goes to; known when the speech is over.
    style: OnceLock<DictationSettings>,
    feed: Mutex<Option<Receiver<Vec<f32>>>>,
    live: Mutex<Option<Receiver<LiveEnd>>>,
    live_tx: Mutex<Option<Sender<LiveEnd>>>,
    text: Mutex<Texts>,
}

enum Mic {
    Opening,
    Open(Recording),
    /// Close it as soon as it is open.
    CloseWhenOpen,
    Closed,
}

#[derive(Default)]
struct Texts {
    raw: String,
    /// What is still to be inserted.
    insert: String,
    /// The whole dictation, for the shelf and "insert again".
    whole: String,
    /// "Press enter" was said at the end.
    submit: bool,
    /// It answers a question about the selection: shown, not inserted.
    aside: bool,
    /// Being inserted: a late cloud answer changes nothing.
    frozen: bool,
}

/// What the live stream leaves behind.
struct LiveEnd {
    result: Result<SttResult, DictationErrorCode>,
    pieces: Pieces,
}

impl Take {
    fn new(id: u32, settings: DictationSettings, window: isize) -> Take {
        Take {
            id,
            settings,
            edit: false,
            selection: OnceLock::new(),
            pressed: Instant::now(),
            window,
            target: Mutex::new(None),
            cancelled: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            started_at: AtomicI64::new(0),
            tone: OnceLock::new(),
            mic: Mutex::new(Mic::Opening),
            samples: Mutex::default(),
            style: OnceLock::new(),
            feed: Mutex::new(None),
            live: Mutex::new(None),
            live_tx: Mutex::new(None),
            text: Mutex::new(Texts::default()),
        }
    }

    fn gone(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    fn insertion<'a>(&self, text: &'a str) -> Text<'a> {
        Text {
            text,
            method: self.settings.insert,
            restore_clipboard: self.settings.restore_clipboard,
            started_in: self.window,
            submit: false,
            card: false,
        }
    }

    fn style(&self) -> &DictationSettings {
        self.style.get().unwrap_or(&self.settings)
    }
}

/// `failed: mic_denied` — a command error with the code the UI has a text for.
pub fn error_text(code: DictationErrorCode) -> String {
    let name = serde_json::to_value(code).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    format!("failed: {name}")
}

fn foreground() -> isize {
    #[cfg(native)]
    return paste::focus::foreground();
    #[cfg(not(native))]
    0
}

// ── Entry points ────────────────────────────────────────────────────────────

/// `dictation::init`: undo a mute left by a crash; switching dictation off ends everything.
pub fn init(app: &AppHandle) {
    mute::recover(app);
    settings::subscribe(app, {
        let app = app.clone();
        move |old, new| {
            if old.dictation.enabled != new.dictation.enabled {
                if !new.dictation.enabled && HUB.get().is_some() {
                    send(&app, Event::Abort);
                }
                if !new.dictation.enabled {
                    kept::clear();
                }
                crate::tray::refresh(&app);
                // Turned on by a finished download after the settings window was closed.
                if new.dictation.enabled && !new.dictation.model.is_empty() && !audio::settings_visible(&app) {
                    let key = new.dictation.triggers.first().map(|t| t.input.clone());
                    crate::picker::hud::show(&app, HudKind::DictationReady, key);
                }
            }
        }
    });
}

/// App exit: the sound must be given back before the process ends.
pub fn stop(app: &AppHandle) {
    if HUB.get().is_some() {
        send(app, Event::Abort);
    }
    mute::release(app);
}

/// Called by `triggers` on its worker thread, never from a hook callback.
#[allow(dead_code)] // `triggers` calls it (a parallel task of the same wave)
pub fn on_trigger(app: &AppHandle, start: Start, pressed: bool) {
    let mode = start.mode;
    if pressed {
        let cfg = if start.edit { edit_cfg(app) } else { cfg(app) };
        if let Some(cfg) = cfg {
            send(app, Event::Press { mode, cfg });
        }
    } else if HUB.get().is_some() {
        send(app, Event::Release { mode, held: triggers::held_ms() });
    }
}

/// Start / stop (tray, command).
pub fn toggle(app: &AppHandle) {
    if let Some(cfg) = cfg(app) {
        send(app, Event::Toggle { cfg });
    }
}

/// Escape, tray, window teardown: drop the current dictation.
pub fn cancel(app: &AppHandle) {
    if HUB.get().is_some() {
        send(app, Event::Cancel);
    }
}

/// "The last dictation": a cancelled or failed one that is newer than the last inserted text is
/// recognised and inserted, otherwise that text is inserted again. Blocking.
pub fn last(app: &AppHandle) -> Result<(), String> {
    if !settings::get(app).dictation.enabled {
        return Err("invalid: dictation is off".into());
    }
    // While one is on its way the "last" text is still the one before it.
    let working = HUB.get().is_some_and(|h| !h.takes.lock().is_empty());
    let Some(cfg) = cfg(app).filter(|_| !working) else {
        return Err("busy: a dictation is running".into());
    };
    match kept::length_ms() {
        Some(ms) => {
            send(app, Event::Redo { cfg, ms });
            Ok(())
        }
        None => insert::repeat(app),
    }
}

/// [`last`] from the hotkey and the tray: nobody reads its answer, so the HUD says what the user
/// has to know. Blocking.
pub fn repeat_last(app: &AppHandle) {
    paste::dictation::wait_hotkey_up(&settings::get(app).hotkeys.dictation_last);
    if let Err(e) = last(app) {
        logx::warn("dictation", &format!("last: {e}"));
        if e.starts_with("not_found") {
            crate::picker::hud::show(app, HudKind::DictationNone, None);
        }
    }
}

/// The microphone is on (the tray item says "stop").
pub fn is_recording() -> bool {
    HUB.get().is_some_and(|h| h.recording.load(Ordering::Acquire) != 0)
}

/// `None`: dictation is off, or "try it" has the microphone.
fn cfg(app: &AppHandle) -> Option<Cfg> {
    let s = settings::get(app).dictation;
    (s.enabled && !trial::active()).then(|| Cfg {
        enabled: true,
        max_ms: u64::from(s.max_minutes) * 60_000,
        // `polish` has its own timeout; this one is for a `polish` that hangs.
        polish_ms: u64::from(s.polish.timeout_sec) * 1000 + 3000,
        edit: false,
    })
}

fn edit_cfg(app: &AppHandle) -> Option<Cfg> {
    let limit = polish::edit::MAX_TIMEOUT.as_millis() as u64 + SELECTION_WAIT.as_millis() as u64 + 3000;
    cfg(app).map(|c| Cfg { edit: true, polish_ms: limit, ..c })
}

fn hub(app: &AppHandle) -> &'static Hub {
    HUB.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("liqlip-dictation".into()).spawn(move || actor(&rx));
        if let Err(e) = spawned {
            logx::warn("dictation", &format!("session thread: {e}"));
        }
        Hub {
            app: app.clone(),
            tx: Mutex::new(tx),
            epoch: Instant::now(),
            takes: Mutex::new(HashMap::new()),
            state: Mutex::new(idle_state()),
            recording: AtomicU32::new(0),
            polish_notice: Mutex::new(None),
            card: Mutex::new(None),
            replacing: AtomicBool::new(false),
            recent: Mutex::default(),
        }
    })
}

fn idle_state() -> DictationState {
    DictationState {
        phase: DictationPhase::Idle,
        session: 0,
        error: None,
        target: None,
        trigger_mode: TriggerMode::Auto,
        started_at: None,
        notice: None,
        done: false,
        card: None,
    }
}

fn send(app: &AppHandle, event: Event) {
    hub(app).post(event);
}

/// The mouse came over the card or left it.
pub fn hold_card(app: &AppHandle, on: bool) {
    send(app, Event::HoldCard { on });
}

// ── The actor ───────────────────────────────────────────────────────────────

fn actor(rx: &Receiver<Msg>) {
    let hub = HUB.wait();
    let mut machine = Machine::default();
    let mut shown = machine.view();
    let mut escape = false;
    loop {
        let now = hub.now();
        let until = machine.next_deadline().map(|d| Duration::from_millis(d.saturating_sub(now)));
        let wait = match (machine.busy(), until) {
            (true, d) => d.unwrap_or(HEARTBEAT).min(HEARTBEAT),
            (false, Some(d)) => d,
            (false, None) => Duration::from_secs(3600),
        };
        let (at, event, window) = match rx.recv_timeout(wait) {
            Ok(Msg::Event { at, event, window }) => (at, event, window),
            Ok(Msg::ReserveId(reply)) => {
                let _ = reply.send(machine.reserve_id());
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                let locked = machine.recording() && lock::is_locked();
                (hub.now(), if locked { Event::Locked } else { Event::Tick }, 0)
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        for effect in machine.step(at, event) {
            // The machine must survive whatever happens in here.
            let run = std::panic::AssertUnwindSafe(|| hub.run(effect, window));
            if std::panic::catch_unwind(run).is_err() {
                logx::warn("dictation", &format!("{effect:?} panicked"));
            }
        }
        let view = machine.view();
        if view != shown {
            hub.show(shown, view);
            shown = view;
        }
        triggers::set_recording(machine.recording());
        // Not part of the view: a remark on screen looks the same before and after the end.
        if machine.busy() != escape {
            escape = machine.busy();
            triggers::set_session_active(escape);
        }
    }
}

impl Hub {
    fn now(&self) -> machine::Ms {
        self.epoch.elapsed().as_millis() as machine::Ms
    }

    fn post(&self, event: Event) {
        let msg = Msg::Event { at: self.now(), event, window: foreground() };
        if self.tx.lock().send(msg).is_err() {
            logx::warn("dictation", "the session thread is gone");
        }
    }

    fn take(&self, id: u32) -> Option<Arc<Take>> {
        self.takes.lock().get(&id).cloned()
    }

    /// A worker of session `take`; a panic in it ends the session instead of hanging it.
    fn spawn(&'static self, take: &Arc<Take>, what: &'static str, f: impl FnOnce(&'static Hub, &Arc<Take>) + Send + 'static) {
        let id = take.id;
        let take = take.clone();
        let spawned = std::thread::Builder::new().name(format!("liqlip-dict-{what}")).spawn(move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self, &take))).is_err() {
                logx::warn("dictation", &format!("{what} panicked"));
                self.post(Event::Crashed { id });
            }
        });
        if let Err(e) = spawned {
            logx::warn("dictation", &format!("{what} thread: {e}"));
            self.post(Event::Crashed { id });
        }
    }

    /// Runs on the actor: every branch only starts something.
    fn run(&'static self, effect: Effect, window: isize) {
        match effect {
            Effect::OpenMic { id, edit } => self.open(id, window, edit),
            Effect::Prepare { id } => self.with(id, "prepare", prepare),
            Effect::CloseMic { id } => {
                let _ = self.recording.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Relaxed);
                self.with(id, "close", close);
            }
            Effect::Restore { id } => self.restore(id, window),
            Effect::Recognize { id } => self.with(id, "recognize", recognize),
            Effect::Polish { id } => self.with(id, "polish", polish_text),
            Effect::Insert { id } => self.with(id, "insert", insert_text),
            Effect::Done { id } => {
                self.takes.lock().remove(&id);
            }
            Effect::Forget { id } => {
                let Some(take) = self.takes.lock().remove(&id) else { return };
                take.cancelled.store(true, Ordering::Release);
                take.ended.store(true, Ordering::Release);
                let was_recording = self.recording.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Relaxed).is_ok();
                self.spawn(&take, "drop", move |hub, take| {
                    let mic = std::mem::replace(&mut *take.mic.lock(), Mic::Closed);
                    if let Mic::Open(rec) = mic {
                        let mut samples = rec.stop();
                        tone_filter(take).process(&mut samples);
                        *take.samples.lock() = Arc::new(samples);
                    }
                    if was_recording {
                        hub.unmute();
                    }
                    keep_dropped(hub, take);
                });
            }
        }
    }

    fn with(&'static self, id: u32, what: &'static str, f: fn(&'static Hub, &Arc<Take>)) {
        if let Some(take) = self.take(id) {
            self.spawn(&take, what, f);
        }
    }

    /// The microphone first; sound and mute after its thread is on the way.
    fn open(&'static self, id: u32, window: isize, edit: bool) {
        let mut s = settings::get(&self.app).dictation;
        if edit && s.live == DictationLive::Type {
            s.live = DictationLive::Preview; // the request must not land in the document
        }
        let streaming = s.live != DictationLive::Off;
        let (feed_tx, feed_rx) = mpsc::channel();
        let (live_tx, live_rx) = mpsc::channel();
        let (sound, silence_ms) = (s.sounds, s.silence_stop_sec * 1000);
        let mute_output = s.mute_audio;
        let take = Arc::new(Take {
            feed: Mutex::new(streaming.then_some(feed_rx)),
            live: Mutex::new(streaming.then_some(live_rx)),
            live_tx: Mutex::new(streaming.then_some(live_tx)),
            edit,
            ..Take::new(id, s, window)
        });
        self.takes.lock().insert(id, take.clone());
        self.recording.store(id, Ordering::Release);
        polish::prewarm(&self.app, edit);
        self.spawn(&take, "mic", move |hub, take| {
            audio::stop_test();
            let listener = Listener::new(hub, take.clone(), streaming.then_some(feed_tx), silence_ms);
            start_microphone(hub, take, listener);
        });
        if edit {
            self.spawn(&take, "selection", read_selection);
        }
        if sound {
            std::thread::spawn(|| sounds::play(Cue::Start));
        }
        if mute_output {
            mute::engage(&self.app, if sound { sounds::START_TAIL } else { Duration::ZERO });
        }
    }

    /// A session around the kept recording. Its recognition is started right after this.
    fn restore(&'static self, id: u32, window: isize) {
        let Some(samples) = kept::take() else { return self.post(Event::Crashed { id }) };
        let mut settings = settings::get(&self.app).dictation;
        settings.live = DictationLive::Off; // nothing of it is typed yet
        let take = Take::new(id, settings, window);
        *take.mic.lock() = Mic::Closed;
        *take.samples.lock() = samples;
        self.takes.lock().insert(id, Arc::new(take));
        if !engine::is_ready(&self.app) {
            self.post(Event::NoModel { id, code: engine::missing(&self.app) });
        }
    }

    fn unmute(&self) {
        if self.recording.load(Ordering::Acquire) == 0 {
            mute::release(&self.app);
        }
    }

    /// Tell everyone who shows the state.
    fn show(&self, old: View, new: View) {
        let idle = |v: &View| v.phase == DictationPhase::Idle;
        if !idle(&new) && (idle(&old) || new.id != old.id) {
            overlay::show(&self.app);
            crate::update::dictation_started(&self.app);
        }
        self.publish(new);
        if idle(&new) {
            overlay::hide(&self.app);
        }
        let listening = |v: &View| matches!(v.phase, DictationPhase::Starting | DictationPhase::Listening);
        if listening(&old) != listening(&new) {
            crate::tray::refresh(&self.app);
        }
    }

    fn publish(&self, v: View) {
        let take = self.take(v.id);
        let mut state = self.state.lock();
        let target = match &take {
            Some(t) => t.target.lock().clone(),
            None if state.session == v.id => state.target.clone(),
            None => None,
        };
        let started = take.map(|t| t.started_at.load(Ordering::Acquire)).filter(|_| v.phase == DictationPhase::Listening);
        *state = DictationState {
            phase: v.phase,
            session: v.id,
            error: v.error,
            target,
            trigger_mode: v.mode,
            started_at: started.filter(|t| *t > 0),
            notice: v.notice.map(|n| match n {
                Notice::Copied => "copied".into(),
                Notice::PolishTimeout => "polish_timeout".into(),
                Notice::Polish => self.polish_notice.lock().clone().unwrap_or_else(|| "polish_failed".into()),
            }),
            done: v.done,
            card: {
                let mut card = self.card.lock();
                if v.phase == DictationPhase::Idle {
                    *card = None;
                }
                card.as_ref().filter(|_| v.phase == DictationPhase::Card).map(|c| c.shown.clone())
            },
        };
        events::dictation_state(&self.app, &state);
    }
}

// ── Recording ───────────────────────────────────────────────────────────────

fn start_microphone(hub: &'static Hub, take: &Arc<Take>, mut listener: Listener) {
    let id = take.id;
    let started = Recording::start(
        &take.settings.mic,
        move |s| listener.hear(s),
        {
            let take = take.clone();
            move |AudioEvent::Lost| {
                take.lost.store(true, Ordering::Release);
                hub.post(Event::MicLost { id });
            }
        },
    );
    let rec = match started {
        Ok(r) => r,
        Err(code) => {
            *take.mic.lock() = Mic::Closed;
            return hub.post(Event::MicFailed { id, code });
        }
    };
    let close_now = {
        let mut mic = take.mic.lock();
        match *mic {
            Mic::Opening => {
                *mic = Mic::Open(rec);
                return;
            }
            Mic::CloseWhenOpen => {
                *mic = Mic::Closed;
                rec
            }
            // Cancelled meanwhile: `rec` closes as it is dropped.
            Mic::Open(_) | Mic::Closed => return,
        }
    };
    finish_recording(hub, take, close_now);
}

/// Works on the capture worker thread, block by block.
struct Listener {
    hub: &'static Hub,
    take: Arc<Take>,
    feed: Option<Sender<Vec<f32>>>,
    tone: Option<ToneFilter>,
    level: LevelMeter,
    silence: SilenceTracker,
    /// 0 = off.
    silence_limit: u32,
    /// Silence already reported, so a held key is asked again only once a second.
    silence_told: u32,
}

impl Listener {
    fn new(hub: &'static Hub, take: Arc<Take>, feed: Option<Sender<Vec<f32>>>, silence_limit: u32) -> Listener {
        Listener {
            hub,
            take,
            feed,
            tone: None,
            level: LevelMeter::default(),
            silence: SilenceTracker::default(),
            silence_limit,
            silence_told: 0,
        }
    }

    fn hear(&mut self, samples: &[f32]) {
        let take = &self.take;
        if take.gone() {
            return;
        }
        let tone = self.tone.get_or_insert_with(|| {
            let block = Duration::from_micros(samples.len() as u64 * 1_000_000 / u64::from(OUT_RATE));
            let _ = take.tone.set(take.pressed.elapsed().saturating_sub(block));
            let unix = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
            take.started_at.store(unix, Ordering::Release);
            self.hub.post(Event::MicLive { id: take.id });
            tone_filter(take)
        });
        let cleaned = tone.active().then(|| {
            let mut own = samples.to_vec();
            tone.process(&mut own);
            own
        });
        let samples = cleaned.as_deref().unwrap_or(samples);
        if let Some(level) = self.level.push(samples) {
            events::dictation_level(&self.hub.app, &DictationLevel { session: take.id, level });
        }
        if self.silence_limit > 0 {
            let quiet = self.silence.push(samples);
            if quiet < self.silence_told {
                self.silence_told = 0;
            }
            if quiet >= self.silence_limit && quiet >= self.silence_told + 1000 {
                self.silence_told = quiet;
                self.hub.post(Event::Silence { id: take.id });
            }
        }
        if let Some(feed) = &self.feed {
            let _ = feed.send(samples.to_vec());
        }
    }
}

/// The live stream and the finished recording go through equal filters.
fn tone_filter(take: &Take) -> ToneFilter {
    match take.tone.get() {
        Some(after) if take.settings.sounds => ToneFilter::new(*after),
        _ => ToneFilter::off(),
    }
}

fn close(hub: &'static Hub, take: &Arc<Take>) {
    // After a long dictation the warm connection may be gone (does nothing within a minute).
    polish::prewarm(&hub.app, take.edit);
    if !take.lost.load(Ordering::Acquire) {
        std::thread::sleep(TAIL);
    }
    let rec = {
        let mut mic = take.mic.lock();
        match std::mem::replace(&mut *mic, Mic::Closed) {
            Mic::Open(rec) => rec,
            Mic::Opening | Mic::CloseWhenOpen => {
                *mic = Mic::CloseWhenOpen;
                return; // `start_microphone` finishes it
            }
            Mic::Closed => return,
        }
    };
    finish_recording(hub, take, rec);
}

fn finish_recording(hub: &'static Hub, take: &Arc<Take>, rec: Recording) {
    let mut samples = rec.stop();
    tone_filter(take).process(&mut samples);
    let ms = samples.len() as u64 * 1000 / u64::from(OUT_RATE);
    let silent = audio::is_silent(&samples);
    *take.samples.lock() = Arc::new(samples);
    take.ended.store(true, Ordering::Release);
    hub.post(Event::Recorded { id: take.id, ms, silent });
    if take.gone() {
        keep_dropped(hub, take);
    }
    // Recognition is under way: the audio driver may take its time with these.
    hub.unmute();
    if take.settings.sounds && !take.gone() && hub.recording.load(Ordering::Acquire) == 0 {
        sounds::play(Cue::Stop);
    }
}

// ── Model and live stream ───────────────────────────────────────────────────

fn prepare(hub: &'static Hub, take: &Arc<Take>) {
    let app = &hub.app;
    if !engine::is_ready(app) {
        return hub.post(Event::NoModel { id: take.id, code: engine::missing(app) });
    }
    engine::warm(app);
    paste::editable::warm();
    #[cfg(native)]
    if let Some(t) = paste::focus::dictation_target(app, take.window) {
        *take.target.lock() = Some(t.info);
        // The state went out before the name of the app was known.
        let mut state = hub.state.lock();
        if state.session == take.id && state.phase != DictationPhase::Idle {
            state.target = take.target.lock().clone();
            events::dictation_state(app, &state);
        }
    }
    let (feed, done) = (take.feed.lock().take(), take.live_tx.lock().take());
    if let (Some(feed), Some(done)) = (feed, done) {
        if let Some(end) = run_live(hub, take, &feed) {
            let _ = done.send(end);
        }
    }
}

/// Feed the live stream until the microphone closes. Audio has been waiting in `feed` since the
/// first sample, however long the model took to load. `None` = cancelled.
fn run_live(hub: &'static Hub, take: &Arc<Take>, feed: &Receiver<Vec<f32>>) -> Option<LiveEnd> {
    let app = &hub.app;
    let typing = take.settings.live == DictationLive::Type;
    let mut pieces = Pieces::default();
    let mut stream = match engine::open_stream(app) {
        Ok(s) => s,
        // The recording goes on; the text is recognised in one go at the end.
        Err(code) => {
            logx::warn("dictation", &format!("live stream: {code:?}"));
            return Some(LiveEnd { result: Err(code), pieces });
        }
    };
    // Typed into a page the words would be gone; kept, they are shown at the end.
    let mut typing_works = typing && !paste::editable::nowhere();
    let mut shown = engine::StreamUpdate::default();
    let mut steady = steady::Steady::default();
    let mut shown_at = Instant::now() - PARTIAL_EVERY;
    loop {
        if take.gone() {
            return None;
        }
        // Read before the channel: samples sent before `ended` are then certainly seen.
        let ended = take.ended.load(Ordering::Acquire);
        let mut block = match feed.recv_timeout(Duration::from_millis(if ended { 0 } else { 40 })) {
            Ok(b) => b,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) if ended => break,
            Err(RecvTimeoutError::Timeout) => Vec::new(),
        };
        // Everything that waits, but in steps of ≤ 1 s: the text must appear while catching up.
        while block.len() < OUT_RATE as usize {
            match feed.try_recv() {
                Ok(more) => block.extend(more),
                Err(_) => break,
            }
        }
        if !block.is_empty() {
            stream.accept(&block);
        }
        let update = stream.update();
        if take.gone() {
            return None;
        }
        let calm = steady.step(&update, Instant::now());
        if calm != shown && shown_at.elapsed() >= PARTIAL_EVERY {
            events::dictation_partial(
                app,
                &DictationPartial { session: take.id, committed: calm.committed.clone(), tentative: calm.tentative.clone() },
            );
            shown = calm;
            shown_at = Instant::now();
        }
        if typing_works {
            typing_works = type_piece(hub, take, &mut pieces, &update);
        }
    }
    (!take.gone()).then(|| LiveEnd { result: stream.finish(), pieces })
}

/// Type what is newly committed. `false`: it did not arrive — from here on the text is kept and
/// inserted at the end, as in the other modes.
fn type_piece(hub: &'static Hub, take: &Arc<Take>, pieces: &mut Pieces, update: &engine::StreamUpdate) -> bool {
    let before = pieces.mark();
    let Some(raw) = pieces.next(update) else { return true };
    let piece = pieces.join(&polish::local(&raw, &take.settings));
    if piece.is_empty() || insert::insert_live(&hub.app, &take.insertion(&piece), &|| take.gone()) {
        return true;
    }
    pieces.back_to(before);
    false
}

// ── After the recording ─────────────────────────────────────────────────────

/// The speech of a session that ends without its text in the document is not lost: the words if
/// they are known, otherwise the recording, wait for "insert the last dictation". Called by
/// whoever comes last, the end of the session or the closing microphone.
fn keep_dropped(hub: &Hub, take: &Take) {
    // A request about a selection is of no use without it.
    if take.edit || !settings::get(&hub.app).dictation.enabled {
        return;
    }
    let samples = std::mem::take(&mut *take.samples.lock());
    let whole = take.text.lock().whole.clone();
    // In the `type` mode a part of it is in the document already.
    let kept = if !whole.is_empty() {
        insert::remember(&whole);
        kept::clear();
        true
    } else {
        take.settings.live != DictationLive::Type && !audio::is_silent(&samples) && kept::keep(samples)
    };
    let chord = settings::get(&hub.app).hotkeys.dictation_last;
    if kept && !chord.is_empty() {
        crate::picker::hud::show(&hub.app, HudKind::DictationKept, Some(chord));
    }
}

fn recognize(hub: &'static Hub, take: &Arc<Take>) {
    let app = &hub.app;
    // Waits for the live stream to decode the rest; a dropped sender means there is none.
    let live = take.live.lock().take().and_then(|rx| rx.recv().ok());
    let (result, mut pieces) = match live {
        Some(LiveEnd { result: Ok(r), pieces }) => (Ok(r), pieces),
        other => {
            let pieces = other.map(|l| l.pieces).unwrap_or_default();
            let samples = take.samples.lock().clone();
            (engine::transcribe(app, &samples), pieces)
        }
    };
    if take.gone() {
        return;
    }
    let result = result.map(|r| {
        logx::warn("dictation", &format!("recognised {} ms of audio in {} ms", take.samples.lock().len() / 16, r.ms));
        if take.edit {
            let said = r.text.trim().to_string();
            let empty = said.is_empty();
            *take.text.lock() = Texts { raw: said, ..Texts::default() };
            return if empty { Recognized::Empty } else { Recognized::Text { cloud: true } };
        }
        let s = take.style.get_or_init(|| {
            if take.settings.polish.apps.is_empty() {
                return take.settings.clone();
            }
            let target = current_target(app).or_else(|| take.target.lock().clone());
            polish::for_app(&take.settings, &target.map(|t| t.exe).unwrap_or_default())
        });
        let typed = s.live == DictationLive::Type;
        // Typed pieces are in the document before the end is known, "press enter" among them.
        let (said, submit) = if typed { (r.text.as_str(), false) } else { polish::split_submit(&r.text, s) };
        let said = said.to_string();
        let cloud = !typed && !said.trim().is_empty() && polish::uses_cloud(app, &said, s);
        let rest = pieces.rest(&said);
        let insert = pieces.join(polish::local(&rest, s).trim_start_matches(' '));
        let whole = pieces.text().trim().to_string();
        let empty = whole.is_empty();
        *take.text.lock() = Texts { raw: said, insert, whole, submit, ..Texts::default() };
        // With the cloud the local text may be empty and the raw one not (fillers only): nothing
        // to say either way.
        if empty && !submit {
            Recognized::Empty
        } else {
            Recognized::Text { cloud }
        }
    });
    if result.is_ok() {
        // After a failure the recording is all there is.
        *take.samples.lock() = Arc::default();
    }
    hub.post(Event::Recognized { id: take.id, result });
}

/// The text the user selected before pressing the key. Right at the press: later they may click
/// elsewhere, and "nothing is selected" is worth knowing before a long speech.
fn read_selection(hub: &'static Hub, take: &Arc<Take>) {
    use paste::selection::{read, NoSelection};
    let code = match read(&hub.app, take.window, take.settings.restore_clipboard) {
        Ok(text) if polish::edit::fits(&text) => {
            let _ = take.selection.set(text);
            return;
        }
        Ok(_) => DictationErrorCode::TooLong,
        Err(NoSelection::Elevated) => DictationErrorCode::Elevated,
        Err(NoSelection::Empty | NoSelection::NoWindow) => DictationErrorCode::NoSelection,
    };
    hub.post(Event::Failed { id: take.id, code });
}

/// The selection and what was said about it → the text that takes its place.
fn edit_text(hub: &'static Hub, take: &Arc<Take>) {
    let asked = Instant::now();
    let selection = loop {
        match take.selection.get() {
            Some(s) => break s,
            None if take.gone() => return,
            None if asked.elapsed() > SELECTION_WAIT => {
                return hub.post(Event::Failed { id: take.id, code: DictationErrorCode::NoSelection });
            }
            None => std::thread::sleep(Duration::from_millis(15)),
        }
    };
    let request = take.text.lock().raw.clone();
    let result = polish::edit::run(&hub.app, selection, &request, &take.settings, &|| take.gone());
    if take.gone() {
        return;
    }
    match result {
        Ok(edited) => {
            {
                let mut t = take.text.lock();
                (t.insert, t.whole, t.aside) = (edited.text.clone(), edited.text.trim().to_string(), edited.aside);
            }
            hub.post(Event::Polished { id: take.id, notice: false });
        }
        Err(code) => hub.post(Event::Failed { id: take.id, code }),
    }
}

fn polish_text(hub: &'static Hub, take: &Arc<Take>) {
    if take.edit {
        return edit_text(hub, take);
    }
    let raw = take.text.lock().raw.clone();
    let previous = hub.recent.lock().before(take.window, take.pressed);
    let out = polish::run(&hub.app, &raw, &previous, take.style(), &|| take.gone());
    if take.gone() {
        return;
    }
    {
        let mut text = take.text.lock();
        if !text.frozen && !out.text.trim().is_empty() {
            text.insert = out.text.trim_matches(' ').to_string();
            text.whole = out.text.trim().to_string();
        }
    }
    let notice = out.notice.is_some();
    *hub.polish_notice.lock() = out.notice;
    hub.post(Event::Polished { id: take.id, notice });
}

fn insert_text(hub: &'static Hub, take: &Arc<Take>) {
    let (text, whole, submit, aside) = {
        let mut t = take.text.lock();
        t.frozen = true;
        (std::mem::take(&mut t.insert), t.whole.clone(), t.submit, t.aside)
    };
    // Pieces typed live need the space even when nothing is left to insert.
    let ends_open = !whole.ends_with(char::is_whitespace);
    let text = if submit || take.edit {
        text // Enter follows, or it fits the place of the selection as it is: no space for the next word
    } else if text.is_empty() && take.settings.trailing_space && ends_open {
        " ".to_string()
    } else {
        insert::with_trailing_space(text, take.settings.trailing_space)
    };
    insert::remember(&whole);
    kept::clear();
    let said = whole.clone();
    if take.settings.history && !whole.is_empty() {
        // Beside the insertion: the text is safe even if the target hangs, and nobody waits for
        // the disk.
        let app = hub.app.clone();
        let target = current_target(&app).or_else(|| take.target.lock().clone());
        std::thread::spawn(move || insert::keep(&app, &whole, target));
    }
    let card = overlay::enabled(&hub.app);
    let ask = take.edit && !aside && card && take.settings.edit_result == DictationEditResult::Show && !lock::is_locked();
    let text = Text { submit, card, ..take.insertion(&text) };
    let end = match take.selection.get() {
        _ if aside && card && !lock::is_locked() => InsertEnd::Shown { ms: insert::reading_ms(text.text) },
        _ if aside => insert::copied(&text),
        Some(_) if ask => InsertEnd::Shown { ms: ASK_MS },
        Some(selected) => insert::over(&hub.app, &text, selected, &|| take.gone()),
        None => insert::insert(&hub.app, &text, &|| take.gone()),
    };
    match end {
        InsertEnd::Shown { .. } => {
            let over = take.selection.get().filter(|_| ask && !paste::editable::nowhere()).map(|s| (take.window, s.clone()));
            let kind = match &over {
                _ if aside => DictationCardKind::Answer,
                Some(_) => DictationCardKind::Edit,
                None => DictationCardKind::Nowhere,
            };
            *hub.card.lock() = Some(Card {
                shown: DictationCard { kind, text: text.text.trim().to_string(), can_replace: over.is_some() },
                text: text.text.to_string(),
                over,
                restore_clipboard: take.settings.restore_clipboard,
            });
        }
        // Without the overlay nothing else says where the text is.
        InsertEnd::Copied(_) if !card => crate::picker::hud::show(&hub.app, HudKind::Copied, None),
        _ => {}
    }
    if !take.edit && !take.gone() && matches!(end, InsertEnd::Done) {
        // The text went into the window in front, whichever the dictation began in.
        let window = Some(foreground()).filter(|w| *w != 0).unwrap_or(take.window);
        hub.recent.lock().add(window, &said, take.pressed, Instant::now());
    }
    hub.post(Event::Inserted { id: take.id, end });
}

fn current_target(app: &AppHandle) -> Option<TargetInfo> {
    paste::focus::dictation_target(app, foreground()).map(|t| t.info)
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Somebody is dictating or waits for the text: other work with the model steps aside.
pub fn busy() -> bool {
    let idle = |h: &Hub| matches!(h.state.lock().phase, DictationPhase::Idle | DictationPhase::Error | DictationPhase::Card);
    trial::active() || HUB.get().is_some_and(|h| !idle(h))
}

/// Current phase (the overlay and settings ask on load).
#[tauri::command]
pub async fn dictation_state() -> Result<DictationState, String> {
    Ok(HUB.get().map_or_else(idle_state, |h| h.state.lock().clone()))
}

/// Start / stop, as a toggle trigger does.
#[tauri::command]
pub async fn dictation_toggle(app: AppHandle) -> Result<(), String> {
    if !settings::get(&app).dictation.enabled {
        return Err("invalid: dictation is off".into());
    }
    toggle(&app);
    Ok(())
}

/// Drop the current dictation.
#[tauri::command]
pub async fn dictation_cancel(app: AppHandle) -> Result<(), String> {
    cancel(&app);
    Ok(())
}

/// Copy the text of the open card and close it.
#[tauri::command]
pub async fn dictation_card_copy(app: AppHandle) -> Result<(), String> {
    let text = HUB.get().and_then(|h| h.card.lock().as_ref().map(|c| c.shown.text.clone())).ok_or("not_found: no card is open")?;
    super::blocking(move || paste::copy_text(&text)).await?;
    send(&app, Event::CloseCard { taken: true });
    Ok(())
}

/// Put the text of the open card in the place of the selection it was made from, and close the card.
/// `failed: insert_failed` — the selection is not there any more; the card stays.
#[tauri::command]
pub async fn dictation_card_replace(app: AppHandle) -> Result<(), String> {
    super::blocking(move || replace_from_card(&app)).await
}

fn replace_from_card(app: &AppHandle) -> Result<(), String> {
    const NO_CARD: &str = "not_found: no card is open";
    let hub = HUB.get().ok_or(NO_CARD)?;
    let (text, (window, selected), restore) = {
        let card = hub.card.lock();
        let c = card.as_ref().ok_or(NO_CARD)?;
        (c.text.clone(), c.over.clone().ok_or("invalid: nothing to replace")?, c.restore_clipboard)
    };
    if hub.replacing.swap(true, Ordering::AcqRel) {
        return Err("busy: already replacing".into());
    }
    // The click is the user's word: they may have been in another window meanwhile.
    #[cfg(native)]
    if foreground() != window {
        paste::focus::bring_to_front(window, Duration::from_millis(500));
    }
    let run = || paste::selection::replace(app, window, &selected, &text, restore, false, &|| false);
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    hub.replacing.store(false, Ordering::Release);
    logx::warn("dictation", &format!("replace from the card: {:?}", end.as_ref().ok()));
    match end {
        Ok(paste::dictation::Outcome::Inserted) => {
            send(app, Event::CloseCard { taken: true });
            Ok(())
        }
        _ => Err(error_text(DictationErrorCode::InsertFailed)),
    }
}

/// Close the card without copying.
#[tauri::command]
pub async fn dictation_card_close(app: AppHandle) -> Result<(), String> {
    if HUB.get().is_some() {
        send(&app, Event::CloseCard { taken: false });
    }
    Ok(())
}

/// The card is laid out and `height` px high: from now on it takes the mouse.
#[tauri::command]
pub async fn dictation_card_shown(app: AppHandle, height: f64) -> Result<(), String> {
    if height.is_finite() && height > 0.0 {
        overlay::card_shown(&app, height);
    }
    Ok(())
}

/// Insert the last dictated text again, or bring back a cancelled dictation.
#[tauri::command]
pub async fn dictation_repeat_last(app: AppHandle) -> Result<(), String> {
    super::blocking(move || last(&app)).await
}

/// "Try it": record without inserting.
#[tauri::command]
pub async fn dictation_try_start(app: AppHandle) -> Result<(), String> {
    super::blocking(move || trial::start(&app)).await
}

/// Finish "try it" and return the text.
#[tauri::command]
pub async fn dictation_try_stop(app: AppHandle) -> Result<DictationResult, String> {
    super::blocking(move || trial::stop(&app)).await
}
