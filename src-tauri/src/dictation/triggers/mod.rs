//! What starts a dictation: keys (sided modifiers too), mouse buttons.
//! See docs/dictation.md.
#![allow(dead_code)] // foundation stub: remove when implemented

#[allow(unused_imports)]
use crate::model::*;
use tauri::AppHandle;

/// Install what `settings.dictation.triggers` needs and follow settings changes.
pub fn init(app: &AppHandle) {
    let _ = app;
}

/// While a session is active Escape is swallowed and cancels it.
pub fn set_session_active(active: bool) {
    let _ = active;
}

/// App exit: remove hooks.
pub fn stop() {}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Record a key, chord or mouse button → `dictation:trigger_captured`.
#[tauri::command]
pub async fn dictation_trigger_record(app: AppHandle, on: bool) -> Result<(), String> {
    let _ = (app, on);
    Err("unimplemented: dictation_trigger_record".into())
}
