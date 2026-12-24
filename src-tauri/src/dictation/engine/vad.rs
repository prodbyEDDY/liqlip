//! Voice activity: Silero VAD through sherpa-onnx.

use std::path::Path;

use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use super::stream::{Gate, Loudness, WINDOW};

pub const MIN_SPEECH_S: f32 = 0.1;
pub const MIN_SILENCE_S: f32 = 0.2;

pub struct Silero(VoiceActivityDetector);

impl Silero {
    /// `None` when the model file is missing or broken.
    pub fn load(model: &Path) -> Option<Silero> {
        if !model.is_file() {
            return None;
        }
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(model.to_string_lossy().into_owned()),
                threshold: 0.4,
                min_silence_duration: MIN_SILENCE_S,
                min_speech_duration: MIN_SPEECH_S,
                window_size: WINDOW as i32,
                // Past this the detector turns strict and finds a pause sooner.
                max_speech_duration: 18.0,
            },
            sample_rate: 16_000,
            num_threads: 1,
            provider: Some("cpu".into()),
            ..Default::default()
        };
        VoiceActivityDetector::create(&config, 60.0).map(Silero)
    }
}

impl Gate for Silero {
    fn speech(&mut self, window: &[f32]) -> bool {
        self.0.accept_waveform(window);
        // Its own segments are not used: `stream` cuts by the state alone.
        self.0.clear();
        self.0.detected()
    }
}

pub fn gate(model: &Path) -> (Box<dyn Gate>, bool) {
    match Silero::load(model) {
        Some(s) => (Box::new(s), true),
        None => (Box::new(Loudness::new()), false),
    }
}
