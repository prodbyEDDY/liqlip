//! What is computed from the 16 kHz stream while recording: the level and the silence.

/// About 30 values a second.
const LEVEL_SAMPLES: usize = 533;

/// RMS (0..1) of consecutive blocks of [`LEVEL_SAMPLES`].
#[derive(Default)]
pub struct LevelMeter {
    sum: f32,
    n: usize,
}

impl LevelMeter {
    /// The newest finished block, if one ended inside `samples`.
    pub fn push(&mut self, samples: &[f32]) -> Option<f32> {
        let mut out = None;
        for s in samples {
            self.sum += s * s;
            self.n += 1;
            if self.n == LEVEL_SAMPLES {
                out = Some((self.sum / LEVEL_SAMPLES as f32).sqrt().min(1.0));
                (self.sum, self.n) = (0.0, 0);
            }
        }
        out
    }
}

/// 20 ms.
const FRAME: usize = 320;
/// Quieter than this is silence in any room (−50 dBFS).
const FLOOR_MIN: f32 = 0.001;
const FLOOR_MAX: f32 = 0.03;
/// Speech is this many times louder than the room (9.5 dB).
const OVER_FLOOR: f32 = 3.0;

/// How long nobody has spoken. The room's own noise is followed: down at once, up slowly (a
/// doubling in about 3 s), so a fan switched on does not pass for speech for ever.
pub struct SilenceTracker {
    sum: f32,
    n: usize,
    floor: f32,
    quiet_frames: u32,
}

impl Default for SilenceTracker {
    fn default() -> Self {
        SilenceTracker { sum: 0.0, n: 0, floor: 0.005, quiet_frames: 0 }
    }
}

impl SilenceTracker {
    /// Milliseconds of silence up to now.
    pub fn push(&mut self, samples: &[f32]) -> u32 {
        for s in samples {
            self.sum += s * s;
            self.n += 1;
            if self.n == FRAME {
                let rms = (self.sum / FRAME as f32).sqrt();
                (self.sum, self.n) = (0.0, 0);
                if rms > self.floor * OVER_FLOOR {
                    self.quiet_frames = 0;
                } else {
                    self.quiet_frames += 1;
                }
                self.floor = if rms < self.floor { rms } else { (self.floor * 1.0046).min(rms) }.clamp(FLOOR_MIN, FLOOR_MAX);
            }
        }
        self.quiet_frames * 20
    }
}

/// Nothing but digital or near-digital silence: there is no point in asking the recogniser
/// (some models invent words for it).
pub fn is_silent(samples: &[f32]) -> bool {
    samples.chunks(FRAME).all(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt() < 0.0005)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(level: f32, ms: usize) -> Vec<f32> {
        (0..ms * 16).map(|i| if i % 2 == 0 { level } else { -level }).collect()
    }

    #[test]
    fn level_is_the_rms_thirty_times_a_second() {
        let mut m = LevelMeter::default();
        let blocks = noise(0.25, 1_000).chunks(160).filter_map(|c| m.push(c)).collect::<Vec<_>>();
        assert_eq!(blocks.len(), 30);
        assert!(blocks.iter().all(|v| (v - 0.25).abs() < 1e-3));
        assert_eq!(LevelMeter::default().push(&noise(3.0, 100)), Some(1.0), "never above 1");
    }

    #[test]
    fn silence_counts_from_the_last_word() {
        let mut t = SilenceTracker::default();
        assert!(t.push(&noise(0.0005, 500)) >= 480);
        assert_eq!(t.push(&noise(0.1, 300)), 0, "speech resets it");
        assert_eq!(t.push(&noise(0.0005, 2_000)), 2_000);
        assert_eq!(t.push(&noise(0.02, 40)), 0, "a quiet voice in a quiet room is speech");
    }

    #[test]
    fn a_steady_fan_becomes_silence() {
        let mut t = SilenceTracker::default();
        t.push(&noise(0.0005, 500));
        assert_eq!(t.push(&noise(0.015, 100)), 0);
        t.push(&noise(0.015, 15_000));
        assert!(t.push(&noise(0.015, 1_000)) > 1_000);
    }

    #[test]
    fn only_real_silence_is_silent() {
        assert!(is_silent(&[]));
        assert!(is_silent(&noise(0.0002, 1_000)));
        let mut s = noise(0.0002, 1_000);
        s.extend(noise(0.01, 40));
        assert!(!is_silent(&s), "one short word");
    }
}
