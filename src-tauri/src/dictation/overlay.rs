//! The dictation overlay window (label `dictation`): the capsule with the liquid and the live text
//! (docs/dictation.md §6). Pre-created hidden, never activated, never takes a click, physically
//! hidden (SW_HIDE) whenever no dictation runs.
//!
//! [`Life`] is the only truth about "should it be on screen": `show` / `hide` change it, and every
//! native change goes through [`reconcile`] on the main thread, which applies the CURRENT wish —
//! a late hide can never win over a newer show. While the window is up one supervisor thread
//! guards it: the deferred hide, a session that ended without `hide`, lost styles, a changed
//! display. It ends with the window, so nothing runs between dictations.


use crate::model::{DictationOverlayPosition, DictationPhase, DictationState};
use crate::screenshot::windows as w;
use crate::{events, logx, settings};
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use w::PxRect;

/// Logical size: the 400 × 44 px capsule 24 px from the edge; the rest is room for its shadow, the
/// light that runs around it and the overshoot of its springs.
const SIZE: (f64, f64) = (480.0, 96.0);
/// The check mark and its exit (`DONE_MS` in src/lib/overlay/view.ts) and a little more.
const EXIT_DONE: Duration = Duration::from_millis(1600);
/// The page's exit animation (`EXIT_MS` in src/lib/overlay/view.ts) and a little more.
const EXIT: Duration = Duration::from_millis(360);
/// An error or a notice stays this long to be read (`READ_MS` there).
const READ: Duration = Duration::from_millis(2600);
/// How long the window may outlive its session when nobody calls `hide`.
const GRACE: Duration = Duration::from_millis(3000);
const TICK: Duration = Duration::from_millis(500);

struct Life {
    shown: bool,
    shown_at: Instant,
    hide_asked: Option<Instant>,
    phase: DictationPhase,
    phase_at: Instant,
    notice: bool,
    /// The text was inserted: the page plays the check mark.
    done: bool,
    supervised: bool,
    /// The monitor picked at `show`; followed until the end of the dictation.
    monitor: isize,
}

impl Life {
    fn new(now: Instant) -> Life {
        Life {
            shown: false,
            shown_at: now,
            hide_asked: None,
            phase: DictationPhase::Idle,
            phase_at: now,
            notice: false,
            done: false,
            supervised: false,
            monitor: 0,
        }
    }

    /// When the window has to be gone; `None` = a dictation is running.
    fn deadline(&self) -> Option<Instant> {
        let reads = self.phase == DictationPhase::Error || (self.phase == DictationPhase::Idle && self.notice);
        let text_end = self.phase_at + if reads { READ } else { Duration::ZERO };
        let exit = if self.phase == DictationPhase::Idle && self.done { EXIT_DONE } else { EXIT };
        if let Some(asked) = self.hide_asked {
            return Some(asked.max(if reads { text_end } else { asked }) + exit);
        }
        matches!(self.phase, DictationPhase::Idle | DictationPhase::Error)
            .then(|| text_end.max(self.shown_at) + exit + GRACE)
    }
}

static LIFE: Mutex<Option<Life>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();
static LISTENING: AtomicBool = AtomicBool::new(false);
static BUILDING: AtomicBool = AtomicBool::new(false);

fn with_life<R>(f: impl FnOnce(&mut Life, Instant) -> R) -> R {
    let now = Instant::now();
    f(LIFE.lock().get_or_insert_with(|| Life::new(now)), now)
}

/// `dictation::init`: subscribe to session state and lazily build the overlay window once
/// dictation + overlay are enabled (when disabled at startup, no WebView2 renderer is created).
pub fn init(app: &AppHandle) {
    if !LISTENING.swap(true, Ordering::SeqCst) {
        // The session's own events tell whether a dictation is running (and whether there is
        // something left to read) — the guard does not depend on `hide` being called.
        app.listen_any(events::DICTATION_STATE, |e| {
            if let Ok(s) = serde_json::from_str::<DictationState>(e.payload()) {
                with_life(|l, now| {
                    (l.phase, l.phase_at, l.notice, l.done) = (s.phase, now, s.notice.is_some(), s.done);
                });
                CHANGED.notify_all();
            }
        });
    }
    settings::subscribe(app, {
        let app = app.clone();
        move |old, new| {
            let want = new.dictation.enabled && new.dictation.overlay != DictationOverlayPosition::Hidden;
            let was = old.dictation.enabled && old.dictation.overlay != DictationOverlayPosition::Hidden;
            if want && !was {
                ensure_built(&app);
            }
        }
    });
}

/// Build the overlay window on a worker thread if it does not exist yet (safe after `setup()`).
fn ensure_built(app: &AppHandle) {
    if app.get_webview_window(events::DICTATION).is_some() {
        return;
    }
    if BUILDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app2 = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-dictation-window".into()).spawn(move || {
        let res = build(&app2);
        BUILDING.store(false, Ordering::SeqCst);
        match res {
            Ok(()) => {
                // If `show()` was called while building, reveal and start the supervisor now.
                let (shown, need_supervise) = with_life(|l, _| {
                    if !l.shown {
                        return (false, false);
                    }
                    (true, !std::mem::replace(&mut l.supervised, true))
                });
                if shown {
                    reconcile(&app2);
                    if need_supervise {
                        start_supervisor(&app2);
                    }
                }
            }
            Err(e) => logx::warn("dictation", &format!("overlay window: {e}")),
        }
    });
    if let Err(e) = spawned {
        BUILDING.store(false, Ordering::SeqCst);
        logx::warn("dictation", &format!("overlay window thread: {e}"));
    }
}

/// Build the `dictation` overlay window (called from `lib.rs::build_windows` when dictation
/// is enabled at startup, or from a worker thread in [`ensure_built`] once enabled).
pub fn build(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(events::DICTATION).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(app, events::DICTATION, WebviewUrl::App("dictation.html".into()))
        .title("Liqlip Dictation")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focusable(false)
        // Built while the user is in another window: WebView2 must not take the focus on creation.
        .focused(false)
        .visible(false)
        .inner_size(SIZE.0, SIZE.1)
        .theme(w::native_theme(app))
        // WebKit suspends a hidden page (as the shelf, lib.rs).
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .additional_browser_args(w::BROWSER_ARGS)
        .on_navigation(w::navigation_guard(app))
        .disable_drag_drop_handler()
        .build()?;
    // tao keeps these two styles in its own flags, so whatever it rewrites later has them.
    win.set_ignore_cursor_events(true)?;
    if let Some(h) = w::hwnd(&win) {
        native::enforce_styles(h);
    }
    if let Err(e) = w::exclude_from_capture(&win) {
        logx::warn("dictation", &format!("overlay capture affinity: {e}"));
    }
    let closing = win.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Some(h) = w::hwnd(&closing) {
                w::hide(h);
            }
        }
    });
    Ok(())
}

/// Dock on the monitor of the active window and show without activation.
pub fn show(app: &AppHandle) {
    if settings::get(app).dictation.overlay == DictationOverlayPosition::Hidden {
        return;
    }
    let monitor = native::active_monitor();
    let ready = app.get_webview_window(events::DICTATION).is_some();
    let supervise = with_life(|l, now| {
        // A new dictation, even while the last one is still leaving.
        if !l.shown || l.hide_asked.is_some() {
            (l.shown_at, l.monitor) = (now, monitor);
        }
        (l.shown, l.hide_asked) = (true, None);
        if ready {
            !std::mem::replace(&mut l.supervised, true)
        } else {
            false
        }
    });
    CHANGED.notify_all();
    if !ready {
        ensure_built(app);
        return;
    }
    reconcile(app);
    if supervise {
        start_supervisor(app);
    }
}

fn start_supervisor(app: &AppHandle) {
    let app2 = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-dictation-overlay".into()).spawn(move || supervisor(&app2));
    if let Err(e) = spawned {
        // Without its guard the window must not be on screen.
        logx::warn("dictation", &format!("overlay guard: {e}"));
        with_life(|l, _| (l.shown, l.supervised) = (false, false));
        reconcile(app);
    }
}

/// Hide after the exit animation; a `show` in the meantime wins.
pub fn hide(app: &AppHandle) {
    let _ = app;
    with_life(|l, now| l.hide_asked = l.shown.then_some(now));
    CHANGED.notify_all();
}

fn supervisor(app: &AppHandle) {
    let mut warned = false;
    loop {
        let shown = {
            let mut guard = LIFE.lock();
            let Some(l) = guard.as_mut() else { return };
            let now = Instant::now();
            if l.shown && l.deadline().is_some_and(|d| d <= now) {
                (l.shown, l.hide_asked) = (false, None);
            }
            if l.shown {
                let wait = l.deadline().map_or(TICK, |d| d.saturating_duration_since(now).min(TICK));
                CHANGED.wait_for(&mut guard, wait);
            }
            guard.as_ref().is_some_and(|l| l.shown)
        };
        if shown && settings::get(app).dictation.overlay == DictationOverlayPosition::Hidden {
            with_life(|l, _| l.shown = false);
        }
        reconcile(app);
        let Some(h) = overlay_hwnd(app) else {
            with_life(|l, _| (l.shown, l.supervised) = (false, false));
            return;
        };
        if shown {
            // The point under the cap must belong to whatever is below the window.
            if native::takes_clicks(h) && !std::mem::replace(&mut warned, true) {
                logx::warn("dictation", "overlay is hit by the mouse; styles re-applied");
            }
            continue;
        }
        // Gone for the system too? Only then may the guard leave.
        std::thread::sleep(Duration::from_millis(60));
        let mut guard = LIFE.lock();
        if let Some(l) = guard.as_mut() {
            if !l.shown && !native::is_visible(h) {
                l.supervised = false;
                return;
            }
        }
    }
}

fn overlay_hwnd(app: &AppHandle) -> Option<isize> {
    app.get_webview_window(events::DICTATION).and_then(|win| w::hwnd(&win))
}

/// Make the window what [`Life`] says, on the main thread.
fn reconcile(app: &AppHandle) {
    let app2 = app.clone();
    let posted = app.run_on_main_thread(move || {
        let Some(win) = app2.get_webview_window(events::DICTATION) else { return };
        let Some(h) = w::hwnd(&win) else { return };
        let (shown, monitor) = with_life(|l, _| (l.shown, l.monitor));
        if !shown {
            if native::is_visible(h) {
                w::hide(h);
            }
            return;
        }
        let was_visible = native::is_visible(h);
        let top = settings::get(&app2).dictation.overlay == DictationOverlayPosition::Top;
        dock(&win, h, monitor, top);
        native::enforce_styles(h);
        // Also puts it back above a window that became topmost after it.
        w::show_no_activate(h);
        // A DPI change of a hidden window is delivered when it is shown and may resize it;
        // once already visible, a second dock + child enumeration every 500 ms is redundant.
        if !was_visible {
            dock(&win, h, monitor, top);
            native::enforce_styles(h);
        }
    });
    if let Err(e) = posted {
        logx::warn("dictation", &format!("overlay: {e}"));
    }
}

fn dock(win: &WebviewWindow, h: isize, monitor: isize, top: bool) {
    let Some(screen) = native::screen(monitor).or_else(|| native::screen(native::active_monitor())) else { return };
    let want = place(&screen, top);
    if native::rect(h) != Some(want) {
        w::place(win, want);
    }
}

// ── Geometry ────────────────────────────────────────────────────────────────

/// A monitor, physical px. `bars` = thickness of an auto-hidden taskbar at the top / bottom edge
/// (the work area does not exclude those).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Screen {
    work: PxRect,
    full: PxRect,
    bars: (i32, i32),
    dpi: u32,
}

/// Centred on the work area, flush with its bottom (top) edge: the page keeps the 24 px gap.
fn place(s: &Screen, top: bool) -> PxRect {
    let scale = f64::from(s.dpi.max(96)) / 96.0;
    let (width, height) = (w::px(SIZE.0, scale).min(s.work.w), w::px(SIZE.1, scale).min(s.work.h));
    let y = if top {
        s.work.y.max(s.full.y + s.bars.0)
    } else {
        (s.work.y + s.work.h).min(s.full.y + s.full.h - s.bars.1) - height
    };
    PxRect { x: s.work.x + (s.work.w - width) / 2, y, w: width, h: height }
}

#[cfg(windows)]
mod native {
    use super::{PxRect, Screen};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_BOTTOM, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
        SetWindowLongPtrW, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    };

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut core::ffi::c_void)
    }

    fn to_px(r: RECT) -> PxRect {
        PxRect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }

    pub fn is_visible(h: isize) -> bool {
        // SAFETY: any handle value is accepted.
        unsafe { IsWindowVisible(hwnd(h)).as_bool() }
    }

    pub fn rect(h: isize) -> Option<PxRect> {
        let mut r = RECT::default();
        // SAFETY: `r` outlives the call.
        unsafe { GetWindowRect(hwnd(h), &mut r) }.ok()?;
        Some(to_px(r))
    }

    /// Add extended styles that are missing.
    fn add_style(h: HWND, want: u32) {
        // SAFETY: style read-modify-write; written only when something is missing.
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if ex & want as isize != want as isize {
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex | want as isize);
            }
        }
    }

    /// The window is transparent for the mouse as a whole: "if the layered window has the
    /// WS_EX_TRANSPARENT extended window style, the shape of the layered window will be ignored and
    /// the mouse events will be passed to other windows underneath the layered window"
    /// (learn.microsoft.com/windows/win32/winmsg/window-features). The WebView2 children (two of
    /// them belong to its own processes) get the same styles except WS_EX_LAYERED: a layered
    /// window "will not become visible until SetLayeredWindowAttributes or UpdateLayeredWindow",
    /// and that would blank the page.
    pub fn enforce_styles(h: isize) {
        crate::screenshot::windows::apply_toolwindow(h);
        add_style(hwnd(h), WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0);
        let mut children: Vec<isize> = Vec::new();
        // SAFETY: the callback only pushes into `children`, which outlives the enumeration.
        unsafe {
            let _ = EnumChildWindows(Some(hwnd(h)), Some(collect), LPARAM(&mut children as *mut _ as isize));
        }
        children.retain(|&c| missing_child_style(c));
        if !children.is_empty() {
            // Writing a style of another process's window waits for that process: never on the
            // main thread. It happens once, when WebView2 creates its windows.
            std::thread::spawn(move || children.into_iter().for_each(|c| add_style(hwnd(c), CHILD_STYLE)));
        }
    }

    const CHILD_STYLE: u32 = WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;

    fn missing_child_style(h: isize) -> bool {
        // SAFETY: a plain query.
        unsafe { GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) & CHILD_STYLE as isize != CHILD_STYLE as isize }
    }

    unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> windows::core::BOOL {
        // SAFETY: `out` is the Vec passed by `enforce_styles`.
        unsafe { (*(out.0 as *mut Vec<isize>)).push(h.0 as isize) };
        true.into()
    }

    /// Would a click in the middle of the window land in it?
    pub fn takes_clicks(h: isize) -> bool {
        let Some(r) = rect(h).filter(|_| is_visible(h)) else { return false };
        // SAFETY: plain queries.
        unsafe {
            let under = WindowFromPoint(POINT { x: r.x + r.w / 2, y: r.y + r.h / 2 });
            !under.is_invalid() && GetAncestor(under, GA_ROOT) == hwnd(h)
        }
    }

    /// The monitor of the active window; without one (desktop, taskbar) — the cursor's.
    pub fn active_monitor() -> isize {
        // SAFETY: plain queries.
        unsafe {
            let fg = GetForegroundWindow();
            let mut buf = [0u16; 32];
            let n = if fg.is_invalid() { 0 } else { GetClassNameW(fg, &mut buf) };
            let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            if n > 0 && !crate::paste::focus::is_shell_class(&class) {
                return MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST).0 as isize;
            }
            let (x, y) = crate::screenshot::windows::cursor_pos().unwrap_or_default();
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST).0 as isize
        }
    }

    /// `None` when the monitor is gone.
    pub fn screen(monitor: isize) -> Option<Screen> {
        let m = HMONITOR(monitor as *mut core::ffi::c_void);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi, mut dpi_y) = (96, 96);
        // SAFETY: out-params outlive the calls.
        unsafe {
            if monitor == 0 || !GetMonitorInfoW(m, &mut info).as_bool() {
                return None;
            }
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        }
        let work = to_px(info.rcWork);
        let full = to_px(info.rcMonitor);
        let bars = cached_auto_hide_bars(monitor, full, work, info.rcMonitor);
        Some(Screen { work, full, bars, dpi })
    }

    /// Cache `SHAppBarMessage(ABM_GETAUTOHIDEBAREX)` results per `(monitor, full, work)` for 5 s:
    /// `SHAppBarMessage` is a synchronous cross-process RPC to Explorer and `reconcile` runs on
    /// the main UI thread every 500 ms while the dictation overlay is visible.
    fn cached_auto_hide_bars(monitor: isize, full: PxRect, work: PxRect, rc_monitor: RECT) -> (i32, i32) {
        use std::sync::Mutex;
        use std::time::{Duration, Instant};
        type Entry = (isize, PxRect, PxRect, (i32, i32), Instant);
        static CACHE: Mutex<Option<Entry>> = Mutex::new(None);
        const TTL: Duration = Duration::from_secs(5);
        if let Ok(guard) = CACHE.lock() {
            if let Some((m, f, w, bars, at)) = *guard {
                if m == monitor && f == full && w == work && at.elapsed() < TTL {
                    return bars;
                }
            }
        }
        let bars = (auto_hide_bar(rc_monitor, ABE_TOP), auto_hide_bar(rc_monitor, ABE_BOTTOM));
        if let Ok(mut guard) = CACHE.lock() {
            *guard = Some((monitor, full, work, bars, Instant::now()));
        }
        bars
    }

    /// Thickness of the auto-hidden bar at an edge of a monitor, 0 without one ("You must specify
    /// the cbSize, uEdge, and rc members", ABM_GETAUTOHIDEBAREX docs).
    fn auto_hide_bar(monitor: RECT, edge: u32) -> i32 {
        let mut data =
            APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, uEdge: edge, rc: monitor, ..Default::default() };
        // SAFETY: a query; `data` outlives it.
        let bar = unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) };
        if bar == 0 { 0 } else { rect(bar as isize).map_or(0, |r| r.h) }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::Screen;
    use crate::mac::shell;
    pub use crate::mac::shell::{active_monitor, is_visible, window_rect as rect};
    pub use crate::mac::window::takes_clicks;

    /// Never in the way of the mouse, on top of everything.
    pub fn enforce_styles(h: isize) {
        shell::apply_toolwindow(h);
        shell::set_click_through(h, true);
    }

    pub fn screen(monitor: isize) -> Option<Screen> {
        shell::screen(monitor).map(|(work, full, scale)| Screen { work, full, bars: (0, 0), dpi: (scale * 96.0).round() as u32 })
    }
}

#[cfg(not(native))]
mod native {
    use super::{PxRect, Screen};
    pub fn is_visible(_: isize) -> bool {
        false
    }
    pub fn rect(_: isize) -> Option<PxRect> {
        None
    }
    pub fn enforce_styles(_: isize) {}
    pub fn takes_clicks(_: isize) -> bool {
        false
    }
    pub fn active_monitor() -> isize {
        0
    }
    pub fn screen(_: isize) -> Option<Screen> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_millis;

    fn life(phase: DictationPhase, notice: bool) -> (Life, Instant) {
        let t = Instant::now();
        (Life { shown: true, phase, notice, ..Life::new(t) }, t)
    }

    #[test]
    fn a_running_dictation_has_no_deadline() {
        use DictationPhase::*;
        for phase in [Starting, Listening, Transcribing, Polishing, Inserting] {
            assert_eq!(life(phase, false).0.deadline(), None);
        }
    }

    #[test]
    fn hide_waits_for_the_animation_and_for_the_text() {
        let (mut l, t) = life(DictationPhase::Idle, false);
        l.hide_asked = Some(t + S(100));
        assert_eq!(l.deadline(), Some(t + S(100) + EXIT));
        // An error or a notice gets its reading time, counted from when it appeared.
        for (phase, notice) in [(DictationPhase::Error, false), (DictationPhase::Idle, true)] {
            let (mut l, t) = life(phase, notice);
            l.hide_asked = Some(t);
            assert_eq!(l.deadline(), Some(t + READ + EXIT));
            l.hide_asked = Some(t + S(5000));
            assert_eq!(l.deadline(), Some(t + S(5000) + EXIT));
        }
        // The check mark plays to its end, but only after an insertion.
        let (mut l, t) = life(DictationPhase::Idle, false);
        (l.hide_asked, l.done) = (Some(t), true);
        assert_eq!(l.deadline(), Some(t + EXIT_DONE));
        l.phase = DictationPhase::Listening;
        assert_eq!(l.deadline(), Some(t + EXIT));
        // `hide` in the middle of a phase (cancel): just the animation.
        let (mut l, t) = life(DictationPhase::Listening, false);
        l.hide_asked = Some(t);
        assert_eq!(l.deadline(), Some(t + EXIT));
    }

    #[test]
    fn a_forgotten_window_goes_by_itself() {
        let (l, t) = life(DictationPhase::Idle, false);
        assert_eq!(l.deadline(), Some(t + EXIT + GRACE));
        let (l, t) = life(DictationPhase::Error, false);
        assert_eq!(l.deadline(), Some(t + READ + EXIT + GRACE));
    }

    fn screen(work: (i32, i32, i32, i32), full: (i32, i32, i32, i32), dpi: u32) -> Screen {
        let r = |(x, y, w, h)| PxRect { x, y, w, h };
        Screen { work: r(work), full: r(full), bars: (0, 0), dpi }
    }

    #[test]
    fn docks_to_the_work_area_of_any_monitor() {
        let full = (0, 0, 1920, 1080);
        assert_eq!(place(&screen((0, 0, 1920, 1032), full, 96), false), PxRect { x: 720, y: 936, w: 480, h: 96 });
        assert_eq!(place(&screen((0, 0, 1920, 1032), full, 96), true), PxRect { x: 720, y: 0, w: 480, h: 96 });
        // Taskbar on the left: centred in what is left of the screen.
        assert_eq!(place(&screen((80, 0, 1840, 1080), full, 96), false), PxRect { x: 760, y: 984, w: 480, h: 96 });
        // A monitor to the left at 150 %.
        let left = screen((-2560, 200, 2560, 1368), (-2560, 200, 2560, 1440), 144);
        assert_eq!(place(&left, false), PxRect { x: -1640, y: 1424, w: 720, h: 144 });
        // Auto-hidden bars are kept clear.
        let auto = Screen { bars: (40, 48), ..screen(full, full, 96) };
        assert_eq!((place(&auto, false).y, place(&auto, true).y), (1080 - 48 - 96, 40));
        // A tiny (remote) screen.
        let tiny = place(&screen((0, 0, 400, 80), (0, 0, 400, 80), 96), false);
        assert_eq!(tiny, PxRect { x: 0, y: 0, w: 400, h: 80 });
    }
}
