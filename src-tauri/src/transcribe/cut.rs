//! A long recording in pieces of up to 20 seconds, cut at the quietest moment: each is recognised
//! by itself, so progress shows, dictation gets its turn, and every piece knows its time.

use crate::dictation::audio::{is_silent, OUT_RATE};

const SECOND: usize = OUT_RATE as usize;
/// A piece with context punctuates better; up to here one decode takes it whole
/// (`engine::stream::MAX_SPEECH`).
const MAX: usize = 20 * SECOND;
const MIN: usize = 8 * SECOND;
const FRAME: usize = SECOND / 50;
/// The quiet stretch that is looked for: 300 ms.
const PAUSE: usize = 15;

#[derive(Debug, PartialEq)]
pub struct Piece {
    pub samples: Vec<f32>,
    /// Where its sound begins and ends, without the quiet edges.
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Default)]
pub struct Cutter {
    /// What has been decoded and not taken yet; the caller appends here.
    pub buf: Vec<f32>,
    /// Samples taken before `buf`.
    taken: u64,
}

impl Cutter {
    /// How much of the file is behind.
    pub fn position_ms(&self) -> i64 {
        ms(self.taken)
    }

    pub fn full(&self) -> bool {
        self.buf.len() >= MAX
    }

    /// The next piece; `None` = it was silence, or there is nothing left. Call when [`full`](Self::full)
    /// or at the end of the file, until `buf` is empty.
    pub fn take(&mut self) -> Option<Piece> {
        let at = if self.full() { quietest(&self.buf[..MAX]) } else { self.buf.len() };
        let samples: Vec<f32> = self.buf.drain(..at).collect();
        let from = self.taken;
        self.taken += at as u64;
        if is_silent(&samples) {
            return None;
        }
        let loud: Vec<f32> = samples.chunks(FRAME).map(energy).collect();
        let floor = loud.iter().copied().fold(0.0, f32::max) * 0.002;
        let first = loud.iter().position(|e| *e > floor).unwrap_or(0);
        let last = loud.iter().rposition(|e| *e > floor).unwrap_or(0);
        let end = ((last + 1) * FRAME).min(samples.len());
        Some(Piece { start_ms: ms(from + (first * FRAME) as u64), end_ms: ms(from + end as u64), samples })
    }
}

fn ms(samples: u64) -> i64 {
    (samples * 1000 / SECOND as u64) as i64
}

fn energy(frame: &[f32]) -> f32 {
    frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32
}

/// The middle of the quietest pause after `MIN`; of equal ones the last, for a longer piece.
fn quietest(buf: &[f32]) -> usize {
    let loud: Vec<f32> = buf[MIN..].chunks_exact(FRAME).map(energy).collect();
    let (i, _) = loud
        .windows(PAUSE)
        .map(|w| w.iter().sum::<f32>())
        .enumerate()
        .fold((0, f32::MAX), |best, (i, e)| if e <= best.1 { (i, e) } else { best });
    MIN + (i + PAUSE / 2) * FRAME
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32) -> Vec<f32> {
        (0..(seconds * SECOND as f32) as usize).map(|i| (i as f32 * 0.3).sin() * 0.3).collect()
    }

    fn hush(seconds: f32) -> Vec<f32> {
        vec![0.0; (seconds * SECOND as f32) as usize]
    }

    #[test]
    fn cuts_in_the_pause_and_keeps_the_time() {
        let mut c = Cutter { buf: [hush(1.0), tone(11.0), hush(1.0), tone(12.0)].concat(), taken: 0 };
        assert!(c.full());
        let a = c.take().unwrap();
        assert_eq!((a.start_ms, a.end_ms), (1000, 12_000));
        assert!((12_000..13_000).contains(&c.position_ms()));
        let b = c.take().unwrap();
        assert_eq!((b.start_ms, b.end_ms), (13_000, 25_000));
        assert!(c.buf.is_empty());
        assert_eq!(a.samples.len() + b.samples.len(), 25 * SECOND, "nothing is lost");
    }

    #[test]
    fn speech_without_a_pause_is_cut_all_the_same() {
        let mut c = Cutter { buf: tone(60.0), taken: 0 };
        let mut n = 0;
        while !c.buf.is_empty() {
            let p = c.take().unwrap();
            assert!(p.samples.len() <= MAX);
            n += 1;
        }
        assert!((3..=8).contains(&n), "{n}");
        assert_eq!(c.position_ms(), 60_000);
    }

    #[test]
    fn silence_is_not_a_piece() {
        let mut c = Cutter { buf: hush(20.0), taken: 0 };
        assert_eq!(c.take(), None);
        assert!(c.position_ms() > 19_000, "and goes by in one long step");
    }
}
