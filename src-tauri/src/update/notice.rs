//! The window that says a newer version is out (label `update`, page `src/windows/update/`): a card
//! in the bottom corner of the cursor's monitor. It is never activated, so whoever types or dictates
//! keeps the focus and the caret; a click on its buttons works all the same (as in the QAO, §18.8).
//!
//! Built when there is something to say and destroyed when the page is done ([`close`]). The page
//! asks to be shown once its text is there ([`ready`]).

use crate::model::ShotCorner;
use crate::screenshot::qao::clickthrough::{self, Hit};
use crate::screenshot::windows::{self as w, Mon, PxRect};
use crate::{events, logx, settings};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Logical px: the card and its shadow margin (`Update.svelte`: `--w`, `--h`, `--bleed`).
const CARD: (f64, f64) = (360.0, 144.0);
const BLEED: f64 = 24.0;

/// From the start of the build until the window is destroyed.
static OPEN: AtomicBool = AtomicBool::new(false);

/// `false` — it is open already or could not be built. Not on the main thread
/// (`screenshot/windows.rs`: a build there hangs the app).
pub fn open(app: &AppHandle) -> bool {
    if OPEN.swap(true, Ordering::AcqRel) {
        return false;
    }
    if let Err(e) = build(app) {
        OPEN.store(false, Ordering::Release);
        logx::warn("update", &format!("window: {e}"));
        return false;
    }
    true
}

fn build(app: &AppHandle) -> Result<(), String> {
    w::may_build()?;
    let win = WebviewWindowBuilder::new(app, events::UPDATE, WebviewUrl::App("update.html".into()))
        .title("Liqlip Update")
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
        .inner_size(CARD.0 + 2.0 * BLEED, CARD.1 + 2.0 * BLEED)
        .theme(w::native_theme(app))
        .additional_browser_args(w::BROWSER_ARGS)
        .on_navigation(w::navigation_guard(app))
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    win.on_window_event(|event| {
        if let WindowEvent::Destroyed = event {
            OPEN.store(false, Ordering::Release);
        }
    });
    Ok(())
}

/// Show the window without activation.
pub fn ready(app: &AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    app.run_on_main_thread(move || {
        let Some(win) = app2.get_webview_window(events::UPDATE) else { return };
        let Some(h) = w::hwnd(&win) else { return };
        let mons = w::monitors(&app2);
        let Some(mon) = w::pick_monitor(&mons, None, w::cursor_pos()) else { return };
        let r = place(mon, settings::get(&app2).screenshot.corner);
        w::place(&win, r);
        w::apply_toolwindow(h);
        w::show_no_activate(h);
        // A DPI change deferred to the first show of a window moved while hidden: re-assert.
        w::place(&win, r);
        // The margin around the card belongs to the app below.
        clickthrough::watch(&app2, h, |rect, cursor| {
            if !OPEN.load(Ordering::Acquire) {
                return Hit::Gone;
            }
            let margin = w::px(BLEED, f64::from(rect.w) / (CARD.0 + 2.0 * BLEED));
            match cursor {
                Some(c) if clickthrough::inset(rect, margin).contains(c) => Hit::Take,
                _ => Hit::Pass,
            }
        });
    })
    .map_err(|e| format!("failed: {e}"))
}

pub fn close(app: &AppHandle) -> Result<(), String> {
    match app.get_webview_window(events::UPDATE) {
        Some(win) => win.destroy().map_err(|e| format!("failed: {e}")),
        None => Ok(()),
    }
}

/// The bottom corner the screenshot thumbnails do not use.
fn place(mon: &Mon, shots: ShotCorner) -> PxRect {
    let (s, wa) = (mon.scale, mon.work);
    let width = w::px(CARD.0 + 2.0 * BLEED, s).clamp(1, wa.w.max(1));
    let height = w::px(CARD.1 + 2.0 * BLEED, s).clamp(1, wa.h.max(1));
    let x = match shots {
        ShotCorner::Left => wa.x + wa.w - width,
        ShotCorner::Right => wa.x,
    };
    PxRect { x, y: wa.y + wa.h - height, w: width, h: height }
}

/// A full-screen app, a game or a presentation is in front, or nobody is at the screen
/// (https://learn.microsoft.com/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state).
pub fn quiet() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        // SAFETY: a query without arguments.
        let state = unsafe { SHQueryUserNotificationState() };
        state.is_ok_and(|s| [QUNS_NOT_PRESENT, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s))
    }
    #[cfg(not(windows))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_in_the_corner_the_thumbnails_leave_free() {
        let r = |x, y, w, h| PxRect { x, y, w, h };
        let mon = Mon { name: None, rect: r(0, 0, 1920, 1080), work: r(0, 0, 1920, 1032), scale: 1.0 };
        assert_eq!(place(&mon, ShotCorner::Left), r(1512, 840, 408, 192));
        assert_eq!(place(&mon, ShotCorner::Right), r(0, 840, 408, 192));
        let left = Mon { name: None, rect: r(-2560, 0, 2560, 1440), work: r(-2560, 0, 2560, 1368), scale: 1.5 };
        assert_eq!(place(&left, ShotCorner::Left), r(-612, 1080, 612, 288));
    }
}
