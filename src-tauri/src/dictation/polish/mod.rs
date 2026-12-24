//! Text after recognition: local clean-up rules, replacements, optional Claude pass, API key.
//! See docs/dictation.md.
#![allow(dead_code)] // foundation stub: remove when implemented

#[allow(unused_imports)]
use crate::model::*;
use tauri::AppHandle;

/// What the text goes through after recognition.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PolishOutcome {
    pub text: String,
    /// 0 = the cloud was not used.
    pub ms: i64,
    /// `"polish_failed"` / `"polish_timeout"` — the locally cleaned text is in `text`.
    pub notice: Option<String>,
}

/// Local rules only (fillers, voice commands, punctuation/capitals switches, replacements).
/// Pure; also applied to live segments.
pub fn local(text: &str, settings: &DictationSettings) -> String {
    let _ = settings;
    text.to_string()
}

/// Will [`run`] call the cloud for this text? (drives the `polishing` phase)
pub fn uses_cloud(app: &AppHandle, text: &str, settings: &DictationSettings) -> bool {
    let _ = (app, text, settings);
    false
}

/// Blocking: local rules, then Claude when enabled. Never fails: falls back to the local text.
/// `cancelled` is polled so Escape does not wait for the network.
pub fn run(app: &AppHandle, text: &str, settings: &DictationSettings, cancelled: &dyn Fn() -> bool) -> PolishOutcome {
    let _ = (app, cancelled);
    PolishOutcome { text: local(text, settings), ms: 0, notice: None }
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Is an Anthropic key saved.
#[tauri::command]
pub async fn dictation_key_status(app: AppHandle) -> Result<ApiKeyStatus, String> {
    let _ = app;
    Err("unimplemented: dictation_key_status".into())
}

/// Save the key (DPAPI).
#[tauri::command]
pub async fn dictation_key_set(app: AppHandle, key: String) -> Result<ApiKeyStatus, String> {
    let _ = (app, key);
    Err("unimplemented: dictation_key_set".into())
}

/// Delete the key.
#[tauri::command]
pub async fn dictation_key_clear(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_key_clear".into())
}

/// Check the key with Anthropic (`invalid: key`, `failed: network`, …).
#[tauri::command]
pub async fn dictation_key_test(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_key_test".into())
}

/// Run the polish step on a sample.
#[tauri::command]
pub async fn dictation_polish_test(app: AppHandle, text: String) -> Result<String, String> {
    let _ = (app, text);
    Err("unimplemented: dictation_polish_test".into())
}
