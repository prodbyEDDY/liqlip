//! What was dictated just before, for the Claude step: people press the key, say a phrase, read it,
//! press again and go on. Memory only; the texts never reach the disk or the log.
//!
//! Not everything recent is context. A dictation counts while the thread is unbroken: the same
//! window, and no pause longer than [`PAUSE`] between the end of one and the next key press. Another
//! window neither gets the thread nor breaks it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_secs(60);
const KEEP: usize = 8;
/// Of one thread: enough to see what it is about, cheap and quick to send.
const MAX_TEXTS: usize = 4;
const MAX_CHARS: usize = 1_500;

struct Item {
    window: isize,
    text: String,
    pressed: Instant,
    ended: Instant,
}

#[derive(Default)]
pub struct Recent(VecDeque<Item>);

impl Recent {
    pub fn add(&mut self, window: isize, text: &str, pressed: Instant, ended: Instant) {
        if window == 0 || text.trim().is_empty() {
            return;
        }
        self.0.push_back(Item { window, text: text.trim().to_string(), pressed, ended });
        while self.0.len() > KEEP {
            self.0.pop_front();
        }
    }

    /// The thread that a dictation started at `pressed` in `window` goes on with, oldest first.
    pub fn before(&self, window: isize, pressed: Instant) -> Vec<String> {
        let (mut out, mut next, mut room) = (Vec::new(), pressed, MAX_CHARS);
        for item in self.0.iter().rev().filter(|i| i.window == window) {
            if out.len() == MAX_TEXTS || room == 0 || next.saturating_duration_since(item.ended) > PAUSE {
                break;
            }
            let text = tail(&item.text, room);
            room = room.saturating_sub(text.chars().count());
            out.push(text);
            next = item.pressed;
        }
        out.reverse();
        out
    }
}

/// The end of a long text is what the next one goes on with; cut at a word.
fn tail(text: &str, max: usize) -> String {
    let skip = text.chars().count().saturating_sub(max);
    if skip == 0 {
        return text.to_string();
    }
    let cut: String = text.chars().skip(skip).collect();
    format!("…{}", cut.split_once(char::is_whitespace).map_or(cut.as_str(), |(_, rest)| rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, s: u64) -> Instant {
        start + Duration::from_secs(s)
    }

    #[test]
    fn a_thread_is_one_window_without_long_pauses() {
        let t = Instant::now();
        let mut r = Recent::default();
        r.add(1, "давняя", at(t, 0), at(t, 5));
        r.add(1, "первая", at(t, 100), at(t, 110));
        r.add(2, "другое окно", at(t, 115), at(t, 120));
        r.add(1, " вторая ", at(t, 150), at(t, 160));
        assert_eq!(r.before(1, at(t, 200)), ["первая", "вторая"]);
        assert_eq!(r.before(2, at(t, 170)), ["другое окно"]);
        assert!(r.before(1, at(t, 221)).is_empty(), "the pause was too long");
        assert!(r.before(3, at(t, 161)).is_empty());
        // Pressed while the previous text was still on its way.
        assert_eq!(r.before(1, at(t, 155)).len(), 2);
    }

    #[test]
    fn only_the_near_end_of_a_long_thread_is_used() {
        let t = Instant::now();
        let mut r = Recent::default();
        for i in 0..10 {
            r.add(1, &format!("фраза {i}"), at(t, i * 10), at(t, i * 10 + 5));
        }
        assert_eq!(r.before(1, at(t, 100)), ["фраза 6", "фраза 7", "фраза 8", "фраза 9"]);
        r.add(1, &"слово ".repeat(1000), at(t, 101), at(t, 150));
        let ctx = r.before(1, at(t, 160));
        assert_eq!(ctx.len(), 1);
        assert!(ctx[0].starts_with("…слово ") && ctx[0].chars().count() <= MAX_CHARS + 1);
        r.add(1, "  ", at(t, 161), at(t, 162));
        r.add(0, "нигде", at(t, 161), at(t, 162));
        assert_eq!(r.before(1, at(t, 163)).len(), 1);
    }
}
