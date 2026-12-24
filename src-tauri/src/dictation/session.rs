//! Dictation session state machine: trigger → microphone → recogniser → polish → insert.
//! See docs/dictation.md.
#![allow(dead_code)] // foundation stub: remove when implemented

#[allow(unused_imports)]
use crate::model::*;
use tauri::AppHandle;

/// Called by `triggers` on its worker thread, never from a hook callback.
pub fn on_trigger(app: &AppHandle, mode: TriggerMode, pressed: bool) {
    let _ = (app, mode, pressed);
}

/// Start / stop (tray, command).
pub fn toggle(app: &AppHandle) {
    let _ = app;
}

/// Escape, tray, window teardown: drop the current dictation.
pub fn cancel(app: &AppHandle) {
    let _ = app;
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Current phase (the overlay and settings ask on load).
#[tauri::command]
pub async fn dictation_state(app: AppHandle) -> Result<DictationState, String> {
    let _ = app;
    Err("unimplemented: dictation_state".into())
}

/// Start / stop, as a toggle trigger does.
#[tauri::command]
pub async fn dictation_toggle(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_toggle".into())
}

/// Drop the current dictation.
#[tauri::command]
pub async fn dictation_cancel(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_cancel".into())
}

/// Insert the last dictated text again.
#[tauri::command]
pub async fn dictation_repeat_last(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_repeat_last".into())
}

/// "Try it": record without inserting.
#[tauri::command]
pub async fn dictation_try_start(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_try_start".into())
}

/// Finish "try it" and return the text.
#[tauri::command]
pub async fn dictation_try_stop(app: AppHandle) -> Result<DictationResult, String> {
    let _ = app;
    Err("unimplemented: dictation_try_stop".into())
}
