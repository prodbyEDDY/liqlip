//! No invisible zones that eat clicks (v1.2; ARCHITECTURE §18.8): the QAO and the pins are
//! transparent windows larger than what is drawn in them — a 24 px margin holds the shadow, the
//! QAO also has gaps between its cards. Windows hands every click inside a window's rectangle to
//! that window, drawn or not, so the margin used to swallow clicks meant for the app below.
//!
//! While such a window is on screen, a small thread compares the cursor with the drawn parts and
//! makes the window click-through whenever the cursor is not over one: `WS_EX_TRANSPARENT |
//! WS_EX_LAYERED`, the same pair tao sets for `set_ignore_cursor_events` ("If the layered window
//! has the WS_EX_TRANSPARENT extended window style, … the mouse events will be passed to other
//! windows underneath the layered window" —
//! https://learn.microsoft.com/windows/win32/winmsg/window-features#layered-windows). tao's own
//! call is not used: it rewrites the whole `GWL_EXSTYLE` / visibility from its flags, and these
//! windows are shown and made tool windows through Win32 (`windows.rs`).
//! (`WM_NCHITTEST` → `HTTRANSPARENT` would not do: it only reaches windows of the same thread.)
//!
//! The thread sleeps [`FAR`] while the cursor is away from the window and [`NEAR`] close to it;
//! nothing changes while a mouse button is held (a drag of a card or of a pin is never cut).

use crate::logx;
use crate::screenshot::windows::{self as w, PxRect};
use std::time::Duration;
use tauri::AppHandle;

const NEAR: Duration = Duration::from_millis(10);
const FAR: Duration = Duration::from_millis(40);
/// "Close to the window", physical px: further than a hand moves the cursor in [`FAR`].
const NEAR_PX: i32 = 400;

/// Outcome of a single hit test for a click-through watcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hit {
    /// The window is hidden or closed: stop watching.
    Gone,
    /// Cursor is over a transparent margin / gap (or outside the window): click-through ON.
    Pass,
    /// Cursor is over a drawn part of the window: click-through OFF.
    Take,
}

/// Watch window `h` until `hit` answers [`Hit::Gone`] (hidden or closed). `hit` receives the
/// window's physical rectangle and the current cursor position (if inside `rect`: callers can
/// short-circuit outside `rect` without allocating or querying DPI). Never blocks.
pub(crate) fn watch(app: &AppHandle, h: isize, mut hit: impl FnMut(PxRect, Option<(i32, i32)>) -> Hit + Send + 'static) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-clickthrough".into()).spawn(move || {
        let mut through: Option<bool> = None;
        while let Some(rect) = imp::window_rect(h) {
            let cursor = w::cursor_pos();
            let want = match hit(rect, cursor) {
                Hit::Gone => break,
                Hit::Pass => true,
                Hit::Take => false,
            };
            if through != Some(want) && !imp::button_down() {
                through = Some(want);
                // On the main thread: in order with the other style writes (`apply_toolwindow`).
                let _ = app.run_on_main_thread(move || imp::set_click_through(h, want));
            }
            std::thread::sleep(nap(cursor, rect));
        }
    });
    if let Err(e) = spawned {
        logx::warn("screenshot", &format!("clickthrough thread: {e}"));
    }
}

#[cfg(test)]
fn takes_mouse(cursor: (i32, i32), parts: &[PxRect]) -> bool {
    parts.iter().any(|r| r.contains(cursor))
}

fn nap(cursor: Option<(i32, i32)>, r: PxRect) -> Duration {
    let near = PxRect { x: r.x - NEAR_PX, y: r.y - NEAR_PX, w: r.w + 2 * NEAR_PX, h: r.h + 2 * NEAR_PX };
    if cursor.is_some_and(|c| near.contains(c)) {
        NEAR
    } else {
        FAR
    }
}

/// `r` without a margin of `by` px on every side.
pub(crate) fn inset(r: PxRect, by: i32) -> PxRect {
    PxRect { x: r.x + by, y: r.y + by, w: (r.w - 2 * by).max(0), h: (r.h - 2 * by).max(0) }
}

/// One switch without a watcher. Main thread.
pub(crate) fn set(h: isize, on: bool) {
    imp::set_click_through(h, on);
}

/// Is `h` the foreground window?
pub(crate) fn is_foreground(h: isize) -> bool {
    imp::is_foreground(h)
}

#[cfg(windows)]
mod imp {
    use super::PxRect;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut core::ffi::c_void)
    }

    /// `None` — the window is gone.
    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getwindowrect
    pub fn window_rect(h: isize) -> Option<PxRect> {
        let mut r = RECT::default();
        // SAFETY: `r` outlives the call; a stale handle is an error return.
        unsafe { GetWindowRect(hwnd(h), &mut r) }.ok()?;
        Some(PxRect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
    }

    /// "If the most significant bit is set, the key is down" (physical buttons).
    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getasynckeystate
    pub fn button_down() -> bool {
        // SAFETY: no pointers.
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0)
    }

    pub fn is_foreground(h: isize) -> bool {
        // SAFETY: no pointers.
        unsafe { GetForegroundWindow() == hwnd(h) }
    }

    /// Main thread. "Certain window data is cached, so changes … will not take effect until you
    /// call the SetWindowPos function" (SetWindowLongPtrW, Remarks).
    /// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwindowlongptrw
    pub fn set_click_through(h: isize, on: bool) {
        let bits = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
        // SAFETY: own window (a destroyed one fails without effect); style read-modify-write.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            let want = if on { ex | bits } else { ex & !bits };
            if ex == 0 || want == ex {
                return;
            }
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, want);
            let _ = SetWindowPos(
                hwnd(h),
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

#[cfg(target_os = "macos")]
use crate::mac::shell as imp;

#[cfg(not(native))]
mod imp {
    use super::PxRect;
    pub fn window_rect(_h: isize) -> Option<PxRect> {
        None
    }
    pub fn button_down() -> bool {
        false
    }
    pub fn is_foreground(_h: isize) -> bool {
        false
    }
    pub fn set_click_through(_h: isize, _on: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_drawn_parts_take_the_mouse() {
        let win = PxRect { x: 100, y: 200, w: 304, h: 216 };
        let card = [inset(win, 24)];
        assert!(takes_mouse((124, 224), &card), "the card's corner");
        assert!(!takes_mouse((123, 300), &card), "the shadow margin belongs to the app below");
        assert!(!takes_mouse((380, 300), &card));
        assert!(!takes_mouse((200, 300), &[]), "nothing drawn — nothing taken");
        assert_eq!(inset(PxRect { x: 0, y: 0, w: 30, h: 30 }, 24).w, 0, "a window smaller than its margins");
    }

    #[test]
    fn the_watch_is_quick_near_the_window_and_lazy_far_away() {
        let win = PxRect { x: 0, y: 800, w: 304, h: 216 };
        assert_eq!(nap(Some((350, 700)), win), NEAR);
        assert_eq!(nap(Some((1900, 100)), win), FAR);
        assert_eq!(nap(None, win), FAR);
    }
}
