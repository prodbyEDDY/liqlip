//! Microphone capture (WASAPI through cpal), 16 kHz mono f32, levels, device list.
//! See docs/dictation.md.
#![allow(dead_code)] // foundation stub: remove when implemented

#[allow(unused_imports)]
use crate::model::*;
use tauri::AppHandle;

/// A running recording. Samples reach `on_samples` as 16 kHz mono f32 in small blocks, on the
/// capture worker thread (never the WASAPI callback).
pub struct Recording {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEvent {
    /// The device disappeared or the driver failed; no more samples follow.
    Lost,
}

impl Recording {
    /// Open the device (`""` = system default). Returns within ~3 s even with a hung driver.
    pub fn start(
        mic: &str,
        on_samples: impl FnMut(&[f32]) + Send + 'static,
        on_event: impl FnMut(AudioEvent) + Send + 'static,
    ) -> Result<Recording, DictationErrorCode> {
        let _ = (mic, on_samples, on_event);
        Err(DictationErrorCode::NoMic)
    }

    /// Stop and return everything recorded (16 kHz mono).
    pub fn stop(self) -> Vec<f32> {
        Vec::new()
    }
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Input devices.
#[tauri::command]
pub async fn dictation_mics(app: AppHandle) -> Result<Vec<MicInfo>, String> {
    let _ = app;
    Err("unimplemented: dictation_mics".into())
}

/// Level meter in settings (`dictation:level`, session 0).
#[tauri::command]
pub async fn dictation_mic_test(app: AppHandle, on: bool) -> Result<(), String> {
    let _ = (app, on);
    Err("unimplemented: dictation_mic_test".into())
}
