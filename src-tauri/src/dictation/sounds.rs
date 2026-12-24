//! The start and stop sounds (`settings.dictation.sounds`): two low notes of a felt
//! mallet, a fifth up / down, synthesized in memory and played like the shutter click (`screenshot/sound.rs`).
//!
//! They stay out of the recording. The stop sound plays after the microphone is closed. The start
//! sound plays at the key press, while the microphone is still opening; what the speakers leak
//! into the first moments is removed by [`ToneFilter`] — a notch exactly at the two notes, so a
//! word spoken right at the press is kept (cutting the moment out would eat it).

use super::audio::OUT_RATE;
use std::sync::OnceLock;
use std::time::Duration;

const RATE: u32 = 44_100;
/// G3 and D4: deep, yet within what laptop speakers can play.
const NOTES: [f32; 2] = [196.0, 293.66];
/// The second note starts while the first still rings: one gesture, not two beeps.
const STEP_MS: u32 = 75;
const NOTE_MS: u32 = 300;
const ATTACK_MS: f32 = 7.0;
/// A struck bar: `(multiple of the note, loudness, decay in ms)`. The overtones die first, which
/// leaves the warm low tone.
const PARTIALS: [(f32, f32, f32); 4] = [(1.0, 1.0, 70.0), (2.0, 0.2, 38.0), (3.0, 0.06, 20.0), (4.0, 0.05, 11.0)];
/// About −13 dBFS. The ear hears 200 Hz some 10 dB weaker than 1 kHz, so this is still quiet.
const PEAK: f32 = 0.22;
/// From the press until the start sound has surely left the speakers (length + output latency).
pub const START_TAIL: Duration = Duration::from_millis(460);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Start,
    Stop,
}

fn samples(cue: Cue) -> Vec<f32> {
    let n = (RATE * NOTE_MS / 1000) as usize;
    let mut notes = NOTES;
    if cue == Cue::Stop {
        notes.reverse();
    }
    let step = (RATE * STEP_MS / 1000) as usize;
    let mut out = vec![0f32; n + step];
    for (k, freq) in notes.into_iter().enumerate() {
        for i in 0..n {
            let ms = i as f32 * 1000.0 / RATE as f32;
            let ease = |x: f32| (std::f32::consts::FRAC_PI_2 * x.clamp(0.0, 1.0)).sin().powi(2);
            let edge = ease(ms / ATTACK_MS) * ease((NOTE_MS as f32 - ms) / 40.0);
            let tone: f32 = PARTIALS
                .iter()
                .map(|(m, gain, decay)| gain * (-ms / decay).exp() * (std::f32::consts::TAU * freq * m * ms / 1000.0).sin())
                .sum();
            out[k * step + i] += edge * tone;
        }
    }
    let peak = out.iter().fold(0f32, |m, s| m.max(s.abs()));
    out.iter_mut().for_each(|s| *s *= PEAK / peak);
    out
}

/// RIFF/WAVE, PCM, mono, 16 bits.
fn wav(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&((s * f32::from(i16::MAX)).round() as i16).to_le_bytes());
    }
    w
}

/// Play without waiting (`PlaySoundW`: the buffer must live until the sound ends — it is static).
pub fn play(cue: Cue) {
    static WAVS: OnceLock<[Vec<u8>; 2]> = OnceLock::new();
    let wavs = WAVS.get_or_init(|| [wav(&samples(Cue::Start)), wav(&samples(Cue::Stop))]);
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // SAFETY: with SND_MEMORY the pointer is a WAV image read as bytes; it is `'static`.
        let ok = unsafe { PlaySoundW(PCWSTR(wavs[cue as usize].as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
        if !ok.as_bool() {
            crate::logx::warn("dictation", "sound refused (no audio device?)");
        }
    }
    #[cfg(not(windows))]
    let _ = (wavs, cue);
}

/// Audio EQ Cookbook notch (https://www.w3.org/TR/audio-eq-cookbook/): `b = [1, −2cos ω0, 1]`,
/// `a = [1 + α, −2cos ω0, 1 − α]`.
#[derive(Clone, Copy)]
struct Notch {
    b0: f32,
    b1: f32,
    a2: f32,
    x: [f32; 2],
    y: [f32; 2],
}

impl Notch {
    fn new(freq: f32) -> Notch {
        let w0 = std::f32::consts::TAU * freq / OUT_RATE as f32;
        let alpha = w0.sin() / (2.0 * 6.0); // Q = 6: the notes ring, so they are narrow; the voice around them stays
        let a0 = 1.0 + alpha;
        Notch { b0: 1.0 / a0, b1: -2.0 * w0.cos() / a0, a2: (1.0 - alpha) / a0, x: [0.0; 2], y: [0.0; 2] }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * (x + self.x[1]) + self.b1 * (self.x[0] - self.y[0]) - self.a2 * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Removes the start sound from the first samples of a 16 kHz recording. The same instance data
/// gives the same result, so the live stream and the finished recording stay identical.
pub struct ToneFilter {
    notches: [Notch; 2],
    left: usize,
}

/// The filter fades out over the last 10 ms, without a click.
const FADE: usize = OUT_RATE as usize / 100;

impl ToneFilter {
    /// For a recording whose first sample came `after_press` the sound was started.
    pub fn new(after_press: Duration) -> ToneFilter {
        let left = START_TAIL.saturating_sub(after_press).as_millis() as usize * OUT_RATE as usize / 1000;
        ToneFilter { notches: NOTES.map(Notch::new), left }
    }

    pub fn off() -> ToneFilter {
        ToneFilter { notches: NOTES.map(Notch::new), left: 0 }
    }

    pub fn active(&self) -> bool {
        self.left > 0
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        for s in samples.iter_mut().take(self.left) {
            let clean = self.notches.iter_mut().fold(*s, |v, n| n.run(v));
            let wet = (self.left as f32 / FADE as f32).min(1.0);
            *s += (clean - *s) * wet;
            self.left -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(s: &[f32]) -> f32 {
        s.iter().map(|v| v * v).sum()
    }

    /// The start sound as a microphone at 16 kHz hears it.
    fn leaked() -> Vec<f32> {
        let s = samples(Cue::Start);
        (0..s.len() * OUT_RATE as usize / RATE as usize).map(|i| s[i * RATE as usize / OUT_RATE as usize]).collect()
    }

    #[test]
    fn the_sounds_are_short_soft_and_different() {
        for cue in [Cue::Start, Cue::Stop] {
            let s = samples(cue);
            assert!(s.len() < RATE as usize * 4 / 10);
            let peak = s.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!((peak - PEAK).abs() < 1e-4);
            assert!(s[0].abs() < 1e-3 && s[s.len() - 1].abs() < 1e-3, "no click at the edges");
            assert_eq!(wav(&s).len(), 44 + s.len() * 2);
        }
        assert_ne!(samples(Cue::Start), samples(Cue::Stop));
    }

    #[test]
    fn the_start_sound_is_removed_from_the_recording() {
        let mut s = leaked();
        let before = energy(&s);
        ToneFilter::new(Duration::ZERO).process(&mut s);
        assert!(energy(&s) < before * 0.1, "{} of {before}", energy(&s));
    }

    #[test]
    fn a_word_spoken_over_the_sound_is_kept() {
        for freq in [150.0f32, 400.0, 2_500.0] {
            let mut s: Vec<f32> = (0..3_200).map(|i| 0.2 * (std::f32::consts::TAU * freq * i as f32 / 16_000.0).sin()).collect();
            let before = energy(&s);
            ToneFilter::new(Duration::ZERO).process(&mut s);
            assert!(energy(&s) > before * 0.75, "{freq} Hz");
        }
    }

    #[test]
    fn it_touches_nothing_after_its_time_and_splits_cleanly() {
        let input: Vec<f32> = (0..8_000).map(|i| ((i * 37) % 101) as f32 / 101.0 - 0.5).collect();
        let mut whole = input.clone();
        ToneFilter::new(START_TAIL - Duration::from_millis(100)).process(&mut whole);
        assert_eq!(whole[1_600..], input[1_600..]);
        let mut parts = input.clone();
        let mut f = ToneFilter::new(START_TAIL - Duration::from_millis(100));
        parts.chunks_mut(333).for_each(|c| f.process(c));
        assert_eq!(parts, whole);
        let mut late = input.clone();
        let mut f = ToneFilter::new(Duration::from_secs(2));
        f.process(&mut late);
        assert!(!f.active() && late == input);
        ToneFilter::off().process(&mut late);
        assert_eq!(late, input);
    }
}
