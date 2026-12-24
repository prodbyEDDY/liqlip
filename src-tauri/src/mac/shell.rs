//! The small window queries that the shelf, the screenshots and the dictation overlay each keep in
//! a module of their own on Windows (`picker/win.rs`, `screenshot/windows.rs`, `clickthrough.rs`,
//! `session.rs`, `dictation/overlay.rs`), under the names they use there.

use super::{app, geo, window};
use crate::screenshot::windows::PxRect;
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};

pub use super::geo::cursor as cursor_pos;
pub use super::window::{click_through as set_click_through, exists as own_exists, hide, is_visible, rect as window_rect, show as show_no_activate};

/// The window that has the keyboard: ours, or the active app.
pub fn foreground() -> Option<isize> {
    Some(app::foreground()).filter(|&h| h != 0)
}

pub fn is_foreground(h: isize) -> bool {
    foreground() == Some(h)
}

/// The switch takes effect a moment later, so the answer is "there is something to switch to";
/// whoever types afterwards confirms it (`paste/focus.rs`).
pub fn set_foreground(h: isize) -> bool {
    let there = is_window(h);
    if there {
        app::activate(h);
    }
    there
}

/// macOS hands the focus over by itself.
pub fn allow_running_instance_foreground() {}

pub fn is_window(h: isize) -> bool {
    if super::is_window(h) { own_exists(h) } else { h != 0 && app::exists(super::pid_of(h)) }
}

pub fn is_own_process(h: isize) -> bool {
    h != 0 && super::pid_of(h) == app::me()
}

/// The menu bar never takes the focus.
pub fn is_shell_tray(_: isize) -> bool {
    false
}

pub fn is_tray_click_window(_: isize) -> bool {
    false
}

pub fn last_work_window() -> Option<isize> {
    None
}

/// Finder is in front with no window of its own.
pub fn is_desktop_window(h: isize) -> bool {
    !super::is_window(h) && app::bounds(h).is_none()
}

pub fn apply_toolwindow(h: isize) {
    window::overlay(h);
}

/// Any mouse button held: left, right, middle.
/// https://developer.apple.com/documentation/coregraphics/cgeventsource/buttonstate(_:button:)
pub fn mouse_buttons_down() -> bool {
    [CGMouseButton::Left, CGMouseButton::Right, CGMouseButton::Center]
        .into_iter()
        .any(|b| CGEventSource::button_state(CGEventSourceStateID::HIDSystemState, b))
}

pub use self::mouse_buttons_down as button_down;
pub use self::mouse_buttons_down as mouse_button_down;

pub fn root_window_at(x: i32, y: i32) -> Option<isize> {
    app::at(x, y)
}

/// Everything that changes the dock: how many screens there are, and the frame, the work area
/// (menu bar, Dock) and the scale of the one that `(x, y)` is on.
pub fn display_signature(centre: (i32, i32)) -> [i32; 14] {
    let all = geo::screens();
    let mut sig = [0; 14];
    sig[0] = all.len() as i32;
    if let Some(s) = all.iter().find(|s| s.display.px.contains(centre)) {
        let (f, w) = (s.display.px, s.work);
        sig[1..10].copy_from_slice(&[f.x, f.y, f.w, f.h, w.x, w.y, w.w, w.h, (s.display.scale * 100.0) as i32]);
    }
    sig
}

/// The screen the user is working on: the active app's window, else the cursor.
pub fn active_monitor() -> isize {
    let all = geo::displays();
    let at = |p: (i32, i32)| all.iter().find(|d| d.px.contains(p));
    let window = foreground().and_then(app::bounds).and_then(|r| at((r.x + r.w / 2, r.y + r.h / 2)));
    window.or_else(|| geo::cursor().and_then(at)).or(all.first()).map_or(0, |d| d.id as isize)
}

/// `(work area, whole screen, scale)` of a display from [`active_monitor`].
pub fn screen(monitor: isize) -> Option<(PxRect, PxRect, f64)> {
    geo::screens().into_iter().find(|s| s.display.id as isize == monitor).map(|s| (s.work, s.display.px, s.display.scale))
}
