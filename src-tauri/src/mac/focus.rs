//! The macOS half of `paste/focus.rs`.

use super::{app, pid_of, window};
use crate::model::TargetInfo;
use crate::paste::focus::Target;

pub use super::app::{bring_to_front, foreground};

pub struct Probe {
    pub own_process: bool,
    pub class: String,
    pub visible: bool,
    pub minimized: bool,
}

pub fn probe(h: isize) -> Probe {
    let own = pid_of(h) == app::me();
    let visible = if super::is_window(h) { window::is_visible(h) } else { app::is_alive(pid_of(h)) && !is_system(pid_of(h)) };
    Probe { own_process: own, class: String::new(), visible, minimized: own && window::is_minimized(h) }
}

/// The lock screen and the like take the focus, but nobody types a clip there.
fn is_system(pid: i32) -> bool {
    app::path(pid).is_some_and(|p| p.starts_with("/System/Library/CoreServices/") && !p.ends_with("/Finder.app"))
}

pub fn is_alive(h: isize, pid: u32) -> bool {
    if super::is_window(h) {
        return window::is_visible(h);
    }
    pid_of(h) as u32 == pid && app::is_alive(pid as i32)
}

pub fn root_owner(h: isize) -> isize {
    h
}

pub fn describe(h: isize) -> Option<Target> {
    let pid = pid_of(h);
    let exe = app::path(pid).unwrap_or_default();
    let own = super::is_window(h);
    let title = if own { window::title(h) } else { app::window_title(pid) };
    let name = app::name(pid).unwrap_or_else(|| title.clone());
    if exe.is_empty() && name.is_empty() {
        return None;
    }
    let icon_url = if exe.is_empty() { None } else { crate::capture::app_icon_data_url(&exe) };
    // "Elevated" is a window that does not take our keystrokes. On a Mac that is every other app
    // until the user allows Accessibility.
    let elevated = !own && crate::paste::uipi::target_is_elevated(pid as u32);
    Some(Target { hwnd: h, pid: pid as u32, info: TargetInfo { exe, name, title, icon_url, elevated } })
}
