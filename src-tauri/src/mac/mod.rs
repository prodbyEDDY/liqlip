//! Everything that talks to macOS (docs/macos.md). The modules that need the system pick their
//! implementation here on a Mac and their own Win32 one on Windows, under the same names.
//!
//! **Window handles** (`isize`, an HWND on Windows): one of our windows is its `NSWindow`
//! pointer, another app is its process id — on a Mac the focus belongs to the app, and the app
//! gives it to its own key window. A pointer is always above `u32::MAX` in a 64-bit process, so
//! the two never meet ([`pid_of`]).
//!
//! **Threads**: AppKit windows live on the main thread. [`main`] runs a closure there and waits
//! for it, but not for long: a caller that gave up gets `None`.

pub mod app;
pub mod capture;
pub mod expand;
pub mod focus;
pub mod geo;
pub mod grab;
pub mod hotkeys;
pub mod icons;
pub mod input;
pub mod keys;
pub mod locale;
pub mod media;
pub mod mute;
pub mod ocr;
pub mod pasteboard;
pub mod permissions;
pub mod drag;
pub mod shell;
pub mod sound;
pub mod triggers;
pub mod window;

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use std::time::Duration;

/// How long a worker waits for the main thread.
const MAIN_WAIT: Duration = Duration::from_millis(1500);

/// Run `f` on the main thread and return what it returned; `None` if the main thread did not get
/// to it in time (it may still run later).
pub fn main<T: Send + 'static>(f: impl FnOnce(MainThreadMarker) -> T + Send + 'static) -> Option<T> {
    if let Some(mtm) = MainThreadMarker::new() {
        return Some(f(mtm));
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            let _ = tx.send(f(mtm));
        }
    });
    rx.recv_timeout(MAIN_WAIT).ok()
}

/// Run `f` on the main thread, without waiting unless this is it.
pub fn post(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if let Some(mtm) = MainThreadMarker::new() {
        return f(mtm);
    }
    DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            f(mtm);
        }
    });
}

/// The process behind a handle: another app's pid, ours for one of our windows; 0 for none.
pub fn pid_of(h: isize) -> i32 {
    match i32::try_from(h) {
        Ok(pid) if pid > 0 => pid,
        _ if h == 0 => 0,
        _ => std::process::id() as i32,
    }
}

/// Is the handle one of our `NSWindow`s (as opposed to an app)?
pub fn is_window(h: isize) -> bool {
    h != 0 && i32::try_from(h).is_err()
}

/// First thing in `setup()`.
pub fn start(app: &mut tauri::App) {
    use objc2_foundation::{ns_string, NSActivityOptions, NSProcessInfo};
    // Lives in the menu bar: no Dock icon, no menu of its own (`LSUIElement`, also for `tauri dev`).
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    // App Nap would slow the timers of an app without windows: the pasteboard is watched by one.
    let activity = NSProcessInfo::processInfo()
        .beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("Watching the clipboard"));
    std::mem::forget(activity); // for the life of the process
}

/// "Open with…": the applications folder in a file dialog, as in Finder's "Other…".
pub fn open_with(app: &tauri::AppHandle, file: &std::path::Path) -> Result<(), String> {
    use tauri_plugin_dialog::DialogExt;
    use tauri_plugin_opener::OpenerExt;
    let picked = app.dialog().file().add_filter("app", &["app"]).set_directory("/Applications").blocking_pick_file();
    let Some(with) = picked.and_then(|p| p.into_path().ok()) else { return Ok(()) };
    app.opener().open_path(file.to_string_lossy(), Some(with.to_string_lossy())).map_err(|e| format!("failed: {e}"))
}
