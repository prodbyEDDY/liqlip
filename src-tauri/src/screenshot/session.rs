//! Capture sessions (owner: W6-A; ARCHITECTURE §18.3).
//!
//! A trigger (hotkey, tray, `shot_capture`, `liqlip --capture`) runs on its own short thread:
//! delay countdown (`hud:show countdown`, one per second) → remember who has the focus and
//! which app it is (record source) → hide the shelf (`picker::hide_now`, no focus return), the
//! HUD toast and the QAO, `DwmFlush` → freeze (`grab.rs`). `screen` / `window` / `repeat` go
//! straight to the commit (`commit::direct`, the focus is not touched). `region` / `text` freeze
//! EVERY monitor and read the window tree of the cursor's monitor (`targets.rs`) at the same time
//! (one short thread each; a monitor that cannot be frozen is left out, unless it is the cursor's),
//! then open a session: `shot:session` to the pre-created `capture` window, which is placed on that
//! monitor (position → size → position, as §7.4), shown, kept out of Alt+Tab (`WS_EX_TOOLWINDOW`,
//! as the shelf) and focused. While the overlay is in stage `select` and no mouse button is held (a
//! drag stays on its monitor) a follow thread moves it to the monitor under the cursor
//! (its window tree is read right after the freeze; the frames stay those of the trigger moment). A
//! trigger from the tray menu credits and refocuses the window the user was in before the
//! tray click (`focus_context`), not the menu's hidden owner. The session ends with the commit (`commit.rs` takes it) or a cancel:
//! the overlay hides, the focus goes back to the remembered window (`bring_to_front`),
//! `shot:end`, the frames are freed, the QAO comes back (unless the next capture has begun).
//!
//! A trigger while one is prepared or a session is open is ignored (SPEC §9.1); during a countdown
//! it captures at once instead. A trigger that comes while the last overlay is still closing waits
//! for it: the old hide and focus hand-back must not hit the new overlay. Window state
//! goes through Tauri on the main thread (`run_on_main_thread` + a bounded wait); the session
//! lock is never held across such a wait (`on_capture_close` runs ON the main thread).

use super::frame::Frame;
use super::grab::{self, Monitor};
use super::{commit, qao, targets, windows, ScreenshotState};
use crate::model::{HudKind, MonitorFrame, Rect, ScreenshotSettings, ShotMode, ShotPoint, ShotSession, ShotSessionMode, ShotStage, WinRect};
use crate::store::{SourceApp, LIQ_BASE};
use crate::{events, logx, picker, settings};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Cursor-follow period while the overlay selects.
const FOLLOW_TICK: Duration = Duration::from_millis(16);
/// Longest wait for a window call on the main thread.
const MAIN_WAIT: Duration = Duration::from_millis(1500);
/// Longest wait for the focus to land back on the remembered window.
const FOCUS_WAIT: Duration = Duration::from_millis(500);
/// Longest wait for the overlay to become the foreground window (Esc and Enter go there).
const OVERLAY_FOCUS_WAIT: Duration = Duration::from_millis(300);
/// Longest wait of a new trigger for the previous overlay to finish closing.
const CLOSING_WAIT: Duration = Duration::from_millis(2500);
/// Longest delay `shot_capture` accepts (the tray offers 3 / 5 / 10 s).
pub(crate) const DELAY_MAX: u32 = 10;

/// The last committed region (`repeat`, `R` in the overlay) — process memory only.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LastRegion {
    /// Monitor device name.
    pub monitor: String,
    pub rect: Rect,
}

/// What a capture remembers from the trigger moment.
#[derive(Debug, Clone)]
pub(crate) struct Context {
    /// Window that gets the focus back when the overlay closes.
    pub restore: Option<isize>,
    /// Application that had the focus — the record's source.
    pub source: Option<SourceApp>,
    pub settings: ScreenshotSettings,
}

/// An open overlay session.
pub(crate) struct Active {
    pub id: i64,
    pub mode: ShotSessionMode,
    pub monitors: Vec<Monitor>,
    /// One frozen frame per monitor, same order.
    pub frames: Vec<Arc<Frame>>,
    /// Monitor the overlay is on.
    pub current: usize,
    /// Window tree per monitor, same order; `None` — not read yet.
    pub trees: Vec<Option<Vec<WinRect>>>,
    /// The cursor when the overlay came to its monitor (screen px).
    pub cursor: Option<(i32, i32)>,
    pub stage: ShotStage,
    pub ctx: Context,
}

/// `ScreenshotState.capture`: the trigger in preparation, the open session, the last region.
#[derive(Default)]
pub(crate) struct SessionState {
    next_id: i64,
    next_token: u64,
    /// Token of the trigger being prepared (between `begin` and its session / its freeze).
    busy: Option<u64>,
    /// The prepared trigger that is still counting down.
    countdown: Option<u64>,
    active: Option<Active>,
    /// A taken session is still being closed on screen (hide, focus hand-back).
    closing: bool,
    last_region: Option<LastRegion>,
}

impl SessionState {
    /// A trigger may start only when nothing is prepared or open; `Some(token)` marks it. A
    /// countdown gives way: the new trigger takes over and the old one ends quietly.
    pub(crate) fn begin(&mut self) -> Option<u64> {
        if self.active.is_some() || self.busy.is_some() && self.busy != self.countdown {
            return None;
        }
        self.countdown = None;
        self.next_token += 1;
        self.busy = Some(self.next_token);
        self.busy
    }

    /// The trigger `token` is over without a session (frozen for a direct commit, or failed).
    pub(crate) fn release(&mut self, token: u64) {
        if self.busy == Some(token) {
            self.busy = None;
        }
    }

    pub(crate) fn start_countdown(&mut self, token: u64) {
        if self.busy == Some(token) {
            self.countdown = Some(token);
        }
    }

    /// The countdown is over: `true` — the capture is still ours to take.
    pub(crate) fn end_countdown(&mut self, token: u64) -> bool {
        let ours = self.busy == Some(token);
        if ours {
            self.countdown = None;
        }
        ours
    }

    fn holds(&self, token: u64) -> bool {
        self.busy == Some(token)
    }

    /// Nothing is prepared or open.
    pub(crate) fn is_idle(&self) -> bool {
        self.busy.is_none() && self.active.is_none()
    }

    /// Open the session prepared by `token`; returns its id.
    pub(crate) fn open(&mut self, token: u64, mut a: Active) -> i64 {
        self.release(token);
        self.next_id += 1;
        a.id = self.next_id;
        self.active = Some(a);
        self.next_id
    }

    pub(crate) fn set_stage(&mut self, id: i64, stage: ShotStage) -> bool {
        match self.active.as_mut() {
            Some(a) if a.id == id => {
                a.stage = stage;
                true
            }
            _ => false,
        }
    }

    /// End the session `id` and hand it over (frames included). Whoever takes it must [`close`] it.
    pub(crate) fn take(&mut self, id: i64) -> Option<Active> {
        if self.active.as_ref().is_some_and(|a| a.id == id) {
            self.closing = true;
            self.active.take()
        } else {
            None
        }
    }

    pub(crate) fn remember(&mut self, monitor: &str, rect: Rect) {
        self.last_region = Some(LastRegion { monitor: monitor.to_string(), rect });
    }

    pub(crate) fn last_region(&self) -> Option<&LastRegion> {
        self.last_region.as_ref()
    }

    /// The open session as the overlay sees it.
    pub(crate) fn session(&self) -> Option<ShotSession> {
        let a = self.active.as_ref()?;
        let m = a.monitors.get(a.current)?;
        Some(ShotSession {
            id: a.id,
            mode: a.mode,
            monitor: MonitorFrame {
                index: a.current as u32,
                id: m.id.clone(),
                x: m.x,
                y: m.y,
                width: m.width,
                height: m.height,
                scale: m.scale,
                frame_url: frame_url(a.id, a.current),
            },
            windows: a.trees.get(a.current).cloned().flatten().unwrap_or_default(),
            cursor: a.cursor.map(|(x, y)| ShotPoint { x: (x - m.x).clamp(0, m.width - 1), y: (y - m.y).clamp(0, m.height - 1) }),
            last_region: self.last_region.as_ref().filter(|l| l.monitor == m.id).map(|l| l.rect),
            quick: a.ctx.settings.quick,
            magnifier: a.ctx.settings.magnifier,
            dimensions: a.ctx.settings.dimensions,
        })
    }

    fn frame(&self, id: i64, monitor: usize) -> Option<Arc<Frame>> {
        self.active.as_ref().filter(|a| a.id == id)?.frames.get(monitor).cloned()
    }
}

/// `http://liq.localhost/shot/<session>/<index>.bmp` (§18.3).
pub(crate) fn frame_url(session: i64, index: usize) -> String {
    format!("{LIQ_BASE}/shot/{session}/{index}.bmp")
}

fn with_state<T>(app: &AppHandle, f: impl FnOnce(&mut SessionState) -> T) -> Option<T> {
    let st = app.try_state::<ScreenshotState>()?;
    let mut guard = st.capture.lock();
    Some(f(&mut guard))
}

/// Run `f` on the main thread and wait for it (bounded). Never call it with a lock held that
/// the main thread may want.
fn on_main<T: Send + 'static>(app: &AppHandle, f: impl FnOnce(&AppHandle) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    let app2 = app.clone();
    if let Err(e) = app.run_on_main_thread(move || {
        let _ = tx.send(f(&app2));
    }) {
        logx::warn("screenshot", &format!("main thread: {e}"));
        return None;
    }
    rx.recv_timeout(MAIN_WAIT).ok()
}

// ── Commands' logic ─────────────────────────────────────────────────────────

/// `shot_capture { mode, delay? }` (also the hotkeys, the tray, `liqlip --capture`): returns at
/// once; the capture runs on its own thread. Ignored while a capture is prepared or open.
pub(crate) fn capture(app: &AppHandle, mode: ShotMode, delay: Option<u32>) -> Result<(), String> {
    // The same key starts and stops a recording (§21).
    if mode == ShotMode::Record && crate::record::stop(app) {
        return Ok(());
    }
    let delay = delay.unwrap_or(0);
    if delay > DELAY_MAX {
        return Err(format!("invalid: delay {delay} s (at most {DELAY_MAX})"));
    }
    let Some(token) = with_state(app, SessionState::begin).ok_or("failed: screenshots are not ready")? else {
        logx::warn("screenshot", "trigger ignored: a capture is already open");
        return Ok(());
    };
    let app2 = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-shot".into()).spawn(move || run(&app2, mode, delay, token));
    if let Err(e) = spawned {
        with_state(app, |s| s.release(token));
        return Err(format!("failed: {e}"));
    }
    Ok(())
}

/// `shot_session` — the open session, `None` when there is none.
pub(crate) fn current(app: &AppHandle) -> Result<Option<ShotSession>, String> {
    Ok(with_state(app, |s| s.session()).flatten())
}

/// `shot_stage { sessionId, stage }`. A stale id is ignored (the overlay may report after the
/// session ended).
pub(crate) fn stage(app: &AppHandle, session_id: i64, stage: ShotStage) -> Result<(), String> {
    with_state(app, |s| s.set_stage(session_id, stage));
    Ok(())
}

/// `shot_cancel { sessionId }` (idempotent).
pub(crate) fn cancel(app: &AppHandle, session_id: i64) -> Result<(), String> {
    end(app, session_id);
    Ok(())
}

/// The `capture` window got `CloseRequested` (Alt+F4) — ON the main thread: end the session on
/// a short thread (ending waits for main-thread window calls). `lib.rs` hides the window.
pub(crate) fn on_capture_close(app: &AppHandle) {
    let Some(id) = with_state(app, |s| s.active.as_ref().map(|a| a.id)).flatten() else { return };
    let app2 = app.clone();
    let _ = std::thread::Builder::new().name("liqlip-shot-close".into()).spawn(move || {
        end(&app2, id);
    });
}

/// The frame a `/shot/…` URL names (`frame.rs`).
pub(crate) fn frame(app: &AppHandle, session_id: i64, monitor: usize) -> Option<Arc<Frame>> {
    with_state(app, |s| s.frame(session_id, monitor)).flatten()
}

/// For the commit: end the session `id` and hand it over.
pub(crate) fn take(app: &AppHandle, session_id: i64) -> Result<Active, String> {
    with_state(app, |s| s.take(session_id)).flatten().ok_or_else(|| format!("not_found: session {session_id}"))
}

/// Remember the committed region of an overlay shot (`repeat`).
pub(crate) fn remember(app: &AppHandle, monitor: &str, rect: Rect) {
    with_state(app, |s| s.remember(monitor, rect));
}

/// Close a taken session on screen: hide the overlay, give the focus back to the remembered
/// window (Ctrl+V goes there at once), `shot:end`. Then the next trigger may go on.
pub(crate) fn close(app: &AppHandle, id: i64, restore: Option<isize>) {
    hide_overlay(app);
    if let Some(h) = restore {
        give_focus(h);
    }
    events::shot_end(app, id);
    with_state(app, |s| s.closing = false);
}

/// Nothing is prepared or open.
pub(crate) fn is_idle(app: &AppHandle) -> bool {
    with_state(app, |s| s.is_idle()).unwrap_or(true)
}

/// Bring the QAO back after a capture — not over the next one, which has already hidden it and
/// brings it back itself. Checked under the session lock: a trigger that begins later hides the
/// QAO after this (`qao` never takes this lock, and never blocks).
pub(crate) fn restore_qao(app: &AppHandle) {
    with_state(app, |s| {
        if s.is_idle() {
            qao::restore_after_capture(app);
        }
    });
}

/// Cancel: take the session, close it, free its frames, bring the QAO back.
fn end(app: &AppHandle, id: i64) -> bool {
    let Some(a) = with_state(app, |s| s.take(id)).flatten() else { return false };
    let restore = a.ctx.restore;
    drop(a); // the frozen frames
    close(app, id, restore);
    restore_qao(app);
    true
}

// ── The trigger ─────────────────────────────────────────────────────────────

fn run(app: &AppHandle, mode: ShotMode, delay: u32, token: u64) {
    if delay > 0 {
        with_state(app, |s| s.start_countdown(token));
        for left in (1..=delay).rev() {
            if with_state(app, |s| s.holds(token)) != Some(true) {
                return; // another trigger took over
            }
            picker::hud::show(app, HudKind::Countdown, Some(left.to_string()));
            std::thread::sleep(Duration::from_secs(1));
        }
        if with_state(app, |s| s.end_countdown(token)) != Some(true) {
            return;
        }
    }
    wait_closed(app);
    let result = trigger(app, mode, token);
    with_state(app, |s| s.release(token));
    if let Err(e) = result {
        logx::warn("screenshot", &format!("capture failed: {e}"));
        picker::hud::show(app, HudKind::ShotFailed, None);
        restore_qao(app);
    }
}

/// The previous overlay may still be closing (its hide waits for the main thread, the focus
/// hand-back up to [`FOCUS_WAIT`]). Bounded: a stuck close never blocks captures for good.
fn wait_closed(app: &AppHandle) {
    let until = Instant::now() + CLOSING_WAIT;
    while with_state(app, |s| s.closing) == Some(true) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn trigger(app: &AppHandle, mode: ShotMode, token: u64) -> Result<(), String> {
    // "Copy text from screen" without any OCR language pack: say so instead of an overlay
    // whose result could only fail (INT-5, HUD `text_unavailable`).
    if mode == ShotMode::Text && !crate::ocr::has_languages() {
        picker::hud::show(app, HudKind::TextUnavailable, None);
        return Ok(());
    }
    let settings = settings::get(app);
    // Who has the focus — before any window of ours moves.
    let (restore, source) = focus_context(app);
    // Our windows out of the picture (capture and QAO also carry WDA_EXCLUDEFROMCAPTURE).
    let hid_shelf = hide_shelf(app);
    let hid_hud = hide_hud(app);
    qao::hide_for_capture(app);
    if hid_shelf || hid_hud {
        grab::dwm_flush();
    }
    let monitors = grab::monitors();
    if monitors.is_empty() {
        return Err("failed: no monitor".into());
    }
    let cursor = grab::cursor_pos();
    let at_cursor = cursor.and_then(|p| grab::monitor_at(&monitors, p)).unwrap_or(0);
    let ctx = Context { restore, source, settings: settings.screenshot.clone() };
    let direct = |m: &Monitor, crop: Option<(u32, u32, u32, u32)>| -> Result<(), String> {
        let frame = grab::grab(m)?;
        with_state(app, |s| s.release(token)); // the next trigger may start while this one commits
        if let Some(h) = refocus_after_direct(hid_shelf, restore) {
            give_focus(h);
        }
        let crop = crop.unwrap_or((0, 0, frame.width(), frame.height()));
        commit::direct(app, &ctx, m, frame, crop).map(|_| ())
    };
    match mode {
        ShotMode::Screen => direct(&monitors[at_cursor], None),
        ShotMode::Window => {
            // The desktop window spans the whole virtual screen: it is "no window" (the monitor
            // under the cursor), not the monitor that holds the virtual screen's centre.
            let target = restore.filter(|&h| !win::is_desktop_window(h)).and_then(grab::window_bounds);
            match target.and_then(|b| window_crop(&monitors, b)) {
                Some((i, crop)) => direct(&monitors[i], Some(crop)),
                // No usable window (the desktop has the focus): the monitor under the cursor.
                None => direct(&monitors[at_cursor], None),
            }
        }
        ShotMode::Repeat => {
            let last = with_state(app, |s| s.last_region().cloned()).flatten();
            let found = last.and_then(|l| {
                let i = monitors.iter().position(|m| m.id == l.monitor)?;
                let crop = super::frame::rect_to_crop(&l.rect, monitors[i].width as u32, monitors[i].height as u32)?;
                Some((i, crop))
            });
            match found {
                Some((i, crop)) => direct(&monitors[i], Some(crop)),
                // Nothing to repeat (or its monitor is gone): pick a region.
                None => overlay(app, token, ShotSessionMode::Region, monitors, at_cursor, cursor, ctx),
            }
        }
        ShotMode::Region => overlay(app, token, ShotSessionMode::Region, monitors, at_cursor, cursor, ctx),
        ShotMode::Text => overlay(app, token, ShotSessionMode::Text, monitors, at_cursor, cursor, ctx),
        ShotMode::Record => {
            let mode = if crate::record::SUPPORTED { ShotSessionMode::Record } else { ShotSessionMode::Region };
            overlay(app, token, mode, monitors, at_cursor, cursor, ctx)
        }
    }
}

/// A capture without overlay leaves the focus alone — unless the trigger hid an open shelf: it
/// hides at once without handing the focus back (`picker::hide_now`), so the window it was
/// summoned from gets it back here, as the overlay's close does (W7-R1; Ctrl+V goes there).
pub(crate) fn refocus_after_direct(hid_shelf: bool, restore: Option<isize>) -> Option<isize> {
    restore.filter(|_| hid_shelf)
}

/// The monitor holding a window's centre and the window's bounds as a crop of that monitor's
/// frame (a window across monitors is cut at the edge — §9.10).
pub(crate) fn window_crop(monitors: &[Monitor], (l, t, r, b): (i32, i32, i32, i32)) -> Option<(usize, (u32, u32, u32, u32))> {
    let centre = (l + (r - l) / 2, t + (b - t) / 2);
    let i = grab::monitor_at(monitors, centre)?;
    let m = &monitors[i];
    let crop = super::frame::clamp_crop(l - m.x, t - m.y, u32::try_from(r - l).ok()?, u32::try_from(b - t).ok()?, m.width as u32, m.height as u32)?;
    Some((i, crop))
}

#[allow(clippy::too_many_arguments)]
fn overlay(
    app: &AppHandle,
    token: u64,
    mode: ShotSessionMode,
    monitors: Vec<Monitor>,
    current: usize,
    cursor: Option<(i32, i32)>,
    ctx: Context,
) -> Result<(), String> {
    let (frames, windows) = freeze(&monitors, current, cursor);
    let (monitors, frames, current) = usable(monitors, frames, current)?;
    let multi_monitor = monitors.len() > 1;
    let place_on = monitors[current].clone();
    let mut trees = vec![None; monitors.len()];
    trees[current] = Some(windows);
    let active = Active { id: 0, mode, monitors, frames, current, trees, cursor, stage: ShotStage::Select, ctx };
    let (id, payload) = with_state(app, |s| {
        let id = s.open(token, active);
        (id, s.session())
    })
    .ok_or("failed: screenshots are not ready")?;
    // The overlay starts loading the frame while it is still hidden.
    if let Some(p) = &payload {
        events::shot_session(app, p);
    }
    if !show_overlay(app, id, &place_on) {
        // Cancelled before it could show (Alt+F4, an instant Esc): nothing failed.
        if !end(app, id) {
            return Ok(());
        }
        return Err("failed: the capture window could not be shown".into());
    }
    confirm_focus(app);
    // Single-monitor captures can never switch monitors and already have their window tree:
    // avoid spawning the 60 Hz follow loop and tree-reader thread.
    if multi_monitor {
        let app2 = app.clone();
        let _ = std::thread::Builder::new().name("liqlip-shot-follow".into()).spawn(move || follow(&app2, id));
    }
    Ok(())
}

/// Freeze every monitor and read the window tree of `current`, all at once: one GDI grab per
/// thread (each has its own DCs), so the overlay waits for the slowest one, not for their sum.
fn freeze(monitors: &[Monitor], current: usize, cursor: Option<(i32, i32)>) -> (Vec<Result<Frame, String>>, Vec<WinRect>) {
    std::thread::scope(|s| {
        let grabs: Vec<_> = monitors.iter().map(|m| s.spawn(|| grab::grab(m))).collect();
        let windows = targets::enumerate(&monitors[current], cursor);
        let frames = grabs.into_iter().map(|g| g.join().unwrap_or_else(|_| Err("failed: grab thread".into()))).collect();
        (frames, windows)
    })
}

/// The monitors that could be frozen, with their frames, and the index of `current` among them.
/// One dead display must not cost the capture; the cursor's own monitor must be there.
#[allow(clippy::type_complexity)]
pub(crate) fn usable(monitors: Vec<Monitor>, frames: Vec<Result<Frame, String>>, current: usize) -> Result<(Vec<Monitor>, Vec<Arc<Frame>>, usize), String> {
    let (mut ms, mut fs, mut at) = (Vec::new(), Vec::new(), 0);
    for (i, (m, f)) in monitors.into_iter().zip(frames).enumerate() {
        match f {
            Ok(f) => {
                if i == current {
                    at = ms.len();
                }
                ms.push(m);
                fs.push(Arc::new(f));
            }
            Err(e) if i == current => return Err(e),
            Err(e) => logx::warn("screenshot", &format!("monitor {} left out: {e}", m.id)),
        }
    }
    Ok((ms, fs, at))
}

/// The overlay follows the cursor to another monitor only while it selects and no mouse button
/// is held: the stage turns `frame` only once a region is chosen, so a held button is a drag in
/// progress (or a click about to pick a window) — it stays on its monitor (a region across
/// monitors is out of scope, SPEC §9.10) instead of being reset on the next one.
pub(crate) fn may_follow(stage: ShotStage, button_down: bool) -> bool {
    stage == ShotStage::Select && !button_down
}

/// While the session is open and selecting, move the overlay to the monitor under the cursor.
/// First the window trees of the other monitors are read (on a thread of their own), while they
/// still look as they did when they were frozen — and a switch does not wait for the walk.
fn follow(app: &AppHandle, id: i64) {
    let app2 = app.clone();
    let _ = std::thread::Builder::new().name("liqlip-shot-trees".into()).spawn(move || read_trees(&app2, id));
    loop {
        std::thread::sleep(FOLLOW_TICK);
        let Some((stage, current)) = with_state(app, |s| s.active.as_ref().filter(|a| a.id == id).map(|a| (a.stage, a.current))).flatten() else {
            return;
        };
        if !may_follow(stage, win::mouse_button_down()) {
            continue;
        }
        let Some(cursor) = grab::cursor_pos() else { continue };
        let target = with_state(app, |s| {
            let a = s.active.as_ref().filter(|a| a.id == id)?;
            let next = grab::monitor_at(&a.monitors, cursor).filter(|&i| i != current)?;
            Some((next, a.monitors[next].clone(), a.trees[next].is_some()))
        })
        .flatten();
        let Some((next, monitor, known)) = target else { continue };
        let read = (!known).then(|| targets::enumerate(&monitor, Some(cursor)));
        // The walk takes a while: a press that began meanwhile keeps the overlay where it is.
        if win::mouse_button_down() {
            continue;
        }
        let payload = with_state(app, |s| {
            let a = s.active.as_mut().filter(|a| a.id == id && a.stage == ShotStage::Select)?;
            a.current = next;
            a.cursor = Some(cursor);
            if a.trees[next].is_none() {
                a.trees[next] = read;
            }
            s.session()
        })
        .flatten();
        let Some(payload) = payload else { continue };
        // The page first: it drops the old monitor's picture before the window lands on the new one.
        events::shot_session(app, &payload);
        move_overlay(app, id, &monitor);
    }
}

fn read_trees(app: &AppHandle, id: i64) {
    let missing = |s: &mut SessionState| {
        let a = s.active.as_ref().filter(|a| a.id == id)?;
        let i = a.trees.iter().position(Option::is_none)?;
        Some((i, a.monitors[i].clone()))
    };
    while let Some((i, m)) = with_state(app, missing).flatten() {
        let tree = targets::enumerate(&m, None);
        with_state(app, |s| {
            if let Some(a) = s.active.as_mut().filter(|a| a.id == id) {
                a.trees[i].get_or_insert(tree);
            }
        });
    }
}

// ── Focus, our windows ──────────────────────────────────────────────────────

/// The window to give the focus back to and the app to credit. The shelf in front → its own
/// remembered paste target (the user's context did not change — also when the trigger is the
/// shelf's own actions menu: the shelf closes right before the command and hands the focus back
/// asynchronously). No foreground window at all (mid-switch) → wait up to [`FG_SETTLE`] for
/// one, then fall back to the shelf's target too. A tray pick ([`is_tray_click`]: the tray
/// menu's invisible owner or a taskbar has the foreground) → the window the user was working in
/// before: the topmost [`is_work_window`] in z-order (else the shelf's target). Otherwise the
/// foreground window (any: the desktop, the settings window); the source app only for an
/// application window (`paste::focus::target_for` — never ours, the desktop or the taskbar).
/// Unlike `capture_target` this never changes the shelf's paste target.
#[cfg(native)]
fn focus_context(app: &AppHandle) -> (Option<isize>, Option<SourceApp>) {
    use crate::paste::focus;
    let mut fg = focus::foreground();
    let settle_until = Instant::now() + FG_SETTLE;
    while fg == 0 && Instant::now() < settle_until {
        std::thread::sleep(Duration::from_millis(10));
        fg = focus::foreground();
    }
    if fg != 0 && focus::picker_hwnd(app) != Some(fg) && win::is_tray_click_window(fg) {
        fg = win::last_work_window().unwrap_or(0);
    }
    let shelf_target = fg == 0 || focus::picker_hwnd(app) == Some(fg);
    let target = if shelf_target { focus::current() } else { focus::target_for(app, fg) };
    let restore = if shelf_target { target.as_ref().map(|t| t.hwnd) } else { Some(fg) };
    let source = target.map(|t| SourceApp { exe: t.info.exe, name: t.info.name });
    (restore, source)
}

/// How long a trigger waits for a foreground window when there is none (a focus hand-off in
/// flight).
#[cfg(native)]
const FG_SETTLE: Duration = Duration::from_millis(200);

/// Taskbar surfaces (the notification area and its overflow flyouts, Windows 10 and 11). The
/// desktop (`Progman`, `WorkerW`) is not one: it is a real "where the user was".
const TASKBAR_CLASSES: [&str; 4] =
    ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland"];

/// The foreground window says "a pick in the notification area", not "the user works here":
/// an invisible window of ours — the tray menu's owner (tray-icon 0.23.1 `show_tray_menu`
/// calls `SetForegroundWindow` on its hidden, never shown window before `TrackPopupMenu`, and
/// it keeps the foreground after the pick) — or a taskbar.
pub(crate) fn is_tray_click(own_process: bool, visible: bool, class: &str) -> bool {
    (own_process && !visible) || TASKBAR_CLASSES.contains(&class)
}

/// The desktop has the focus: there is no active window to capture.
pub(crate) fn is_desktop(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW")
}

/// What the tray fallback knows about a top-level window.
#[derive(Debug, Clone, Default)]
pub(crate) struct WindowFacts {
    pub own_process: bool,
    pub visible: bool,
    pub minimized: bool,
    pub cloaked: bool,
    /// `GWL_EXSTYLE`.
    pub ex_style: u32,
    pub class: String,
}

/// `WS_EX_TOOLWINDOW` / `WS_EX_NOACTIVATE` (winuser.h values).
const EX_TOOLWINDOW: u32 = 0x0000_0080;
const EX_NOACTIVATE: u32 = 0x0800_0000;

/// A top-level window the user could have been working in: visible, not minimized, not cloaked
/// (another virtual desktop, a suspended app), not ours, not a shell surface, and one that can
/// be active — "a top-level window created with [`WS_EX_NOACTIVATE`] does not become the
/// foreground window when the user clicks it"; a `WS_EX_TOOLWINDOW` is a floating palette or a
/// tooltip, kept out of the taskbar and Alt+Tab (learn.microsoft.com, Extended Window Styles).
pub(crate) fn is_work_window(w: &WindowFacts) -> bool {
    w.visible
        && !w.minimized
        && !w.cloaked
        && !w.own_process
        && w.ex_style & (EX_TOOLWINDOW | EX_NOACTIVATE) == 0
        && !crate::paste::focus::is_shell_class(&w.class)
}

#[cfg(not(native))]
fn focus_context(_app: &AppHandle) -> (Option<isize>, Option<SourceApp>) {
    (None, None)
}

#[cfg(native)]
fn give_focus(h: isize) {
    if !crate::paste::focus::bring_to_front(h, FOCUS_WAIT) {
        logx::warn("screenshot", "focus not given back (the window is gone, minimized or refused)");
    }
}

#[cfg(not(native))]
fn give_focus(_h: isize) {}

/// Hide an open shelf at once, without giving focus anywhere (the overlay takes it next).
fn hide_shelf(app: &AppHandle) -> bool {
    let h = picker::hwnds().map(|h| h.picker).unwrap_or(0);
    if h == 0 || !win::is_visible(h) {
        return false;
    }
    picker::hide_now(app);
    true
}

/// A toast at the cursor (e.g. the last countdown second) must not be frozen into the shot.
fn hide_hud(app: &AppHandle) -> bool {
    let h = picker::hwnds().map(|h| h.hud).unwrap_or(0);
    if h == 0 || !win::is_visible(h) {
        return false;
    }
    on_main(app, move |_| win::hide(h)).is_some()
}

/// Position → size → position (physical): moving onto a monitor with another scale makes tao
/// apply `WM_DPICHANGED`'s suggested rect during the first move; the size and the second move
/// then set the exact geometry (as `picker::apply_geometry`).
fn place(w: &tauri::WebviewWindow, m: &Monitor) {
    windows::place(w, windows::PxRect { x: m.x, y: m.y, w: m.width, h: m.height });
}

fn capture_hwnd(w: &tauri::WebviewWindow) -> isize {
    windows::hwnd(w).unwrap_or(0)
}

/// The session `id` is open. A window call posted to a busy main thread may run after its caller
/// gave up waiting: it must not show an overlay nobody closes, or hide the next session's.
fn is_open(app: &AppHandle, id: i64) -> bool {
    with_state(app, |s| s.active.as_ref().is_some_and(|a| a.id == id)).unwrap_or(false)
}

/// Place, show and focus the overlay on `m`. `false` when the window is missing or would not
/// show, or the session is over.
fn show_overlay(app: &AppHandle, id: i64, m: &Monitor) -> bool {
    let m = m.clone();
    on_main(app, move |app| {
        if !is_open(app, id) {
            return false;
        }
        let Some(w) = app.get_webview_window(events::CAPTURE) else { return false };
        let h = capture_hwnd(&w);
        place(&w, &m);
        // tao rewrites GWL_EXSTYLE on show: WS_EX_TOOLWINDOW before and after (as the shelf).
        win::apply_toolwindow(h);
        let shown = w.show();
        win::apply_toolwindow(h);
        place(&w, &m); // a DPI change deferred to the first show is corrected
        if let Err(e) = w.set_focus() {
            logx::warn("screenshot", &format!("overlay focus: {e}"));
        }
        if let Err(e) = &shown {
            logx::warn("screenshot", &format!("overlay show: {e}"));
        }
        shown.is_ok()
    })
    .unwrap_or(false)
}

/// The overlay takes the keys (Esc, Enter): make sure it really is the foreground window — Windows
/// may refuse the first request (`liqlip --capture` from a script, a capture after a countdown).
#[cfg(native)]
fn confirm_focus(app: &AppHandle) {
    let h = app.get_webview_window(events::CAPTURE).map(|w| capture_hwnd(&w)).unwrap_or(0);
    if h != 0 && !crate::paste::focus::bring_to_front(h, OVERLAY_FOCUS_WAIT) {
        logx::warn("screenshot", "the overlay did not get the focus (a click on it does)");
    }
}

#[cfg(not(native))]
fn confirm_focus(_app: &AppHandle) {}

fn move_overlay(app: &AppHandle, id: i64, m: &Monitor) {
    let m = m.clone();
    on_main(app, move |app| {
        if !is_open(app, id) {
            return;
        }
        if let Some(w) = app.get_webview_window(events::CAPTURE) {
            place(&w, &m);
        }
    });
}

fn hide_overlay(app: &AppHandle) {
    on_main(app, |app| {
        if with_state(app, |s| s.active.is_some()) == Some(true) {
            return; // late: the next session is open
        }
        if let Some(w) = app.get_webview_window(events::CAPTURE) {
            let h = capture_hwnd(&w);
            win::apply_toolwindow(h);
            if let Err(e) = w.hide() {
                logx::warn("screenshot", &format!("overlay hide: {e}"));
            }
            win::apply_toolwindow(h);
        }
    });
}

// ── `liqlip --capture [mode]` ───────────────────────────────────────────────

/// The capture mode a command line asks for: `--capture` (region), `--capture <mode>` or
/// `--capture=<mode>`; `None` without `--capture` or with an unknown mode.
pub(crate) fn capture_arg(args: &[String]) -> Option<ShotMode> {
    let mode = |s: &str| match s.to_ascii_lowercase().as_str() {
        "region" => Some(ShotMode::Region),
        "screen" => Some(ShotMode::Screen),
        "window" => Some(ShotMode::Window),
        "repeat" => Some(ShotMode::Repeat),
        "text" => Some(ShotMode::Text),
        "record" => Some(ShotMode::Record),
        _ => None,
    };
    let i = args.iter().position(|a| a == "--capture" || a.starts_with("--capture="))?;
    if let Some(v) = args[i].strip_prefix("--capture=") {
        return mode(v);
    }
    match args.get(i + 1).filter(|a| !a.starts_with("--")) {
        Some(v) => mode(v),
        None => Some(ShotMode::Region),
    }
}

/// A second launch's arguments (single-instance, `lib.rs`): `true` when they asked for a capture
/// (and it was started); the caller summons the shelf otherwise.
pub(crate) fn handle_args(app: &AppHandle, args: &[String]) -> bool {
    let Some(mode) = capture_arg(args) else { return false };
    if let Err(e) = capture(app, mode, None) {
        logx::warn("screenshot", &format!("--capture: {e}"));
    }
    true
}

// ── Win32 helpers (thread-safe calls) ───────────────────────────────────────

#[cfg(windows)]
mod win {
    use super::WindowFacts;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetAncestor, GetClassNameW, GetWindowLongPtrW, GetWindowLongW, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow, GA_ROOTOWNER, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut core::ffi::c_void)
    }

    fn class_of(h: isize) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: the wrapper passes the buffer length.
        let n = unsafe { GetClassNameW(hwnd(h), &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn pid_of(h: isize) -> u32 {
        let mut pid = 0u32;
        // SAFETY: out-pointer to a local; an invalid handle leaves 0.
        unsafe { GetWindowThreadProcessId(hwnd(h), Some(&mut pid)) };
        pid
    }

    /// Facts of a top-level window (plain queries; any handle value is accepted).
    /// https://learn.microsoft.com/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute (`DWMWA_CLOAKED`)
    fn facts(h: isize) -> WindowFacts {
        // SAFETY: no arguments.
        let me = unsafe { GetCurrentProcessId() };
        // SAFETY: plain query; NULL for an invalid handle.
        let root = unsafe { GetAncestor(hwnd(h), GA_ROOTOWNER) }.0 as isize;
        let mut cloaked = 0u32;
        // SAFETY: a u32 out-value of the size passed; failure leaves 0 (not cloaked).
        let _ = unsafe { DwmGetWindowAttribute(hwnd(h), DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut core::ffi::c_void, 4) };
        // SAFETY: plain window queries.
        unsafe {
            WindowFacts {
                own_process: pid_of(h) == me || (root != 0 && pid_of(root) == me),
                visible: IsWindowVisible(hwnd(h)).as_bool(),
                minimized: IsIconic(hwnd(h)).as_bool(),
                cloaked: cloaked != 0,
                ex_style: GetWindowLongW(hwnd(h), GWL_EXSTYLE) as u32,
                class: class_of(h),
            }
        }
    }

    /// [`super::is_tray_click`] for a real window.
    pub fn is_tray_click_window(h: isize) -> bool {
        let f = facts(h);
        super::is_tray_click(f.own_process, f.visible, &f.class)
    }

    /// [`super::is_desktop`] for a real window.
    pub fn is_desktop_window(h: isize) -> bool {
        super::is_desktop(&class_of(h))
    }

    unsafe extern "system" fn first_work_window(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `&mut isize` passed by `last_work_window`, alive for the
        // synchronous enumeration.
        let found = unsafe { &mut *(data.0 as *mut isize) };
        if super::is_work_window(&facts(h.0 as isize)) {
            *found = h.0 as isize;
            return BOOL(0); // stop
        }
        BOOL(1)
    }

    /// The topmost window the user could have been working in. `EnumWindows` hands top-level
    /// windows over in z-order, topmost first — the same order the overlay's window picking
    /// (`targets.rs`, the Liquid Tools / ShareX port) relies on.
    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-enumwindows
    pub fn last_work_window() -> Option<isize> {
        let mut found: isize = 0;
        // SAFETY: callback + pointer to a local that outlives the synchronous enumeration; a
        // callback that stops the walk makes EnumWindows report an error, which is ignored.
        let _ = unsafe { EnumWindows(Some(first_work_window), LPARAM(&mut found as *mut isize as isize)) };
        (found != 0).then_some(found)
    }

    /// Any mouse button physically down. `GetAsyncKeyState` reads the physical buttons (a
    /// swapped mouse is covered by asking all of them); 0 on failure reads as "up".
    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getasynckeystate
    pub fn mouse_button_down() -> bool {
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
            .iter()
            // SAFETY: plain query.
            .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
    }

    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-iswindowvisible
    pub fn is_visible(h: isize) -> bool {
        // SAFETY: any handle value is accepted.
        unsafe { IsWindowVisible(hwnd(h)).as_bool() }
    }

    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-showwindow
    pub fn hide(h: isize) {
        // SAFETY: own window, main thread.
        let _ = unsafe { ShowWindow(hwnd(h), SW_HIDE) };
    }

    /// Out of Alt+Tab: `WS_EX_TOOLWINDOW` on, `WS_EX_APPWINDOW` off, flushed with
    /// `SWP_FRAMECHANGED` (same helper as the shelf, `picker/win.rs`, which is private there).
    /// https://learn.microsoft.com/windows/win32/winmsg/extended-window-styles
    pub fn apply_toolwindow(h: isize) {
        if h == 0 {
            return;
        }
        // SAFETY: own window; style read-modify-write.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            let want = (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            if want != ex {
                SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, want);
                let _ = SetWindowPos(hwnd(h), None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod win {
    pub use crate::mac::shell::{hide, is_desktop_window, is_tray_click_window, is_visible, last_work_window, mouse_button_down};
    pub use crate::mac::window::frozen_screen as apply_toolwindow;
}

#[cfg(not(native))]
mod win {
    pub fn is_desktop_window(_h: isize) -> bool {
        false
    }
    pub fn mouse_button_down() -> bool {
        false
    }
    pub fn is_visible(_h: isize) -> bool {
        false
    }
    pub fn hide(_h: isize) {}
    pub fn apply_toolwindow(_h: isize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(id: &str, x: i32, w: i32) -> Monitor {
        Monitor { id: id.into(), x, y: 0, width: w, height: 1000, scale: 1.25 }
    }

    fn active(monitors: Vec<Monitor>) -> Active {
        let frames = monitors.iter().map(|m| Arc::new(Frame::new(m.width as u32, m.height as u32).unwrap())).collect();
        let mut trees = vec![None; monitors.len()];
        trees[0] = Some(vec![WinRect { x: 1, y: 2, w: 30, h: 40, children: vec![], id: 0 }]);
        Active {
            id: 0,
            mode: ShotSessionMode::Region,
            monitors,
            frames,
            current: 0,
            trees,
            cursor: Some((-60, 10)),
            stage: ShotStage::Select,
            ctx: Context { restore: None, source: None, settings: ScreenshotSettings::default() },
        }
    }

    #[test]
    fn one_capture_at_a_time() {
        let mut s = SessionState::default();
        let t1 = s.begin().unwrap();
        assert_eq!(s.begin(), None, "a second trigger while one is prepared is ignored");
        let id = s.open(t1, active(vec![mon("A", 0, 100)]));
        assert_eq!(id, 1);
        assert_eq!(s.begin(), None, "… and while a session is open");
        assert!(s.take(2).is_none(), "a stale id takes nothing");
        assert!(s.take(id).is_some());
        assert!(s.session().is_none());
        let t2 = s.begin().unwrap();
        assert_ne!(t1, t2);
        s.release(t1); // a late release of the old trigger does not free the new one
        assert_eq!(s.begin(), None);
        s.release(t2);
        assert!(s.begin().is_some());
    }

    #[test]
    fn the_session_payload_follows_the_monitor() {
        let mut s = SessionState::default();
        let t = s.begin().unwrap();
        let id = s.open(t, active(vec![mon("A", -100, 100), mon("B", 0, 200)]));
        s.remember("B", Rect { x: 5.0, y: 6.0, w: 7.0, h: 8.0 });
        let p = s.session().unwrap();
        assert_eq!((p.id, p.mode, p.monitor.index, p.monitor.id.as_str()), (id, ShotSessionMode::Region, 0, "A"));
        assert_eq!(p.monitor.frame_url, format!("{LIQ_BASE}/shot/1/0.bmp"));
        assert_eq!((p.monitor.x, p.monitor.width, p.monitor.scale), (-100, 100, 1.25));
        assert_eq!(p.last_region, None, "the last region belongs to another monitor");
        assert_eq!(p.windows.len(), 1);
        assert_eq!(p.cursor, Some(ShotPoint { x: 40, y: 10 }), "relative to the monitor's frame");
        assert!(!p.quick && p.magnifier && p.dimensions, "from settings.screenshot");
        s.active.as_mut().unwrap().current = 1;
        let p = s.session().unwrap();
        assert_eq!((p.monitor.index, p.monitor.id.as_str()), (1, "B"));
        assert!(p.windows.is_empty(), "its tree is not read yet");
        assert_eq!(p.cursor, Some(ShotPoint { x: 0, y: 10 }), "clamped into the frame");
        assert_eq!(p.last_region, Some(Rect { x: 5.0, y: 6.0, w: 7.0, h: 8.0 }));
        assert_eq!(p.monitor.frame_url, format!("{LIQ_BASE}/shot/1/1.bmp"));
        // Frames are served only for the open session.
        assert!(s.frame(id, 1).is_some());
        assert!(s.frame(id, 2).is_none() && s.frame(id + 1, 0).is_none());
    }

    /// v1.2: a trigger during a countdown captures now; the counting one ends quietly.
    #[test]
    fn a_trigger_takes_over_a_countdown() {
        let mut s = SessionState::default();
        let delayed = s.begin().unwrap();
        s.start_countdown(delayed);
        let now = s.begin().expect("the countdown gives way");
        assert!(!s.holds(delayed) && s.holds(now));
        assert_eq!(s.begin(), None, "the new one is a real capture");
        assert!(!s.end_countdown(delayed), "the old countdown captures nothing");
        s.release(delayed);
        assert!(s.holds(now), "… and frees nothing");
        s.release(now);
        // Once the countdown is over, it is a capture like any other.
        let t = s.begin().unwrap();
        s.start_countdown(t);
        assert!(s.end_countdown(t));
        assert_eq!(s.begin(), None);
    }

    /// v1.2: the next trigger waits until the taken session is closed on screen; the QAO comes back
    /// only when no other capture has begun.
    #[test]
    fn a_taken_session_is_closing_until_told_otherwise() {
        let mut s = SessionState::default();
        assert!(s.is_idle() && !s.closing);
        let t = s.begin().unwrap();
        assert!(!s.is_idle());
        let id = s.open(t, active(vec![mon("A", 0, 100)]));
        assert!(s.take(id + 1).is_none() && !s.closing, "a stale id closes nothing");
        assert!(s.take(id).is_some() && s.closing);
        assert!(s.is_idle());
        assert!(s.begin().is_some(), "the trigger is not lost: it waits (`wait_closed`)");
        assert!(!s.is_idle(), "a late commit must not bring the QAO back now");
    }

    #[test]
    fn a_dead_monitor_is_left_out_unless_the_cursor_is_on_it() {
        let ms = || vec![mon("A", 0, 100), mon("B", 100, 200), mon("C", 300, 100)];
        let ok = |w: u32| Ok(Frame::new(w, 1000).unwrap());
        let (m, f, at) = usable(ms(), vec![Err("asleep".into()), ok(200), ok(100)], 2).unwrap();
        assert_eq!(m.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["B", "C"]);
        assert_eq!((f.len(), at, f[at].width()), (2, 1, 100), "frames and the current index stay in step");
        assert!(usable(ms(), vec![Err("asleep".into()), ok(200), ok(100)], 0).is_err());
    }

    /// Timing of the freeze on this PC: `cargo test --release freeze_timing -- --ignored --nocapture`.
    /// Pixels stay in memory and are dropped; nothing is shown or written.
    #[cfg(windows)]
    #[test]
    #[ignore = "reads the real screen: run by hand"]
    fn freeze_timing() {
        let ms = grab::monitors();
        let cursor = grab::cursor_pos();
        for _ in 0..5 {
            let t = Instant::now();
            for m in &ms {
                let _ = grab::grab(m);
            }
            let grabs = t.elapsed();
            let t = Instant::now();
            let _ = targets::enumerate(&ms[0], cursor);
            let tree = t.elapsed();
            let t = Instant::now();
            let _ = freeze(&ms, 0, cursor);
            println!("{} monitors: grabs {grabs:?} + tree {tree:?} one by one, {:?} together", ms.len(), t.elapsed());
        }
    }

    #[test]
    fn stages_only_change_the_open_session() {
        let mut s = SessionState::default();
        assert!(!s.set_stage(1, ShotStage::Frame));
        let t = s.begin().unwrap();
        let id = s.open(t, active(vec![mon("A", 0, 100)]));
        assert!(s.set_stage(id, ShotStage::Frame));
        assert!(!s.set_stage(id + 1, ShotStage::Select));
        assert_eq!(s.active.as_ref().unwrap().stage, ShotStage::Frame);
    }

    #[test]
    fn a_window_is_cropped_on_the_monitor_of_its_centre() {
        let ms = vec![mon("L", -1000, 1000), mon("R", 0, 2000)];
        // Mostly on R: centre at x = 150.
        assert_eq!(window_crop(&ms, (-100, 10, 400, 510)), Some((1, (0, 10, 400, 500))));
        // Mostly on L: cut at L's right edge.
        assert_eq!(window_crop(&ms, (-600, 0, 100, 300)), Some((0, (400, 0, 600, 300))));
        // Off every monitor's area (nearest monitor, nothing of the window inside it).
        assert_eq!(window_crop(&ms, (5000, 0, 5100, 100)), None);
    }

    /// W7-R1: `Ctrl + PrtSc` over an open shelf hands the focus back like the overlay does.
    #[test]
    fn a_direct_capture_refocuses_only_after_hiding_the_shelf() {
        assert_eq!(refocus_after_direct(true, Some(42)), Some(42));
        assert_eq!(refocus_after_direct(false, Some(42)), None, "the focus is not touched");
        assert_eq!(refocus_after_direct(true, None), None);
    }

    /// W7-R1: a drag that crosses into another monitor keeps the overlay where it began.
    #[test]
    fn the_overlay_follows_only_while_selecting_with_no_button_held() {
        assert!(may_follow(ShotStage::Select, false));
        assert!(!may_follow(ShotStage::Select, true), "a drag in progress stays on its monitor");
        assert!(!may_follow(ShotStage::Frame, false));
        assert!(!may_follow(ShotStage::Frame, true));
    }

    /// W7-R1: a tray pick leaves our hidden tray window (or a taskbar) in front — not the window
    /// to capture or to give the focus back to; the desktop and visible own windows are real.
    #[test]
    fn a_tray_pick_is_told_from_a_real_foreground() {
        assert!(is_tray_click(true, false, "tray_icon_app"), "the tray menu's hidden owner");
        assert!(is_tray_click(false, true, "Shell_TrayWnd"));
        assert!(is_tray_click(false, true, "Shell_SecondaryTrayWnd"));
        assert!(is_tray_click(false, true, "TopLevelWindowForOverflowXamlIsland"));
        assert!(!is_tray_click(true, true, "Tauri Window"), "our settings / editor window is a real target");
        assert!(!is_tray_click(false, true, "Progman"), "the desktop is a real place");
        assert!(!is_tray_click(false, true, "Notepad"));
        assert!(is_desktop("Progman") && is_desktop("WorkerW") && !is_desktop("Shell_TrayWnd") && !is_desktop("Notepad"));
    }

    #[test]
    fn the_tray_fallback_takes_only_windows_one_works_in() {
        let app = WindowFacts { visible: true, class: "Notepad".into(), ..WindowFacts::default() };
        assert!(is_work_window(&app));
        let not = |f: fn(&mut WindowFacts)| {
            let mut w = app.clone();
            f(&mut w);
            assert!(!is_work_window(&w), "{w:?}");
        };
        not(|w| w.visible = false);
        not(|w| w.minimized = true);
        not(|w| w.cloaked = true);
        not(|w| w.own_process = true);
        not(|w| w.ex_style = EX_TOOLWINDOW);
        not(|w| w.ex_style = EX_NOACTIVATE | 0x8); // a topmost click-through overlay
        not(|w| w.class = "Shell_TrayWnd".into());
        not(|w| w.class = "Progman".into());
        let mut topmost = app.clone();
        topmost.ex_style = 0x8; // WS_EX_TOPMOST alone: still a window one works in
        assert!(is_work_window(&topmost));
    }

    #[test]
    fn capture_arguments() {
        let a = |v: &[&str]| capture_arg(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["liqlip.exe"]), None);
        assert_eq!(a(&["liqlip.exe", "--capture"]), Some(ShotMode::Region));
        assert_eq!(a(&["liqlip.exe", "--capture", "screen"]), Some(ShotMode::Screen));
        assert_eq!(a(&["liqlip.exe", "--capture", "TEXT"]), Some(ShotMode::Text));
        assert_eq!(a(&["liqlip.exe", "--capture=window"]), Some(ShotMode::Window));
        assert_eq!(a(&["liqlip.exe", "--capture", "--minimized"]), Some(ShotMode::Region));
        assert_eq!(a(&["liqlip.exe", "--capture", "video"]), None);
        assert_eq!(a(&["liqlip.exe", "--capture=repeat"]), Some(ShotMode::Repeat));
        assert_eq!(a(&["liqlip.exe", "--capture=record"]), Some(ShotMode::Record));
    }
}
