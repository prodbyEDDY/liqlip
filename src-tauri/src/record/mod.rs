//! Screen recording (ARCHITECTURE §20): the screen, a window or an area, chosen in the screenshot
//! overlay; 60 pictures a second, with the sound of the computer and the microphone. One at a time.
//!
//! | Module | What |
//! |---|---|
//! | `timeline` · `mix` · `shape` | time of the film, its places, the sound track, size and quality (pure) |
//! | `win` | capture, encoder, sound and the recording itself |
//! | `window` | the bar with the time and the buttons, the frame around an area |
//! | `done` | the finished file: history, clipboard, the card in the corner and its buttons |

mod done;
// The recording itself is written for Windows so far.
#[cfg_attr(not(windows), allow(dead_code))]
mod mix;
#[cfg_attr(not(windows), allow(dead_code))]
mod shape;
#[cfg_attr(not(windows), allow(dead_code))]
mod timeline;
#[cfg(windows)]
mod win;
#[cfg_attr(not(windows), allow(dead_code))]
mod window;

use crate::model::{DragOutcome, RecordFileAction, RecordPhase, RecordRequest, RecordState};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;

pub const SUPPORTED: bool = cfg!(windows);

const COUNTDOWN: Duration = Duration::from_secs(3);
/// Quitting waits this long for the end of the file.
const EXIT_WAIT: Duration = Duration::from_secs(5);

static LIVE: Mutex<Option<Arc<Control>>> = Mutex::new(None);

/// A small picture, RGBA.
pub(crate) struct Still {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A finished recording.
pub(crate) struct Film {
    pub path: PathBuf,
    pub duration_ms: i64,
    pub width: u32,
    pub height: u32,
    pub still: Still,
}

/// What the buttons say to the recording and the recording to the bar.
pub(crate) struct Control {
    stop: AtomicBool,
    pause: AtomicBool,
    /// The file is closed (or there is none).
    over: AtomicBool,
    /// The state and when `elapsed_ms` was right.
    state: Mutex<(RecordState, Instant)>,
    show: Box<dyn Fn(&RecordState) + Send + Sync>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Control {
    fn new(mic: bool, sound: bool, show: impl Fn(&RecordState) + Send + Sync + 'static) -> Control {
        let state = RecordState { phase: RecordPhase::Countdown, countdown: COUNTDOWN.as_secs() as u32, elapsed_ms: 0, mic, sound };
        Control {
            stop: AtomicBool::new(false),
            pause: AtomicBool::new(false),
            over: AtomicBool::new(false),
            state: Mutex::new((state, Instant::now())),
            show: Box::new(show),
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn wants_pause(&self) -> bool {
        self.pause.load(Ordering::Acquire)
    }

    fn change(&self, f: impl FnOnce(&mut RecordState)) {
        let mut now = self.state();
        let before = self.state.lock().0.clone();
        f(&mut now);
        let told = RecordState { elapsed_ms: 0, ..now.clone() } != RecordState { elapsed_ms: 0, ..before };
        *self.state.lock() = (now.clone(), Instant::now());
        if told {
            (self.show)(&now);
        }
    }

    fn set(&self, phase: RecordPhase, elapsed_ms: i64) {
        self.change(|s| (s.phase, s.countdown, s.elapsed_ms) = (phase, 0, elapsed_ms));
    }

    /// The rest of the countdown.
    fn count(&self, left: Duration) {
        let seconds = left.as_millis().div_ceil(1000) as u32;
        self.change(|s| s.countdown = seconds);
    }

    /// The microphone delivers (it may be unplugged or forbidden).
    fn heard(&self, mic: bool) {
        self.change(|s| s.mic = mic);
    }

    fn state(&self) -> RecordState {
        let (s, at) = &*self.state.lock();
        let runs = s.phase == RecordPhase::Recording;
        RecordState { elapsed_ms: s.elapsed_ms + if runs { at.elapsed().as_millis() as i64 } else { 0 }, ..s.clone() }
    }
}

fn live() -> Option<Arc<Control>> {
    LIVE.lock().clone()
}

pub(crate) fn is_active() -> bool {
    LIVE.lock().is_some()
}

/// End the recording that runs (in the countdown: call it off). `false` — there is none.
pub(crate) fn stop(_app: &AppHandle) -> bool {
    match live() {
        Some(c) => {
            c.stop.store(true, Ordering::Release);
            true
        }
        None => false,
    }
}

/// `RunEvent::Exit`: a file without its end does not play.
pub(crate) fn stop_blocking() {
    let Some(c) = live() else { return };
    c.stop.store(true, Ordering::Release);
    let until = Instant::now() + EXIT_WAIT;
    while !c.over.load(Ordering::Acquire) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(windows)]
mod start {
    use super::win::capture::Source;
    use super::win::run::{record, Plan};
    use super::*;
    use crate::model::{HudKind, RecordTarget};
    use crate::screenshot::grab::Monitor;
    use crate::screenshot::session::{self, Context};
    use crate::screenshot::windows::PxRect;
    use crate::screenshot::{files, frame};
    use crate::{events, logx, picker, settings, tray};

    /// Clears the seat of the recording whatever happens to its thread.
    struct Seat(AppHandle, Arc<Control>);

    impl Drop for Seat {
        fn drop(&mut self) {
            self.1.over.store(true, Ordering::Release);
            window::close(&self.0);
            *LIVE.lock() = None;
            tray::refresh(&self.0);
        }
    }

    pub fn start(app: &AppHandle, req: RecordRequest) -> Result<(), String> {
        let app2 = app.clone();
        let ctl = Arc::new(Control::new(req.mic, req.sound, move |s| events::record_state(&app2, s)));
        {
            let mut seat = LIVE.lock();
            if seat.is_some() {
                return Err("busy: a recording is running".into());
            }
            *seat = Some(ctl.clone());
        }
        let seat = Seat(app.clone(), ctl.clone());
        let taken = session::take(app, req.session_id)?;
        let (id, ctx, monitor) = (taken.id, taken.ctx.clone(), taken.monitors[taken.current].clone());
        drop(taken); // the frozen screens
        let app = app.clone();
        std::thread::Builder::new()
            .name("liqlip-record".into())
            .spawn(move || {
                settings::remember_record(&app, req.mic, req.sound);
                let window = (req.target == RecordTarget::Window && req.window_id != 0).then_some(req.window_id as isize);
                session::close(&app, id, window.or(ctx.restore));
                session::restore_qao(&app);
                tray::refresh(&app);
                let film = film(&app, &req, &ctx, &monitor, window, &ctl);
                drop(seat);
                match film {
                    Ok(Some(film)) => done::deliver(&app, &ctx, &monitor.id, film),
                    Ok(None) => {}
                    Err(e) => {
                        logx::warn("record", &e);
                        picker::hud::show(&app, HudKind::RecordFailed, None);
                    }
                }
            })
            .map(|_| ())
            .map_err(|e| format!("failed: {e}"))
    }

    fn film(app: &AppHandle, req: &RecordRequest, ctx: &Context, m: &Monitor, window: Option<isize>, ctl: &Arc<Control>) -> Result<Option<Film>, String> {
        let whole = (0, 0, m.width as u32, m.height as u32);
        let part = match req.target {
            RecordTarget::Screen => whole,
            _ => frame::rect_to_crop(&req.rect, whole.2, whole.3).ok_or("invalid: area")?,
        };
        // An odd point at the edge would blur the whole picture (`shape::film` has even sides).
        let part = (part.0, part.1, (part.2 & !1).max(2), (part.3 & !1).max(2));
        let area = (req.target == RecordTarget::Area).then_some(PxRect { x: m.x + part.0 as i32, y: m.y + part.1 as i32, w: part.2 as i32, h: part.3 as i32 });
        window::open(app, &m.id, area)?;
        let screen = Source::Monitor { at: (m.x + m.width / 2, m.y + m.height / 2), part };
        let dir = files::folder(&ctx.settings)?;
        let name = ctx.source.as_ref().map(|s| s.name.as_str());
        let path = files::write_unique(&dir, &ctx.settings.file_name, files::stamp_of(crate::store::system_now()), name, "mp4", &[])?;
        let plan = Plan {
            source: window.map_or(screen, Source::Window),
            instead: window.map(|_| screen),
            path,
            mic: req.mic.then(|| settings::get(app).dictation.mic),
            sound: req.sound,
            card: true,
            countdown: COUNTDOWN,
        };
        let film = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| record(&plan, ctl))).unwrap_or_else(|_| Err("panicked".into()));
        if !matches!(film, Ok(Some(_))) {
            let _ = std::fs::remove_file(&plan.path);
        }
        film
    }
}

// ── Commands (§9.6) ─────────────────────────────────────────────────────────

/// Close the overlay of the session and record what it chose, after a countdown.
#[tauri::command]
pub async fn record_start(app: AppHandle, req: RecordRequest) -> Result<(), String> {
    #[cfg(windows)]
    return start::start(&app, req);
    #[cfg(not(windows))]
    {
        let _ = (app, req);
        Err("unimplemented: screen recording".into())
    }
}

#[tauri::command]
pub async fn record_state() -> Result<RecordState, String> {
    Ok(live().map(|c| c.state()).unwrap_or_default())
}

#[tauri::command]
pub async fn record_pause(on: bool) -> Result<(), String> {
    if let Some(c) = live() {
        c.pause.store(on, Ordering::Release);
    }
    Ok(())
}

#[tauri::command]
pub async fn record_stop(app: AppHandle) -> Result<(), String> {
    stop(&app);
    Ok(())
}

/// A button of the card of recording `id`; an outcome for `drag` only.
#[tauri::command]
pub async fn record_file(app: AppHandle, id: i64, action: RecordFileAction) -> Result<Option<DragOutcome>, String> {
    done::act(app, id, action).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn the_bar_hears_of_changes_and_counts_the_time_itself() {
        let told = Arc::new(AtomicUsize::new(0));
        let t = told.clone();
        let c = Control::new(true, true, move |_| {
            t.fetch_add(1, Ordering::Relaxed);
        });
        c.count(Duration::from_millis(3000));
        c.count(Duration::from_millis(2001));
        assert_eq!((told.load(Ordering::Relaxed), c.state().countdown), (0, 3));
        c.count(Duration::from_millis(2000));
        assert_eq!((told.load(Ordering::Relaxed), c.state().countdown), (1, 2));
        c.set(RecordPhase::Recording, 0);
        c.heard(true);
        std::thread::sleep(Duration::from_millis(30));
        c.heard(true);
        assert_eq!(told.load(Ordering::Relaxed), 2);
        assert!(c.state().elapsed_ms >= 30);
        c.set(RecordPhase::Paused, 40);
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!((c.state().elapsed_ms, c.state().phase), (40, RecordPhase::Paused));
    }
}
