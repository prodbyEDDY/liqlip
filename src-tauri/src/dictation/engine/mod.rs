//! Speech recognition: model catalog, downloads, loaded engine, streaming.
//! See docs/dictation.md.
#![allow(dead_code)] // foundation stub: remove when implemented

pub mod catalog;
mod catalog_data;
mod download;
pub mod files;
#[cfg(test)]
mod load_test;
pub mod models;

#[allow(unused_imports)]
use crate::model::*;
use tauri::AppHandle;

/// Recognition result; `text` is as the model gave it (rules run later, in `polish`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SttResult {
    pub text: String,
    pub ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamUpdate {
    /// Text that will not change any more (grows only).
    pub committed: String,
    /// The current guess after it.
    pub tentative: String,
}

/// Live recognition of one dictation. True streaming models decode as audio comes; the other
/// models are fed by voice-activity segments (a segment is committed at a pause).
pub trait SttStream: Send {
    /// 16 kHz mono; may block while decoding (called on the session's worker, not on audio).
    fn accept(&mut self, samples: &[f32]);
    fn update(&mut self) -> StreamUpdate;
    /// Decode the rest and return the whole text.
    fn finish(self: Box<Self>) -> Result<SttResult, DictationErrorCode>;
}

pub fn init(app: &AppHandle) {
    let _ = app;
}

/// The active model is downloaded (it may still have to be loaded).
pub fn is_ready(app: &AppHandle) -> bool {
    let _ = app;
    false
}

/// Start loading the active model in the background (called when a dictation starts).
pub fn warm(app: &AppHandle) {
    let _ = app;
}

/// Blocking: loads the model if needed, then recognises 16 kHz mono audio.
pub fn transcribe(app: &AppHandle, samples: &[f32]) -> Result<SttResult, DictationErrorCode> {
    let _ = (app, samples);
    Err(DictationErrorCode::NoModel)
}

/// Blocking: loads the model if needed, then opens a live stream.
pub fn open_stream(app: &AppHandle) -> Result<Box<dyn SttStream>, DictationErrorCode> {
    let _ = app;
    Err(DictationErrorCode::NoModel)
}

/// App exit: stop downloads (keeping partial files) and free native handles.
pub fn stop(app: &AppHandle) {
    let _ = app;
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// What is loaded and where it runs.
#[tauri::command]
pub async fn dictation_engine_status(app: AppHandle) -> Result<SttEngineStatus, String> {
    let _ = app;
    Err("unimplemented: dictation_engine_status".into())
}

/// Load the active model now.
#[tauri::command]
pub async fn dictation_engine_load(app: AppHandle) -> Result<SttEngineStatus, String> {
    let _ = app;
    Err("unimplemented: dictation_engine_load".into())
}

/// Free the memory.
#[tauri::command]
pub async fn dictation_engine_unload(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_engine_unload".into())
}
