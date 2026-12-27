//! "Try it" in settings: the same microphone, model and clean-up, but nothing is inserted, stored
//! or remembered. While it records, triggers do nothing — the user is testing in our own window.

use super::{error_text, hub, Msg};
use crate::dictation::audio::{self, LevelMeter, Recording, OUT_RATE};
use crate::dictation::{engine, polish};
use crate::model::*;
use crate::{events, settings};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// Longer than anybody tries, shorter than a forgotten open microphone may last.
const LIMIT: Duration = Duration::from_secs(120);

enum Trial {
    Opening,
    Recording(Recording),
    /// Closed by the time limit; the text can still be asked for.
    Recorded(Vec<f32>),
}

static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);
/// Counts trials; the watcher of an old one stops.
static GEN: AtomicU64 = AtomicU64::new(0);

pub fn active() -> bool {
    matches!(*TRIAL.lock(), Some(Trial::Opening | Trial::Recording(_)))
}

/// Blocking (the microphone opens within 3 s).
pub fn start(app: &AppHandle) -> Result<(), String> {
    let hub = hub(app);
    if !matches!(hub.state.lock().phase, DictationPhase::Idle | DictationPhase::Error | DictationPhase::Card) {
        return Err("busy: a dictation is running".into());
    }
    if !engine::is_ready(app) {
        return Err(error_text(DictationErrorCode::NoModel));
    }
    let gen = {
        let mut trial = TRIAL.lock();
        if matches!(*trial, Some(Trial::Opening | Trial::Recording(_))) {
            return Err("busy: already recording".into());
        }
        *trial = Some(Trial::Opening);
        GEN.fetch_add(1, Ordering::SeqCst) + 1
    };
    audio::stop_test();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = hub.tx.lock().send(Msg::ReserveId(tx));
    let session = rx.recv_timeout(Duration::from_secs(1)).unwrap_or(0);
    let emit = app.clone();
    let mut meter = LevelMeter::default();
    let opened = Recording::start(
        &settings::get(app).dictation.mic,
        move |s| {
            if let Some(level) = meter.push(s) {
                events::dictation_level(&emit, &DictationLevel { session, level });
            }
        },
        |_| {}, // a lost microphone: what was recorded is still there for `stop`
    );
    let rec = match opened {
        Ok(r) => r,
        Err(code) => {
            *TRIAL.lock() = None;
            return Err(error_text(code));
        }
    };
    engine::warm(app);
    *TRIAL.lock() = Some(Trial::Recording(rec));
    let app = app.clone();
    std::thread::spawn(move || watch(&app, gen));
    Ok(())
}

/// The microphone never outlives the settings window or the limit.
fn watch(app: &AppHandle, gen: u64) {
    let end = Instant::now() + LIMIT;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let mut trial = TRIAL.lock();
        if GEN.load(Ordering::SeqCst) != gen || !matches!(*trial, Some(Trial::Recording(_))) {
            return;
        }
        let expired = Instant::now() >= end;
        if expired || !audio::settings_visible(app) {
            if let Some(Trial::Recording(rec)) = trial.take() {
                let samples = rec.stop();
                if expired {
                    *trial = Some(Trial::Recorded(samples));
                }
            }
            return;
        }
    }
}

/// Blocking: closes the microphone, recognises, cleans up.
pub fn stop(app: &AppHandle) -> Result<DictationResult, String> {
    let samples = {
        let mut trial = TRIAL.lock();
        match trial.take() {
            Some(Trial::Recording(rec)) => rec.stop(),
            Some(Trial::Recorded(samples)) => samples,
            opening @ Some(Trial::Opening) => {
                *trial = opening;
                return Err("busy: the microphone is opening".into());
            }
            None => return Err("not_found: nothing is being recorded".into()),
        }
    };
    let mut out = DictationResult {
        text: String::new(),
        raw_text: String::new(),
        audio_ms: samples.len() as i64 * 1000 / i64::from(OUT_RATE),
        recognition_ms: 0,
        polish_ms: 0,
        error: None,
    };
    out.error = if out.audio_ms < super::machine::MIN_AUDIO_MS as i64 {
        Some(DictationErrorCode::TooShort)
    } else if audio::is_silent(&samples) {
        Some(DictationErrorCode::NoSpeech)
    } else {
        match engine::transcribe(app, &samples) {
            Err(code) => Some(code),
            Ok(r) => {
                out.recognition_ms = r.ms;
                out.raw_text = r.text;
                if !out.raw_text.trim().is_empty() {
                    let p = polish::run(app, &out.raw_text, &[], &settings::get(app).dictation, &|| false);
                    out.polish_ms = p.ms;
                    out.text = p.text.trim().to_string();
                }
                out.text.is_empty().then_some(DictationErrorCode::NoSpeech)
            }
        }
    };
    Ok(out)
}
