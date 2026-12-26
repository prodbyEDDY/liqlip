//! The tray menu of Windows (label `tray`, page `src/windows/tray/`): floating pieces next to the
//! icon instead of the system menu. macOS keeps the menu of its menu bar.
//!
//! Built by the first right click, on a worker thread (ARCHITECTURE §18.2), then only shown and
//! hidden. A click places the window and tells the page (`tray:open`); the page draws the state of
//! this moment (`tray_state`) and asks to be shown (`tray_show`), so an old picture never flashes.
//! It closes when it loses the focus, on Esc and on a click beside the pieces.

use crate::model::TrayMenu;
use crate::screenshot::windows::{self as w, Mon, PxRect};
use crate::{capture, dictation, events, logx, paste, settings};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Logical px (`Tray.svelte`): the pieces are 320 wide; the window has room for the longest menu
/// and for the shadows around it.
const SIZE: (f64, f64) = (320.0 + 2.0 * BLEED, 600.0);
const BLEED: f64 = 24.0;
/// Between the pieces and the edges of the work area.
const GAP: f64 = 10.0;

#[derive(Clone, Copy)]
struct Place {
    rect: PxRect,
    /// The menu stands on its bottom edge: the taskbar is below.
    up: bool,
    /// Where the icon is, logical px from the left edge of the window.
    origin_x: f64,
}

/// Set by a right click, taken back when the window hides: a page that answers late stays hidden.
static WANTED: Mutex<Option<Place>> = Mutex::new(None);
static BUILDING: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);

/// `false` — the system menu does the job: not Windows, or the window could not be built.
pub fn available() -> bool {
    cfg!(windows) && !FAILED.load(Ordering::Acquire)
}

/// A right click on the icon (`icon` — its rectangle, physical px). Main thread; never waits.
pub fn open(app: &AppHandle, icon: PxRect) {
    let mons = w::monitors(app);
    let middle = (icon.x + icon.w / 2, icon.y + icon.h / 2);
    let Some(mon) = w::pick_monitor(&mons, None, Some(middle)) else { return };
    *WANTED.lock() = Some(place(mon, middle));
    if app.get_webview_window(events::TRAY).is_some() {
        events::tray_open(app);
        return;
    }
    if BUILDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app2 = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-tray-window".into()).spawn(move || {
        // The page asks for the state and for the window itself once it has loaded.
        if let Err(e) = build(&app2) {
            give_up(&app2, &e);
        }
        BUILDING.store(false, Ordering::Release);
    });
    if let Err(e) = spawned {
        BUILDING.store(false, Ordering::Release);
        give_up(app, &e.to_string());
    }
}

/// From now on the icon has the system menu.
fn give_up(app: &AppHandle, why: &str) {
    logx::warn("tray", &format!("window: {why}"));
    FAILED.store(true, Ordering::Release);
    super::refresh(app);
}

fn build(app: &AppHandle) -> Result<(), String> {
    w::may_build()?;
    let win = WebviewWindowBuilder::new(app, events::TRAY, WebviewUrl::App("tray.html".into()))
        .title("Liqlip Menu")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focusable(true)
        .focused(false)
        .visible(false)
        .inner_size(SIZE.0, SIZE.1)
        .theme(w::native_theme(app))
        .additional_browser_args(w::BROWSER_ARGS)
        .on_navigation(w::navigation_guard(app))
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    let app = app.clone();
    win.on_window_event(move |event| match event {
        // The page takes the keyboard from its own window: only another window closes the menu.
        WindowEvent::Focused(false) => {
            let ours = app.get_webview_window(events::TRAY).as_ref().and_then(w::hwnd);
            if ours != Some(paste::focus::foreground()) {
                hide(&app);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&app);
        }
        _ => {}
    });
    Ok(())
}

/// The page is drawn: show the window and give it the keyboard.
pub fn show(app: &AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    app.run_on_main_thread(move || {
        let Some(at) = *WANTED.lock() else { return };
        let Some(win) = app2.get_webview_window(events::TRAY) else { return };
        let Some(h) = w::hwnd(&win) else { return };
        w::place(&win, at.rect);
        w::apply_toolwindow(h);
        w::show_no_activate(h);
        // A DPI change deferred to the first show of a window moved while hidden: re-assert.
        w::place(&win, at.rect);
        // Allowed: this process has received the last input event, the click on the icon.
        if !w::set_foreground(h) {
            logx::warn("tray", "menu: foreground refused");
        }
    })
    .map_err(|e| format!("failed: {e}"))
}

/// Windows then activates the window the person came from. Never waits.
pub fn hide(app: &AppHandle) {
    WANTED.lock().take();
    let app2 = app.clone();
    let queued = app.run_on_main_thread(move || {
        if let Some(h) = app2.get_webview_window(events::TRAY).as_ref().and_then(w::hwnd) {
            w::hide(h);
        }
    });
    if let Err(e) = queued {
        logx::warn("tray", &format!("hide: {e}"));
    }
}

/// What the menu shows now.
pub fn state(app: &AppHandle) -> TrayMenu {
    let at = *WANTED.lock();
    TrayMenu {
        up: at.is_none_or(|p| p.up),
        origin_x: at.map_or(SIZE.0 / 2.0, |p| p.origin_x),
        status: capture::status(app),
        stack: paste::stack::len(app) as i64,
        dictation: settings::get(app).dictation.enabled.then(dictation::session::is_recording),
    }
}

/// Over the icon when the taskbar is at the bottom, under it when it is at the top; beside a
/// vertical taskbar the work area does it. The shadow margin may leave the work area, the pieces
/// may not.
fn place(mon: &Mon, icon: (i32, i32)) -> Place {
    let (s, wa) = (mon.scale, mon.work);
    let (width, height) = (w::px(SIZE.0, s), w::px(SIZE.1, s));
    let over = w::px(BLEED - GAP, s);
    let up = icon.1 >= mon.rect.y + mon.rect.h / 2;
    let left = wa.x - over;
    let right = (wa.x + wa.w + over - width).max(left);
    let x = (icon.0 - width / 2).clamp(left, right);
    let height = height.min(wa.h + 2 * over).max(1);
    let y = if up { wa.y + wa.h + over - height } else { wa.y - over };
    Place { rect: PxRect { x, y, w: width, h: height }, up, origin_x: f64::from(icon.0 - x) / s }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(rect: PxRect, work: PxRect, scale: f64) -> Mon {
        Mon { name: None, rect, work, scale }
    }
    fn r(x: i32, y: i32, w: i32, h: i32) -> PxRect {
        PxRect { x, y, w, h }
    }

    #[test]
    fn stands_by_the_icon_inside_the_work_area() {
        // Taskbar at the bottom, the icon near the right corner: the pieces keep 10 px from the edges.
        let p = place(&mon(r(0, 0, 1920, 1080), r(0, 0, 1920, 1032), 1.0), (1800, 1056));
        assert_eq!(p.rect, r(1920 + 14 - 368, 1032 + 14 - 600, 368, 600));
        assert!(p.up);
        assert_eq!(p.origin_x, 1800.0 - 1566.0);
        // At the top.
        let p = place(&mon(r(0, 0, 1920, 1080), r(0, 48, 1920, 1032), 1.0), (900, 24));
        assert_eq!((p.rect, p.up), (r(900 - 184, 48 - 14, 368, 600), false));
        // On the left, on a second monitor at 150 %.
        let p = place(&mon(r(-2880, 0, 2880, 1800), r(-2808, 0, 2808, 1800), 1.5), (-2844, 1700));
        assert_eq!(p.rect, r(-2808 - 21, 1800 + 21 - 900, 552, 900));
        assert!(p.up);
        // A screen lower than the menu.
        let p = place(&mon(r(0, 0, 800, 480), r(0, 0, 800, 440), 1.0), (700, 460));
        assert_eq!((p.rect.y, p.rect.h), (-14, 468));
    }
}
