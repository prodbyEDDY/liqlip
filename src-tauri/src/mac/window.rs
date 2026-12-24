//! Our own windows: `NSWindow` behind a handle. Everything runs on the main thread and looks the
//! pointer up in the app's window list first, so a handle of a closed window is simply not found.
//!
//! The overlays (shelf, toast, dictation, screenshots) belong to no Space and stay out of Mission
//! Control and Cmd+`: they show up over whatever the user is doing, full-screen apps included.

use super::{geo, main, post};
use crate::screenshot::windows::PxRect;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSWindow, NSWindowCollectionBehavior, NSWindowLevel, NSWindowSharingType};

/// Levels (CGWindowLevel.h): above the Dock and the menu bar, below the screen saver.
const OVERLAY: NSWindowLevel = 25; // kCGStatusWindowLevel
/// The frozen screen covers menus too.
const FROZEN: NSWindowLevel = 1000; // kCGScreenSaverWindowLevel

fn find(h: isize, mtm: MainThreadMarker) -> Option<Retained<NSWindow>> {
    if !super::is_window(h) {
        return None;
    }
    NSApplication::sharedApplication(mtm).windows().iter().find(|w| Retained::as_ptr(w) as isize == h)
}

/// Read something from a window; waits for the main thread.
fn read<T: Send + 'static>(h: isize, f: impl FnOnce(&NSWindow) -> T + Send + 'static) -> Option<T> {
    main(move |mtm| find(h, mtm).map(|w| f(&w))).flatten()
}

/// Change a window; from another thread it happens in a moment.
fn change(h: isize, f: impl FnOnce(&NSWindow) + Send + 'static) {
    post(move |mtm| {
        if let Some(w) = find(h, mtm) {
            f(&w);
        }
    });
}

/// The handle of a Tauri window.
pub fn handle(w: &tauri::WebviewWindow) -> Option<isize> {
    w.ns_window().ok().map(|p| p as isize).filter(|&h| h != 0)
}

/// The window of ours that has the keyboard.
pub fn key() -> Option<isize> {
    main(|mtm| NSApplication::sharedApplication(mtm).keyWindow().map(|w| Retained::as_ptr(&w) as isize)).flatten()
}

pub fn by_number(number: i64) -> Option<isize> {
    main(move |mtm| {
        let all = NSApplication::sharedApplication(mtm).windows();
        let found = all.iter().find(|w| w.windowNumber() as i64 == number);
        found.map(|w| Retained::as_ptr(&w) as isize)
    })
    .flatten()
}

pub fn exists(h: isize) -> bool {
    read(h, |_| ()).is_some()
}

pub fn is_visible(h: isize) -> bool {
    read(h, |w| w.isVisible()).unwrap_or(false)
}

pub fn is_minimized(h: isize) -> bool {
    read(h, |w| w.isMiniaturized()).unwrap_or(false)
}

pub fn title(h: isize) -> String {
    read(h, |w| w.title().to_string()).unwrap_or_default()
}

fn behave(w: &NSWindow, level: NSWindowLevel) {
    let want = NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::IgnoresCycle;
    if w.collectionBehavior() != want {
        w.setCollectionBehavior(want);
    }
    if w.level() != level {
        w.setLevel(level);
    }
    w.setHidesOnDeactivate(false);
}

/// The counterpart of `WS_EX_TOOLWINDOW`: an overlay, not a document window.
pub fn overlay(h: isize) {
    change(h, |w| behave(w, OVERLAY));
}

pub fn frozen_screen(h: isize) {
    change(h, |w| behave(w, FROZEN));
}

/// Show in front without taking the keyboard from the active app.
pub fn show(h: isize) {
    change(h, |w| w.orderFrontRegardless());
}

pub fn hide(h: isize) {
    change(h, |w| w.orderOut(None));
}

/// Show, give it the keys, and make Liqlip the active app. `activateIgnoringOtherApps` is
/// deprecated in favour of `activate`, which the system may refuse to an app that the user did
/// not click; a global shortcut is not a click.
pub fn focus(h: isize) {
    post(move |mtm| {
        let Some(w) = find(h, mtm) else { return };
        let app = NSApplication::sharedApplication(mtm);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        w.makeKeyAndOrderFront(None);
    });
}

pub fn click_through(h: isize, on: bool) {
    change(h, move |w| w.setIgnoresMouseEvents(on));
}

pub fn takes_clicks(h: isize) -> bool {
    read(h, |w| w.isVisible() && !w.ignoresMouseEvents()).unwrap_or(false)
}

/// Out of every screenshot and recording, ours and others'.
pub fn exclude_from_capture(h: isize) {
    change(h, |w| w.setSharingType(NSWindowSharingType::None));
}

/// Where a window is, in our pixels.
pub fn rect(h: isize) -> Option<PxRect> {
    geo::to_px(read(h, |w| geo::flip(w.frame()))?)
}

pub fn place(h: isize, r: PxRect) {
    let Some(points) = geo::to_points(r) else { return };
    change(h, move |w| {
        let frame = geo::flip(points);
        if w.frame() != frame {
            w.setFrame_display(frame, true);
        }
    });
}
