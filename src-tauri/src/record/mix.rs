//! The microphone and the sound of the computer become one track: 48 kHz, two channels, places
//! counted from the start of the film. Silence is filled in: WASAPI hands over nothing while
//! nothing plays (https://learn.microsoft.com/windows/win32/coreaudio/loopback-recording).

use super::timeline::SECOND;
use std::collections::VecDeque;

pub const RATE: i64 = 48_000;

/// Packets this close to the end of the previous one follow it without a seam (50 ms): their
/// stamps shake a little, and every correction is a click.
const SLACK: i64 = RATE / 20;

/// The frame of the track at the moment `media`.
pub fn frame_at(media: i64) -> i64 {
    (i128::from(media) * i128::from(RATE) / i128::from(SECOND)) as i64
}

#[derive(Debug, Default)]
struct Source {
    /// Place of `frames[0]`.
    base: i64,
    frames: VecDeque<[f32; 2]>,
}

impl Source {
    fn end(&self) -> i64 {
        self.base + self.frames.len() as i64
    }

    fn push(&mut self, at: i64, data: &[f32]) {
        let mut skip = 0;
        let end = self.end();
        if at > end + SLACK {
            self.frames.extend(std::iter::repeat_n([0.0; 2], (at - end) as usize));
        } else if at < end - SLACK {
            skip = (end - at) as usize;
        }
        self.frames.extend(data.chunks_exact(2).skip(skip).map(|f| [f[0], f[1]]));
    }

    /// Add what lies in `from..` to `out` and forget everything before its end.
    fn add(&mut self, from: i64, out: &mut [[f32; 2]]) {
        let to = from + out.len() as i64;
        while self.base < to {
            let Some(f) = self.frames.pop_front() else {
                self.base = to;
                break;
            };
            if self.base >= from {
                let o = &mut out[(self.base - from) as usize];
                o[0] += f[0];
                o[1] += f[1];
            }
            self.base += 1;
        }
    }
}

#[derive(Debug, Default)]
pub struct Mixer {
    sources: [Source; 2],
    written: i64,
}

impl Mixer {
    /// Interleaved stereo of `source` (0 or 1) that starts at the moment `media`.
    pub fn push(&mut self, source: usize, media: i64, data: &[f32]) {
        self.sources[source].push(frame_at(media), data);
    }

    /// Everything up to the moment `media`: the place it starts at and 16-bit stereo.
    pub fn take(&mut self, media: i64) -> Option<(i64, Vec<i16>)> {
        let from = self.written;
        let n = frame_at(media) - from;
        if n <= 0 {
            return None;
        }
        let mut sum = vec![[0f32; 2]; n as usize];
        for s in &mut self.sources {
            s.add(from, &mut sum);
        }
        self.written += n;
        Some((from, sum.iter().flatten().map(|v| (soft(*v) * 32767.0) as i16).collect()))
    }
}

/// Two loud sources together go over the edge: bend the top instead of cutting it off.
fn soft(v: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let a = v.abs();
    if a <= KNEE {
        v
    } else {
        (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh()).copysign(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = SECOND / 1000;

    fn tone(ms: usize, v: f32) -> Vec<f32> {
        vec![v; ms * 48 * 2]
    }

    #[test]
    fn gaps_are_silence_and_shaky_stamps_leave_no_seam() {
        let mut m = Mixer::default();
        m.push(0, 0, &tone(10, 0.5));
        m.push(0, 11 * MS, &tone(10, 0.5));
        m.push(0, 200 * MS, &tone(10, 0.5));
        let (from, out) = m.take(300 * MS).unwrap();
        assert_eq!((from, out.len()), (0, 300 * 48 * 2));
        let at = |ms: usize| out[ms * 48 * 2];
        assert!(at(9) > 16000 && at(10) > 16000 && at(19) > 16000);
        assert_eq!((at(21), at(100), at(199)), (0, 0, 0));
        assert!(at(200) > 16000);
        assert_eq!(at(215), 0);
    }

    #[test]
    fn two_sources_add_up_without_clipping() {
        let mut m = Mixer::default();
        m.push(0, 0, &tone(20, 0.3));
        m.push(1, 0, &tone(10, 0.3));
        let (_, out) = m.take(20 * MS).unwrap();
        assert!((out[0] - 19660).abs() < 3 && (out[15 * 96] - 9830).abs() < 3);
        m.push(0, 20 * MS, &tone(10, 1.0));
        m.push(1, 20 * MS, &tone(10, 1.0));
        let (from, out) = m.take(30 * MS).unwrap();
        assert_eq!(from, 960);
        assert!(out.iter().all(|v| *v > 32000));
        assert!(m.take(30 * MS).is_none());
    }

    #[test]
    fn late_and_overlapping_packets_are_not_heard_twice() {
        let mut m = Mixer::default();
        m.push(0, 0, &tone(100, 0.5));
        m.take(100 * MS).unwrap();
        // Entirely in the past.
        m.push(0, 0, &tone(50, 0.5));
        let (_, out) = m.take(110 * MS).unwrap();
        assert!(out.iter().all(|v| *v == 0));
        // An hour without rounding away a frame.
        assert_eq!(frame_at(3600 * SECOND), 3600 * RATE);
    }
}
