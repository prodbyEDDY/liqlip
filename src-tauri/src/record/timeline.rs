//! Time of a recording. Pictures and sound carry the time of the performance counter in 100 ns
//! units (`SystemRelativeTime`, WASAPI's `pu64QPCPosition`); [`Timeline`] turns it into the time
//! inside the film, [`Pacer`] decides which picture stands on which of its 60 places a second.

use std::ops::Range;

/// 100 ns units in a second.
pub const SECOND: i64 = 10_000_000;
pub const FPS: i64 = 60;

#[derive(Debug, Clone)]
pub struct Timeline {
    start: i64,
    /// Pauses so far, oldest first; the last one may still go on.
    pauses: Vec<(i64, Option<i64>)>,
}

impl Timeline {
    pub fn new(start: i64) -> Timeline {
        Timeline { start, pauses: Vec::new() }
    }

    pub fn paused(&self) -> bool {
        self.pauses.last().is_some_and(|p| p.1.is_none())
    }

    pub fn pause(&mut self, at: i64) {
        if !self.paused() {
            self.pauses.push((at, None));
        }
    }

    pub fn resume(&mut self, at: i64) {
        if let Some((from, end @ None)) = self.pauses.last_mut() {
            *end = Some(at.max(*from));
        }
    }

    /// The moment `t` inside the film; `None` before the start and inside a pause.
    pub fn media(&self, t: i64) -> Option<i64> {
        if t < self.start {
            return None;
        }
        let mut skipped = 0;
        for &(from, end) in &self.pauses {
            match end {
                _ if t < from => break,
                Some(end) if t >= end => skipped += end - from,
                _ => return None,
            }
        }
        Some(t - self.start - skipped)
    }

    /// Recorded by the moment `now`: stands still in a pause.
    pub fn elapsed(&self, now: i64) -> i64 {
        let now = if self.paused() { self.pauses.last().map_or(now, |p| p.0) } else { now };
        let skipped: i64 = self.pauses.iter().filter_map(|&(from, end)| end.map(|e| e - from)).sum();
        (now - self.start - skipped).max(0)
    }
}

/// Every place of the film gets a picture (constant 60 a second): a new one when there is one,
/// the previous one again otherwise. The thresholds are apart on purpose: a screen of 60 Hz whose
/// pictures arrive right between two places would otherwise lose and double them all the time,
/// which is seen as stutter; so it happens once and the pictures then keep their places.
#[derive(Debug, Default)]
pub struct Pacer {
    next: u64,
}

const EARLY: f64 = 0.25;
const LATE: f64 = 1.25;
/// Without a new picture: how long one is still waited for (it comes some time after its moment).
const WAIT: f64 = 2.5;
/// The encoder is this far behind: skip ahead instead of adding to its work.
const BEHIND: f64 = 30.0;

/// The place in the film as a fraction.
fn place(media: i64) -> f64 {
    media as f64 * FPS as f64 / SECOND as f64
}

/// Start of place `n`, 100 ns units; whole numbers, so nothing adds up over an hour.
pub fn slot_time(n: u64) -> i64 {
    n as i64 * SECOND / FPS
}

impl Pacer {
    pub fn next(&self) -> u64 {
        self.next
    }

    fn repeat_until(&mut self, x: f64, limit: f64) -> Range<u64> {
        if x > self.next as f64 + BEHIND {
            self.next = x as u64;
        }
        let from = self.next;
        while x >= self.next as f64 + limit {
            self.next += 1;
        }
        from..self.next
    }

    /// A picture of the moment `media` came: the places that go to the previous one first.
    pub fn before(&mut self, media: i64) -> Range<u64> {
        self.repeat_until(place(media), LATE)
    }

    /// Then its own place; `None`: too early, it waits to be the previous one.
    pub fn take(&mut self, media: i64) -> Option<u64> {
        (place(media) >= self.next as f64 - EARLY).then(|| {
            self.next += 1;
            self.next - 1
        })
    }

    /// Nothing new by the moment `media`.
    pub fn idle(&mut self, media: i64) -> Range<u64> {
        self.repeat_until(place(media), WAIT)
    }

    /// The end of the film. Nothing is skipped here: its last places would stay without a picture.
    pub fn finish(&mut self, media: i64) -> Range<u64> {
        let from = self.next;
        self.next = from.max(place(media) as u64);
        from..self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = SECOND / 1000;

    #[test]
    fn pauses_are_cut_out() {
        let mut t = Timeline::new(1000 * MS);
        assert_eq!(t.media(999 * MS), None);
        assert_eq!(t.media(1500 * MS), Some(500 * MS));
        t.pause(2000 * MS);
        t.pause(2100 * MS);
        assert!(t.paused());
        assert_eq!((t.media(2500 * MS), t.elapsed(2500 * MS)), (None, 1000 * MS));
        // A sound packet of before the pause that is read after it.
        assert_eq!(t.media(1900 * MS), Some(900 * MS));
        t.resume(5000 * MS);
        t.resume(6000 * MS);
        assert_eq!(t.media(5000 * MS), Some(1000 * MS));
        assert_eq!(t.elapsed(5250 * MS), 1250 * MS);
        assert_eq!(t.media(3000 * MS), None);
    }

    /// Pictures at the moments `at` → (place, which picture) of the film.
    fn film(at: impl Iterator<Item = f64>) -> Vec<(u64, usize)> {
        let mut p = Pacer::default();
        let mut out = Vec::new();
        for (i, x) in at.enumerate() {
            let media = (x * SECOND as f64 / FPS as f64) as i64;
            out.extend(p.before(media).map(|n| (n, i.saturating_sub(1))));
            out.extend(p.take(media).map(|n| (n, i)));
        }
        out
    }

    fn doubled(film: &[(u64, usize)]) -> usize {
        film.windows(2).filter(|w| w[0].1 == w[1].1).count()
    }

    fn lost(film: &[(u64, usize)]) -> usize {
        film.windows(2).filter(|w| w[1].1 > w[0].1 + 1).count()
    }

    #[test]
    fn every_place_has_one_picture() {
        for (rate, phase) in [(1.0, 0.0), (1.0, 0.5), (144.0 / 60.0, 0.1), (30.0 / 60.0, 0.0), (75.0 / 60.0, 0.3)] {
            let f = film((0..600).map(|i| i as f64 / rate + phase));
            assert!(f.iter().enumerate().all(|(i, s)| s.0 == i as u64), "{rate}");
        }
    }

    #[test]
    fn a_60_hz_screen_is_not_doubled_or_lost_whatever_its_phase() {
        for phase in 0..20 {
            // ±0.15 of a place of jitter.
            let jitter = |i: usize| ((i * 7919) % 31) as f64 / 100.0 - 0.15;
            let f = film((0..3000).map(|i| i as f64 + phase as f64 / 20.0 + jitter(i)));
            assert!(doubled(&f) + lost(&f) <= 1, "phase {phase}: {} doubled, {} lost", doubled(&f), lost(&f));
        }
        // 59.94 Hz: one picture in a thousand has to stand twice.
        let f = film((0..6000).map(|i| i as f64 * 1.001));
        assert!((4..=8).contains(&doubled(&f)), "{}", doubled(&f));
        assert_eq!(lost(&f), 0);
    }

    #[test]
    fn a_still_screen_repeats_and_a_slow_encoder_skips() {
        let mut p = Pacer::default();
        assert_eq!(p.take(0), Some(0));
        assert_eq!(p.idle(slot_time(3)), 1..1);
        assert_eq!(p.idle(slot_time(10) + 1), 1..8);
        assert_eq!(p.idle(SECOND * 5), 300..300);
        assert_eq!(p.finish(SECOND * 6), 300..360);
        assert_eq!(slot_time(216_000), 3600 * SECOND);
    }
}
