//! The dictation overlay window (label `dictation`): the liquid cap. Pre-created hidden,
//! never activated, never takes a click, hidden (SW_HIDE) whenever no dictation runs.
#![allow(dead_code)] // foundation stub: remove when implemented

use tauri::AppHandle;

/// Called once from `lib.rs::build_windows`.
pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let _ = app;
    Ok(())
}

/// Dock on the monitor of the active window and show without activation.
pub fn show(app: &AppHandle) {
    let _ = app;
}

/// Hide after the exit animation; a `show` in the meantime wins.
pub fn hide(app: &AppHandle) {
    let _ = app;
}
