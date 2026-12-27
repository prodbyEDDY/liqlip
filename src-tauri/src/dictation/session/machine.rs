//! The dictation state machine, pure: events in, effects out, time as an argument
//! (docs/dictation.md §3). The actor in `session/mod.rs` owns it on one thread, so no two events
//! ever race; everything slow (microphone, recognition, paste) runs elsewhere and comes back as
//! an event carrying its session id. An id the machine no longer knows is ignored: that is what
//! keeps a late result of a cancelled dictation out of the user's document.
//!
//! One recording and any number of finished ones ("jobs") live side by side: a press while the
//! previous text is still being recognised starts a new recording at once, and the jobs go
//! through recognition → polish → insertion strictly in the order they were spoken.

use crate::model::{DictationErrorCode, DictationPhase, TriggerMode};
use std::collections::VecDeque;

/// Milliseconds of a monotonic clock.
pub type Ms = u64;

/// `auto`: a press shorter than this toggles, a longer one is push-to-talk.
pub const HOLD_MS: Ms = 300;
/// A second press of a key that was never released is an autorepeat within this time (the slowest
/// first-repeat delay of Windows is about 1 s) and a lost release after it.
pub const REPEAT_MS: Ms = 1200;
/// Less audio than this is an accidental press.
pub const MIN_AUDIO_MS: Ms = 300;
/// A key held this long meant to dictate, even if no audio came.
const MEANT_IT_MS: Ms = 1000;
/// Two steps further apart than this: the computer slept.
const SLEEP_GAP_MS: Ms = 10_000;

/// A card under the mouse stays, but not under one that was left there.
const HOLD_CARD_MS: Ms = 300_000;
/// After the mouse has left it.
const LEFT_CARD_MS: Ms = 5_000;

/// Watchdogs. Opening is bounded inside `audio` (3 s + 6 s until the first sound), closing too.
const START_LIMIT_MS: Ms = 11_000;
const CLOSE_LIMIT_MS: Ms = 6_000;
const RECOGNIZE_LIMIT_MS: Ms = 120_000;
const INSERT_LIMIT_MS: Ms = 90_000;

/// Settings of one dictation the machine needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cfg {
    pub enabled: bool,
    /// Hard limit of a recording.
    pub max_ms: Ms,
    /// Whole budget of the cloud pass; the local text is inserted after it.
    pub polish_ms: Ms,
    /// The speech says what to do with the selected text: without the model there is nothing to insert.
    pub edit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Press { mode: TriggerMode, cfg: Cfg },
    /// `held` — how long the key was really down by the hook's clock (a lone modifier is reported
    /// some time after it went down); 0 = unknown.
    Release { mode: TriggerMode, held: Ms },
    /// Tray, command.
    Toggle { cfg: Cfg },
    /// Recognise the kept recording of a cancelled or failed dictation again.
    Redo { cfg: Cfg, ms: Ms },
    /// Escape.
    Cancel,
    /// Dictation was switched off, or the app exits.
    Abort,
    /// First samples arrived.
    MicLive { id: u32 },
    MicFailed { id: u32, code: DictationErrorCode },
    /// The device went away; what was recorded is kept.
    MicLost { id: u32 },
    /// `silence_stop_sec` of silence.
    Silence { id: u32 },
    /// The workstation was locked.
    Locked,
    /// The model is not downloaded (`NoModel`), or not yet (`ModelLoading`).
    NoModel { id: u32, code: DictationErrorCode },
    /// The microphone is closed and the audio is with the runtime.
    Recorded { id: u32, ms: Ms, silent: bool },
    Recognized { id: u32, result: Result<Recognized, DictationErrorCode> },
    Polished { id: u32, notice: bool },
    /// A worker found out that the session cannot go on (nothing selected, no answer).
    Failed { id: u32, code: DictationErrorCode },
    Inserted { id: u32, end: InsertEnd },
    /// The mouse is over the card: it stays.
    HoldCard { on: bool },
    /// Its text was taken (copied, or put over the selection), or it was closed.
    CloseCard { taken: bool },
    /// Its thread panicked.
    Crashed { id: u32 },
    Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recognized {
    Empty,
    Text { cloud: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertEnd {
    Done,
    /// Not inserted; the text is on the clipboard.
    Copied(DictationErrorCode),
    Failed(DictationErrorCode),
    /// Not inserted; the overlay shows the text for this long.
    Shown { ms: Ms },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Always the first effect of a new dictation: nothing may delay the microphone.
    OpenMic { id: u32, edit: bool },
    /// Target, model check, model loading, live stream.
    Prepare { id: u32 },
    /// Stop recording → `Recorded`.
    CloseMic { id: u32 },
    /// Give the kept recording to this session; always followed by `Recognize`.
    Restore { id: u32 },
    Recognize { id: u32 },
    Polish { id: u32 },
    Insert { id: u32 },
    /// Drop everything of this session; its threads must stop.
    Forget { id: u32 },
    /// Finished normally.
    Done { id: u32 },
}

/// Non-fatal remark shown with the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// `polish_failed` / `polish_timeout`, whichever the runtime recorded.
    Polish,
    PolishTimeout,
    Copied,
}

/// What the user sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub phase: DictationPhase,
    pub id: u32,
    pub mode: TriggerMode,
    pub error: Option<DictationErrorCode>,
    pub notice: Option<Notice>,
    /// Idle because the text was inserted, with nothing to say about it (the check mark).
    pub done: bool,
}

#[derive(Debug, Clone, Copy)]
struct Rec {
    id: u32,
    mode: TriggerMode,
    cfg: Cfg,
    live: bool,
    held: bool,
    pressed_at: Ms,
    /// Watchdog of the start, then the length limit.
    deadline: Ms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Closing,
    Ready,
    Recognizing,
    Polishing,
    Inserting,
}

#[derive(Debug, Clone, Copy)]
struct Job {
    id: u32,
    mode: TriggerMode,
    cfg: Cfg,
    stage: Stage,
    meant_it: bool,
    lost: bool,
    audio_ms: Ms,
    notice: Option<Notice>,
    deadline: Ms,
}

/// An error or a remark that stays on screen for a moment.
#[derive(Debug, Clone, Copy)]
struct Flash {
    id: u32,
    mode: TriggerMode,
    error: Option<DictationErrorCode>,
    notice: Option<Notice>,
    until: Ms,
    /// The text itself is shown, for this long; 0 = no card.
    card: Ms,
}

#[derive(Debug, Default)]
pub struct Machine {
    last_id: u32,
    rec: Option<Rec>,
    jobs: VecDeque<Job>,
    flash: Option<Flash>,
    /// The last thing that ended was a clean insertion.
    done: bool,
    /// The trigger that is physically down and when it last reported.
    down: Option<(TriggerMode, Ms)>,
    last_step: Ms,
}

fn flash_ms(error: Option<DictationErrorCode>) -> Ms {
    use DictationErrorCode::*;
    match error {
        None => 1800,
        Some(NoSpeech | TooShort) => 1600,
        Some(MicDenied | NoModel | Elevated | InsertFailed | BadKey) => 4000,
        Some(_) => 2800,
    }
}

impl Machine {
    pub fn view(&self) -> View {
        if let Some(r) = &self.rec {
            let phase = if r.live { DictationPhase::Listening } else { DictationPhase::Starting };
            // The previous dictation's remark ("copied") must not be lost behind a new recording.
            return View { phase, id: r.id, mode: r.mode, error: None, notice: self.flash.and_then(|f| f.notice), done: false };
        }
        if let Some(j) = self.jobs.front() {
            let phase = match j.stage {
                Stage::Closing | Stage::Ready | Stage::Recognizing => DictationPhase::Transcribing,
                Stage::Polishing => DictationPhase::Polishing,
                Stage::Inserting => DictationPhase::Inserting,
            };
            return View { phase, id: j.id, mode: j.mode, error: None, notice: j.notice.or(self.flash.and_then(|f| f.notice)), done: false };
        }
        match &self.flash {
            Some(f) => {
                let phase = match f {
                    Flash { card: 1.., .. } => DictationPhase::Card,
                    Flash { error: Some(_), .. } => DictationPhase::Error,
                    _ => DictationPhase::Inserting,
                };
                View { phase, id: f.id, mode: f.mode, error: f.error, notice: f.notice, done: false }
            }
            None => {
                View { phase: DictationPhase::Idle, id: self.last_id, mode: TriggerMode::Auto, error: None, notice: None, done: self.done }
            }
        }
    }

    /// Something is going on that Escape cancels.
    pub fn busy(&self) -> bool {
        self.rec.is_some() || !self.jobs.is_empty()
    }

    pub fn recording(&self) -> bool {
        self.rec.is_some()
    }

    /// A session id outside dictations ("try it"), so its events are told apart from theirs.
    pub fn reserve_id(&mut self) -> u32 {
        self.next_id()
    }

    fn next_id(&mut self) -> u32 {
        // 0 is the microphone test.
        self.last_id = self.last_id.checked_add(1).unwrap_or(1);
        self.last_id
    }

    /// When the machine wants a `Tick` at the latest.
    pub fn next_deadline(&self) -> Option<Ms> {
        self.rec
            .iter()
            .map(|r| r.deadline)
            .chain(self.jobs.iter().filter(|j| j.stage != Stage::Ready).map(|j| j.deadline))
            .chain(self.flash.iter().map(|f| f.until))
            .min()
    }

    pub fn step(&mut self, now: Ms, event: Event) -> Vec<Effect> {
        let mut fx = Vec::new();
        self.wake_up(now, &mut fx);
        match event {
            Event::Press { mode, cfg } => self.press(now, mode, cfg, &mut fx),
            Event::Release { mode, held } => self.release(now, mode, held, &mut fx),
            Event::Toggle { cfg } => {
                if self.rec.is_some() {
                    self.stop(now, &mut fx);
                } else {
                    self.start(now, TriggerMode::Toggle, false, cfg, &mut fx);
                }
            }
            Event::Redo { cfg, ms } => self.redo(cfg, ms, &mut fx),
            Event::Cancel => self.cancel(&mut fx),
            Event::Abort => {
                self.cancel(&mut fx);
                self.cancel(&mut fx); // the recording first, then the jobs
                self.cancel(&mut fx); // and what is left on screen
                self.down = None;
            }
            Event::MicLive { id } => {
                if let Some(r) = self.rec.as_mut().filter(|r| r.id == id && !r.live) {
                    r.live = true;
                    r.deadline = now + r.cfg.max_ms;
                }
            }
            Event::MicFailed { id, code } => self.fail(now, id, code, &mut fx),
            Event::NoModel { id, code } => self.fail(now, id, code, &mut fx),
            Event::Failed { id, code } => self.fail(now, id, code, &mut fx),
            Event::Crashed { id } => self.fail(now, id, DictationErrorCode::Failed, &mut fx),
            Event::MicLost { id } => {
                if self.rec.is_some_and(|r| r.id == id) {
                    self.stop(now, &mut fx);
                }
                if let Some(j) = self.job(id) {
                    j.lost = true;
                }
            }
            Event::Silence { id } => {
                // Only when nobody holds the key: push-to-talk ends with the key.
                if self.rec.is_some_and(|r| r.id == id && !r.held) {
                    self.stop(now, &mut fx);
                }
            }
            Event::Locked => self.stop(now, &mut fx),
            Event::Recorded { id, ms, silent } => self.recorded(now, id, ms, silent, &mut fx),
            Event::Recognized { id, result } => {
                if self.job(id).is_some_and(|j| j.stage == Stage::Recognizing) {
                    match result {
                        Err(code) => self.fail(now, id, code, &mut fx),
                        Ok(Recognized::Empty) => self.fail(now, id, DictationErrorCode::NoSpeech, &mut fx),
                        Ok(Recognized::Text { cloud: true }) => {
                            let j = self.job(id).expect("checked above");
                            j.stage = Stage::Polishing;
                            j.deadline = now + j.cfg.polish_ms;
                            fx.push(Effect::Polish { id });
                        }
                        Ok(Recognized::Text { cloud: false }) => self.insert(now, id, None, &mut fx),
                    }
                }
            }
            Event::Polished { id, notice } => {
                if self.job(id).is_some_and(|j| j.stage == Stage::Polishing) {
                    self.insert(now, id, notice.then_some(Notice::Polish), &mut fx);
                }
            }
            Event::Inserted { id, end } => self.inserted(now, id, end, &mut fx),
            Event::HoldCard { on } => {
                if let Some(f) = self.flash.as_mut().filter(|f| f.card > 0) {
                    f.until = now + if on { HOLD_CARD_MS } else { LEFT_CARD_MS };
                }
            }
            Event::CloseCard { taken } => {
                if self.flash.is_some_and(|f| f.card > 0) {
                    self.flash = None;
                    self.done = taken;
                }
            }
            Event::Tick => {}
        }
        self.deadlines(now, &mut fx);
        self.advance(now, &mut fx);
        fx
    }

    fn job(&mut self, id: u32) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    fn press(&mut self, now: Ms, mode: TriggerMode, cfg: Cfg, fx: &mut Vec<Effect>) {
        if let Some((m, at)) = self.down {
            if m == mode && now.saturating_sub(at) < REPEAT_MS {
                self.down = Some((m, now));
                return; // autorepeat
            }
        }
        self.down = Some((mode, now));
        if self.rec.is_some() {
            self.stop(now, fx);
        } else {
            self.start(now, mode, mode != TriggerMode::Toggle, cfg, fx);
        }
    }

    fn release(&mut self, now: Ms, mode: TriggerMode, held: Ms, fx: &mut Vec<Effect>) {
        if self.down.is_some_and(|(m, _)| m == mode) {
            self.down = None;
        }
        let Some(r) = self.rec.as_mut().filter(|r| r.mode == mode && r.held) else { return };
        r.held = false;
        let long = held.max(now.saturating_sub(r.pressed_at)) >= HOLD_MS;
        if mode == TriggerMode::Hold || (mode == TriggerMode::Auto && long) {
            self.stop(now, fx);
        }
    }

    fn start(&mut self, now: Ms, mode: TriggerMode, held: bool, cfg: Cfg, fx: &mut Vec<Effect>) {
        if !cfg.enabled {
            return;
        }
        if self.flash.is_some_and(|f| f.card > 0 || (f.error.is_some() && f.notice.is_none())) {
            self.flash = None;
        }
        self.done = false;
        let id = self.next_id();
        self.rec = Some(Rec { id, mode, cfg, live: false, held, pressed_at: now, deadline: now + START_LIMIT_MS });
        fx.push(Effect::OpenMic { id, edit: cfg.edit });
        fx.push(Effect::Prepare { id });
    }

    fn stop(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        let Some(r) = self.rec.take() else { return };
        self.jobs.push_back(Job {
            id: r.id,
            mode: r.mode,
            cfg: r.cfg,
            stage: Stage::Closing,
            meant_it: now.saturating_sub(r.pressed_at) >= MEANT_IT_MS,
            lost: false,
            audio_ms: 0,
            notice: None,
            deadline: now + CLOSE_LIMIT_MS,
        });
        fx.push(Effect::CloseMic { id: r.id });
    }

    /// A job without a recording of its own. It waits for its turn like the others.
    fn redo(&mut self, cfg: Cfg, ms: Ms, fx: &mut Vec<Effect>) {
        if !cfg.enabled || self.rec.is_some() {
            return;
        }
        self.done = false;
        let id = self.next_id();
        self.jobs.push_back(Job {
            id,
            mode: TriggerMode::Toggle,
            cfg,
            stage: Stage::Ready,
            meant_it: true,
            lost: false,
            audio_ms: ms,
            notice: None,
            deadline: 0,
        });
        fx.push(Effect::Restore { id });
    }

    /// Escape: the recording if there is one (texts already spoken stay), otherwise the rest.
    fn cancel(&mut self, fx: &mut Vec<Effect>) {
        // An idle Escape changes nothing on screen.
        self.done &= !self.busy();
        if !self.busy() {
            self.flash = self.flash.filter(|f| f.card == 0);
        }
        if let Some(r) = self.rec.take() {
            fx.push(Effect::Forget { id: r.id });
        } else {
            fx.extend(self.jobs.drain(..).map(|j| Effect::Forget { id: j.id }));
        }
    }

    fn recorded(&mut self, now: Ms, id: u32, ms: Ms, silent: bool, fx: &mut Vec<Effect>) {
        let Some(j) = self.job(id).filter(|j| j.stage == Stage::Closing) else { return };
        if ms < MIN_AUDIO_MS {
            match (j.lost, j.meant_it) {
                (true, _) => self.fail(now, id, DictationErrorCode::MicLost, fx),
                (false, true) => self.fail(now, id, DictationErrorCode::NoSpeech, fx),
                // An accidental press: no error, no trace.
                (false, false) => self.remove(id, fx),
            }
        } else if silent {
            let code = if j.lost { DictationErrorCode::MicLost } else { DictationErrorCode::NoSpeech };
            self.fail(now, id, code, fx);
        } else {
            j.audio_ms = ms;
            j.stage = Stage::Ready;
        }
    }

    fn insert(&mut self, now: Ms, id: u32, notice: Option<Notice>, fx: &mut Vec<Effect>) {
        if let Some(j) = self.job(id) {
            j.stage = Stage::Inserting;
            j.deadline = now + INSERT_LIMIT_MS;
            j.notice = notice;
            fx.push(Effect::Insert { id });
        }
    }

    fn inserted(&mut self, now: Ms, id: u32, end: InsertEnd, fx: &mut Vec<Effect>) {
        let Some(at) = self.jobs.iter().position(|j| j.id == id && j.stage == Stage::Inserting) else { return };
        let job = self.jobs.remove(at).expect("position is valid");
        fx.push(Effect::Done { id });
        let (error, notice) = match end {
            InsertEnd::Done => (None, job.notice),
            InsertEnd::Copied(code) => (Some(code), Some(Notice::Copied)),
            InsertEnd::Failed(code) => (Some(code), None),
            InsertEnd::Shown { .. } => (None, None),
        };
        let card = if let InsertEnd::Shown { ms } = end { ms } else { 0 };
        self.outdate_flash(id);
        self.done = error.is_none() && notice.is_none() && card == 0;
        if !self.done {
            let until = now + if card > 0 { card } else { flash_ms(error) };
            self.flash = Some(Flash { id, mode: job.mode, error, notice, until, card });
        }
    }

    fn remove(&mut self, id: u32, fx: &mut Vec<Effect>) {
        self.done = false;
        self.jobs.retain(|j| j.id != id);
        self.outdate_flash(id);
        fx.push(Effect::Forget { id });
    }

    /// Session `id` is over: a remark about an earlier one must not come back after it.
    fn outdate_flash(&mut self, id: u32) {
        if self.flash.is_some_and(|f| f.id < id && f.card == 0) {
            self.flash = None;
        }
    }

    /// End `id` with an error; an unknown id is a late answer and is ignored.
    fn fail(&mut self, now: Ms, id: u32, code: DictationErrorCode, fx: &mut Vec<Effect>) {
        let mode = if let Some(r) = self.rec.filter(|r| r.id == id) {
            self.rec = None;
            r.mode
        } else if let Some(j) = self.job(id) {
            j.mode
        } else {
            return;
        };
        self.remove(id, fx);
        self.flash = Some(Flash { id, mode, error: Some(code), notice: None, until: now + flash_ms(Some(code)), card: 0 });
    }

    /// After a sleep every deadline moves on, and a recording that slept is closed.
    fn wake_up(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        let gap = now.saturating_sub(self.last_step);
        let slept = gap > SLEEP_GAP_MS && self.busy();
        self.last_step = now;
        if slept {
            for j in &mut self.jobs {
                j.deadline += gap;
            }
            self.stop(now, fx);
        }
    }

    fn deadlines(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        if let Some(r) = self.rec.filter(|r| now >= r.deadline) {
            if r.live {
                self.stop(now, fx); // max_minutes
            } else {
                self.fail(now, r.id, DictationErrorCode::NoMic, fx);
            }
        }
        let late: Vec<(u32, Stage, bool)> =
            self.jobs.iter().filter(|j| j.stage != Stage::Ready && now >= j.deadline).map(|j| (j.id, j.stage, j.cfg.edit)).collect();
        for (id, stage, edit) in late {
            match stage {
                // What was recognised is the request, not a text.
                Stage::Polishing if edit => self.fail(now, id, DictationErrorCode::EditFailed, fx),
                // The recognised text is there: insert it without the cloud.
                Stage::Polishing => self.insert(now, id, Some(Notice::PolishTimeout), fx),
                Stage::Recognizing => self.fail(now, id, DictationErrorCode::ModelFailed, fx),
                Stage::Inserting => self.fail(now, id, DictationErrorCode::InsertFailed, fx),
                Stage::Closing | Stage::Ready => self.fail(now, id, DictationErrorCode::Failed, fx),
            }
        }
        let busy = self.busy();
        if let Some(f) = self.flash.as_mut().filter(|f| busy && f.card > 0) {
            f.until = now + f.card; // behind the next dictation nobody has seen it yet
        }
        if let Some(f) = self.flash.filter(|f| now >= f.until) {
            self.done &= f.card == 0; // the check mark of the dictation after it is long over
            self.flash = None;
        }
    }

    /// Give the front job to the recogniser. Its limit grows with the audio: a slow CPU with a
    /// large model may need more than real time.
    fn advance(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        if let Some(j) = self.jobs.front_mut().filter(|j| j.stage == Stage::Ready) {
            j.stage = Stage::Recognizing;
            j.deadline = now + RECOGNIZE_LIMIT_MS + 4 * j.audio_ms;
            fx.push(Effect::Recognize { id: j.id });
        }
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
