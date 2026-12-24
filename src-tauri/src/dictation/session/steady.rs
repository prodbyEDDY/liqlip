//! Calm live text. A light streaming model tries several readings of the word being spoken, many
//! times a second ("на шесть", "на", "на час", "на", "на четверг"). Shown as they come, the last
//! word would flicker. Here a new word is shown once it is confirmed — heard twice, or not
//! contradicted for a moment — and a shown word stays until another one is confirmed in its place
//! or it has really gone. Only what is *shown*: the text that gets inserted never passes here.

use super::super::engine::StreamUpdate;
use std::time::{Duration, Instant};

/// A word nobody contradicted for this long is shown.
const CONFIRM: Duration = Duration::from_millis(200);
/// A guess may lose its tail for this long without the screen losing it.
const LINGER: Duration = Duration::from_millis(450);

struct Guess {
    text: String,
    first: Instant,
    last: Instant,
    seen: u32,
}

#[derive(Default)]
pub struct Steady {
    raw: StreamUpdate,
    guesses: Vec<Guess>,
    shown: Vec<String>,
    /// The guess is a new word after the final text; remembered while the guess is empty.
    space: bool,
}

impl Steady {
    /// Call often, also when nothing changed: time confirms words too.
    pub fn step(&mut self, update: &StreamUpdate, now: Instant) -> StreamUpdate {
        let changed = *update != self.raw;
        let words: Vec<&str> = update.tentative.split_whitespace().collect();
        if update.committed != self.raw.committed {
            // The phrase became final: what follows it starts afresh, as it is.
            self.guesses.clear();
            self.shown = words.iter().map(|w| w.to_string()).collect();
            self.hear(&words, now, true);
        } else {
            self.hear(&words, now, changed);
            self.settle(now);
        }
        self.raw = update.clone();
        let mut tentative = self.shown.join(" ");
        if !update.tentative.is_empty() {
            self.space = update.tentative.starts_with(' ');
        }
        if self.space && !tentative.is_empty() {
            tentative.insert(0, ' ');
        }
        StreamUpdate { committed: update.committed.clone(), tentative }
    }

    fn hear(&mut self, words: &[&str], now: Instant, changed: bool) {
        for (i, w) in words.iter().enumerate() {
            match self.guesses.get_mut(i) {
                Some(g) if same(&g.text, w) => {
                    // The last word's comma or missing ending comes and goes: take the spelling
                    // once the next word is there, or when the word only got longer.
                    if i + 1 < words.len() || w.starts_with(g.text.as_str()) {
                        g.text = w.to_string();
                    }
                    g.last = now;
                    g.seen += u32::from(changed);
                }
                _ => {
                    self.guesses.truncate(i);
                    self.guesses.push(Guess { text: w.to_string(), first: now, last: now, seen: 1 });
                }
            }
        }
        let gone = |g: &Guess| now.duration_since(g.last) > LINGER;
        while self.guesses.len() > words.len() && self.guesses.last().is_some_and(gone) {
            self.guesses.pop();
        }
    }

    fn settle(&mut self, now: Instant) {
        let sure = |g: &Guess| g.seen >= 2 || now.duration_since(g.first) >= CONFIRM;
        let n = self.guesses.iter().take_while(|g| sure(g)).count();
        let mut next: Vec<String> = self.guesses[..n].iter().map(|g| g.text.clone()).collect();
        if n < self.guesses.len() {
            // Something else may be coming here: until it is sure, the old words stay.
            next.extend(self.shown.iter().skip(n).cloned());
        }
        self.shown = next;
    }
}

/// The same word, give or take case, punctuation and an ending still being spoken.
fn same(a: &str, b: &str) -> bool {
    let key = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() };
    let (a, b) = (key(a), key(b));
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    a == b || (short.chars().count() >= 3 && long.starts_with(short.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (ms, tentative) → every distinct text that reached the screen.
    fn play(trace: &[(u64, &str)]) -> Vec<String> {
        let (mut s, start) = (Steady::default(), Instant::now());
        let mut out: Vec<String> = Vec::new();
        let end = trace.last().unwrap().0 + 1000;
        for ms in (0..end).step_by(40) {
            let t = trace.iter().rev().find(|(at, _)| *at <= ms).map_or("", |(_, t)| t);
            let u = StreamUpdate { committed: String::new(), tentative: t.into() };
            let shown = s.step(&u, start + Duration::from_millis(ms)).tentative;
            if out.last() != Some(&shown) {
                out.push(shown);
            }
        }
        out
    }

    /// A real trace of TinyASR: nothing but words that stay may be shown.
    #[test]
    fn readings_of_an_unfinished_word_do_not_flicker() {
        let shown = play(&[
            (0, "встречу"), (160, "встречу на"), (240, "встречу на шесть"), (330, "встречу на"), (400, "встречу на час"),
            (490, "встречу на"), (560, "встречу на 14:30"), (650, "встречу на"), (720, "встречу на четверть"),
            (810, "встречу на"), (880, "встречу на четверг"),
        ]);
        assert_eq!(shown, ["", "встречу", "встречу на", "встречу на четверг"]);
    }

    #[test]
    fn a_confirmed_correction_replaces_the_word_at_once() {
        let shown = play(&[(0, "давай перенести"), (400, "давай перенесём"), (480, "давай перенесём встречу")]);
        assert_eq!(shown, ["", "давай перенести", "давай перенесём", "давай перенесём встречу"]);
    }

    #[test]
    fn a_word_that_really_went_away_goes() {
        assert_eq!(play(&[(0, "ну"), (400, "ну вот"), (800, "ну")]), ["", "ну", "ну вот", "ну"]);
    }

    #[test]
    fn a_final_phrase_is_shown_without_delay() {
        let (mut s, t) = (Steady::default(), Instant::now());
        s.step(&StreamUpdate { committed: String::new(), tentative: "привет".into() }, t);
        let u = StreamUpdate { committed: "Привет.".into(), tentative: " как".into() };
        assert_eq!(s.step(&u, t + Duration::from_millis(40)), u);
    }

    #[test]
    fn a_word_that_lingers_keeps_its_space() {
        let (mut s, t) = (Steady::default(), Instant::now());
        let u = |tentative: &str| StreamUpdate { committed: "Привет.".into(), tentative: tentative.into() };
        s.step(&u(" как"), t);
        assert_eq!(s.step(&u(""), t + Duration::from_millis(80)).tentative, " как");
    }

    #[test]
    fn text_without_spaces_grows_in_place() {
        assert_eq!(play(&[(0, "今天天"), (300, "今天天气"), (600, "今天天气很好")]).last().unwrap(), "今天天气很好");
    }
}
