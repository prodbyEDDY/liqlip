//! Cutting speech into segments and the "pseudo-stream" of the offline models.
//!
//! Voice activity splits the audio; a finished segment is decoded once and committed, the rest
//! (the tail) is decoded again and again as a guess, no more often than the model keeps up with.
//! Segments are long on purpose: a model punctuates and spells better with context, so a short
//! pause ends a segment only when the segment is long already. Nothing here knows the engine:
//! it takes a [`Gate`] and a [`Decode`], which the tests fake.

use std::time::{Duration, Instant};

pub const RATE: u64 = 16_000;
/// Silero works on 32 ms windows.
pub const WINDOW: usize = 512;

const fn ms(n: u64) -> u64 {
    n * RATE / 1000
}

/// The gate says "speech" this much after it began and "silence" this much after it ended
/// (`vad::MIN_SPEECH_S` + two windows of its own look-back, `vad::MIN_SILENCE_S`).
const ONSET: u64 = ms(200);
const RELEASE: u64 = ms(200);
/// Audio kept around the speech of a segment.
const PRE: u64 = ms(300);
const POST: u64 = ms(300);
/// The end of a recording keeps more: a last quiet word may be below the gate.
const TAIL_POST: u64 = ms(800);
/// Digital silence added on both sides: a word right at the edge of the input is often lost.
const EDGE: usize = ms(250) as usize;
/// The longest speech of one segment; with every padding it fits `ort_nemo::GPU_FRAMES` (24 s)
/// and the 30 s window of Whisper.
const MAX_SPEECH: u64 = ms(22_500);
/// The shortest new audio worth another guess.
const MIN_NEW: u64 = ms(400);
/// A model slower than this per guess only decodes finished segments.
const TOO_SLOW: Duration = Duration::from_millis(1200);
/// Past this per decode, shorter segments are committed: the rest must be quick to finish.
const SLOW: Duration = Duration::from_millis(500);

/// When a pause ends a segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pauses {
    /// The whole recording at once: only where nothing is lost for the model.
    Long,
    /// Live, a quick model: context matters more.
    Live,
    /// Live, a slow model.
    Eager,
}

pub trait Gate {
    /// Whether speech is going on after these [`WINDOW`] samples.
    fn speech(&mut self, window: &[f32]) -> bool;
}

pub trait Decode {
    fn decode(&mut self, samples: &[f32]) -> Result<String, String>;
    /// Sequence-to-sequence models invent text for silence: they never see audio without speech.
    fn invents_text(&self) -> bool;
}

/// Speech found by the gate and what is still not committed. Positions are absolute samples.
pub struct Track {
    buf: Vec<f32>,
    /// Position of `buf[0]`.
    base: u64,
    fed: u64,
    /// Finished stretches of speech, `[start, end)`.
    runs: Vec<(u64, u64)>,
    open: Option<u64>,
    any: bool,
}

impl Track {
    fn new() -> Track {
        Track { buf: Vec::new(), base: 0, fed: 0, runs: Vec::new(), open: None, any: false }
    }

    fn now(&self) -> u64 {
        self.base + self.buf.len() as u64
    }

    fn first(&self) -> Option<u64> {
        self.runs.first().map(|r| r.0).or(self.open)
    }

    fn slice(&self, from: u64, to: u64) -> &[f32] {
        let at = |p: u64| (p.max(self.base) - self.base).min(self.buf.len() as u64) as usize;
        &self.buf[at(from)..at(to).max(at(from))]
    }

    /// Runs the gate over the next whole window; `false` = not enough audio.
    fn step(&mut self, gate: &mut dyn Gate) -> bool {
        if self.now() < self.fed + WINDOW as u64 {
            return false;
        }
        let speech = gate.speech(self.slice(self.fed, self.fed + WINDOW as u64));
        self.fed += WINDOW as u64;
        match (speech, self.open) {
            (true, None) => {
                let floor = self.runs.last().map_or(self.base, |r| r.1);
                self.open = Some(self.fed.saturating_sub(ONSET).max(floor));
                self.any = true;
            }
            (false, Some(start)) => {
                self.runs.push((start, self.fed.saturating_sub(RELEASE).max(start + 1)));
                self.open = None;
            }
            _ => {}
        }
        true
    }

    /// Where the current segment ends, when it does.
    fn cut(&self, pauses: Pauses) -> Option<u64> {
        let first = self.first()?;
        if let (None, Some(last)) = (self.open, self.runs.last()) {
            let (silence, speech) = (self.fed.saturating_sub(last.1), last.1 - first);
            let long = |s: u64, after: u64| silence >= ms(s) && speech >= ms(after);
            let done = match pauses {
                Pauses::Long => long(3000, 0),
                Pauses::Live => long(2000, 0) || long(1000, 5000) || long(500, 12_000),
                Pauses::Eager => long(1000, 0) || long(600, 5000),
            };
            if done {
                return Some(last.1 + (silence / 2).min(POST));
            }
        }
        if self.fed.saturating_sub(first) < MAX_SPEECH {
            return None;
        }
        // Too long: the widest pause of the later part, or the quietest moment near the end.
        let starts = self.runs.iter().skip(1).map(|r| r.0).chain(self.open.filter(|_| !self.runs.is_empty()));
        let pause = self
            .runs
            .iter()
            .zip(starts)
            .filter(|(a, b)| *b > a.1 && a.1 > first + MAX_SPEECH * 2 / 5)
            .max_by_key(|(a, b)| b - a.1)
            .map(|(a, b)| (a.1 + b) / 2);
        Some(pause.unwrap_or_else(|| {
            let from = first + MAX_SPEECH - ms(3000);
            let step = ms(20) as usize;
            let quiet = self
                .slice(from, first + MAX_SPEECH)
                .chunks_exact(step)
                .map(|c| c.iter().map(|x| x * x).sum::<f32>())
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(i, _)| i);
            from + (quiet * step + step / 2) as u64
        }))
    }

    /// Takes the audio of the segment that ends at `cut`.
    fn take(&mut self, cut: u64) -> Segment {
        let first = self.first().unwrap_or(self.base).min(cut);
        let last = self.runs.iter().rev().find(|r| r.1 <= cut).map_or(cut, |r| r.1);
        let audio = self.slice(first.saturating_sub(PRE), cut).to_vec();
        self.buf.drain(..((cut - self.base) as usize).min(self.buf.len()));
        self.base = cut;
        self.runs.retain_mut(|r| {
            r.0 = r.0.max(cut);
            r.1 > cut
        });
        self.open = self.open.map(|s| s.max(cut));
        Segment { first, last, next: self.first(), audio }
    }
}

struct Segment {
    first: u64,
    /// The end of its last stretch of speech.
    last: u64,
    /// Where the speech after it begins, when it has.
    next: Option<u64>,
    audio: Vec<f32>,
}

/// The last guess: which speech it covers.
struct Tail {
    first: u64,
    until: u64,
    text: String,
}

impl Tail {
    /// Nothing was said since this guess (100 ms of the silence after the speech was heard).
    fn covers(&self, first: u64, last: u64) -> bool {
        self.first == first && last + ms(100) <= self.until
    }
}

pub struct Segmented {
    live: bool,
    track: Track,
    queue: std::collections::VecDeque<Segment>,
    committed: String,
    tail: Option<Tail>,
    /// How long the last guess took and when it ended.
    pace: Option<(Duration, Instant)>,
}

impl Segmented {
    pub fn new(live: bool) -> Segmented {
        Segmented {
            live,
            track: Track::new(),
            queue: Default::default(),
            committed: String::new(),
            tail: None,
            pace: None,
        }
    }

    pub fn push(&mut self, samples: &[f32], gate: &mut dyn Gate) {
        self.track.buf.extend_from_slice(samples);
        let pauses = match self.pace {
            _ if !self.live => Pauses::Long,
            Some((took, _)) if took > SLOW => Pauses::Eager,
            _ => Pauses::Live,
        };
        while self.track.step(gate) {
            while let Some(cut) = self.track.cut(pauses) {
                let segment = self.track.take(cut);
                self.queue.push_back(segment);
            }
        }
    }

    /// Does at most one decode; `Ok(true)` when the text changed.
    pub fn step(&mut self, model: &mut dyn Decode) -> Result<bool, String> {
        if let Some(s) = self.queue.pop_front() {
            self.commit(s, model)?;
            return Ok(true);
        }
        if !self.live || !self.guess_due() {
            return Ok(false);
        }
        let Some(first) = self.track.first() else { return Ok(false) };
        let until = self.track.now();
        let started = Instant::now();
        let text = model.decode(&edged(self.track.slice(first.saturating_sub(PRE), until)))?;
        self.pace = Some((started.elapsed(), Instant::now()));
        let changed = self.tail.as_ref().is_none_or(|t| t.text != text);
        self.tail = Some(Tail { first, until, text });
        Ok(changed)
    }

    fn guess_due(&self) -> bool {
        let Some(first) = self.track.first() else { return false };
        let paused = self.track.open.is_none();
        let last = self.track.runs.last().map_or(first, |r| r.1);
        if let Some(t) = self.tail.as_ref().filter(|t| t.first == first) {
            // A pause: guess at once, so that releasing the key now finds the text ready.
            let new = if paused { 1 } else { MIN_NEW };
            if (paused && t.covers(first, last)) || self.track.now() < t.until + new {
                return false;
            }
        }
        match self.pace {
            Some((took, _)) if took > TOO_SLOW => false,
            // Half of the time at most goes into guesses.
            Some((took, ended)) => paused || ended.elapsed() >= took,
            None => true,
        }
    }

    fn commit(&mut self, s: Segment, model: &mut dyn Decode) -> Result<(), String> {
        let text = match self.tail.take() {
            // …and holds nothing of the next segment, which would be written twice.
            Some(t) if t.covers(s.first, s.last) && s.next.is_none_or(|n| t.until <= n) => t.text,
            _ => {
                let started = Instant::now();
                let text = model.decode(&edged(&s.audio))?;
                self.pace = Some((started.elapsed(), Instant::now()));
                text
            }
        };
        append(&mut self.committed, &text);
        Ok(())
    }

    pub fn committed(&self) -> &str {
        &self.committed
    }

    pub fn tentative(&self) -> &str {
        self.tail.as_ref().map_or("", |t| &t.text)
    }

    /// Decodes what is left. `stop` is asked between segments.
    pub fn finish(&mut self, model: &mut dyn Decode, stop: &dyn Fn() -> bool) -> Result<String, String> {
        while let Some(s) = self.queue.pop_front() {
            if stop() {
                return Ok(String::new());
            }
            self.commit(s, model)?;
        }
        let now = self.track.now();
        if let Some(first) = self.track.first() {
            let end = match (self.track.open, self.track.runs.last()) {
                (None, Some(r)) => (r.1 + TAIL_POST).min(now),
                _ => now,
            };
            let last = if self.track.open.is_some() { now } else { self.track.runs.last().map_or(now, |r| r.1) };
            let segment = Segment { first, last, next: None, audio: self.track.slice(first.saturating_sub(PRE), end).to_vec() };
            self.commit(segment, model)?;
        } else if !self.track.any && !model.invents_text() {
            // The gate heard nothing, but a whisper or a bad microphone may be below it: these
            // models return nothing for real silence, so asking them is safe.
            for part in self.track.buf.chunks(MAX_SPEECH as usize) {
                if stop() {
                    return Ok(String::new());
                }
                if part.iter().any(|x| x.abs() > 1e-3) {
                    append(&mut self.committed, &model.decode(&edged(part))?);
                }
            }
        }
        Ok(self.committed.clone())
    }
}

fn edged(audio: &[f32]) -> Vec<f32> {
    let mut v = vec![0.0; EDGE];
    v.extend_from_slice(audio);
    v.resize(v.len() + EDGE, 0.0);
    v
}

/// Joins two recognised pieces: a space, except between scripts written without one.
pub fn append(text: &mut String, piece: &str) {
    let piece = piece.trim();
    if piece.is_empty() {
        return;
    }
    let dense = |c: Option<char>| {
        c.is_some_and(|c| matches!(c as u32, 0x3000..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
    };
    if !text.is_empty() && !(dense(text.chars().last()) && dense(piece.chars().next())) {
        text.push(' ');
    }
    text.push_str(piece);
}

/// Speech by loudness: stands in for the VAD when its model is missing.
pub struct Loudness {
    quiet: u32,
}

impl Loudness {
    pub fn new() -> Loudness {
        Loudness { quiet: u32::MAX }
    }
}

impl Gate for Loudness {
    fn speech(&mut self, window: &[f32]) -> bool {
        let rms = (window.iter().map(|x| x * x).sum::<f32>() / window.len() as f32).sqrt();
        self.quiet = if rms > 0.008 { 0 } else { self.quiet.saturating_add(1) };
        u64::from(self.quiet) * (WINDOW as u64) < RELEASE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Recognises" audio as the list of the sample values that encode word numbers.
    struct Words {
        invents: bool,
        calls: usize,
        longest: usize,
    }

    impl Decode for Words {
        fn decode(&mut self, samples: &[f32]) -> Result<String, String> {
            self.calls += 1;
            self.longest = self.longest.max(samples.len());
            let mut out: Vec<i32> = Vec::new();
            for s in samples {
                let id = (s.abs() * 1000.0).round() as i32;
                if id >= 100 && out.last() != Some(&id) {
                    out.push(id);
                }
            }
            Ok(out.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" "))
        }
        fn invents_text(&self) -> bool {
            self.invents
        }
    }

    fn words() -> Words {
        Words { invents: false, calls: 0, longest: 0 }
    }

    /// Word `id` lasts 300 ms, then 60 ms of quiet; `pause` more after every listed word.
    fn speech(ids: std::ops::Range<i32>, pauses: &[(i32, u64)]) -> Vec<f32> {
        let mut v = vec![0.0; ms(500) as usize];
        for id in ids {
            v.resize(v.len() + ms(300) as usize, id as f32 / 1000.0);
            let extra = pauses.iter().find(|p| p.0 == id).map_or(0, |p| p.1);
            v.resize(v.len() + ms(60 + extra) as usize, 0.0);
        }
        v
    }

    fn list(ids: std::ops::Range<i32>) -> String {
        ids.map(|i| i.to_string()).collect::<Vec<_>>().join(" ")
    }

    fn run(audio: &[f32], live: bool, model: &mut Words) -> (String, Vec<String>) {
        let mut s = Segmented::new(live);
        let mut gate = Loudness::new();
        let mut commits = Vec::new();
        for chunk in audio.chunks(1600) {
            s.push(chunk, &mut gate);
            // Guess at every chance, however long the last one took on this machine.
            s.pace = None;
            while s.step(model).unwrap() {
                assert!(s.committed().starts_with(commits.last().map_or("", |c: &String| c)), "committed only grows");
                commits.push(s.committed().to_string());
            }
        }
        (s.finish(model, &|| false).unwrap(), commits)
    }

    #[test]
    fn no_word_is_lost_or_doubled_at_the_seams() {
        // 160 words, about a minute without a single real pause, then with pauses of all sizes.
        for pauses in [vec![], vec![(110, 700), (140, 1200), (150, 2500), (151, 300), (200, 900), (230, 4000)]] {
            let audio = speech(100..260, &pauses);
            for live in [false, true] {
                let mut m = words();
                let (text, _) = run(&audio, live, &mut m);
                // A cut inside a word of an unbroken stretch may show its number twice; the
                // quiet gaps between the words must attract every cut instead.
                assert_eq!(text, list(100..260), "live={live} pauses={pauses:?}");
                assert!(m.longest as u64 <= ms(24_000), "a segment of {} samples", m.longest);
            }
        }
    }

    #[test]
    fn pauses_commit_and_the_ready_guess_is_reused() {
        let audio = speech(100..120, &[(119, 1500)]);
        let mut m = words();
        let mut s = Segmented::new(true);
        let mut gate = Loudness::new();
        for chunk in audio.chunks(1600) {
            s.push(chunk, &mut gate);
            while s.step(&mut m).unwrap() {}
        }
        assert_eq!(s.committed(), list(100..120), "a pause of 1.5 s after 7 s of speech commits");
        let calls = m.calls;
        assert_eq!(s.finish(&mut m, &|| false).unwrap(), list(100..120));
        assert_eq!(m.calls, calls, "nothing left to decode");
    }

    #[test]
    fn silence_gives_nothing() {
        let quiet = vec![0.004; ms(4000) as usize];
        let mut seq2seq = Words { invents: true, ..words() };
        assert_eq!(run(&quiet, true, &mut seq2seq).0, "");
        assert_eq!(seq2seq.calls, 0, "Whisper never sees silence");
        let mut ctc = words();
        run(&quiet, true, &mut ctc);
        assert_eq!(ctc.calls, 1, "a transducer is asked once, in case the gate is wrong");
        assert_eq!(run(&[], true, &mut words()).0, "");
    }

    #[test]
    fn slow_models_do_not_guess() {
        let mut s = Segmented::new(true);
        let mut gate = Loudness::new();
        s.pace = Some((Duration::from_secs(3), Instant::now() - Duration::from_secs(60)));
        let mut m = words();
        s.push(&speech(100..110, &[]), &mut gate);
        assert!(!s.step(&mut m).unwrap());
        assert_eq!(s.finish(&mut m, &|| false).unwrap(), list(100..110));
        assert_eq!(m.calls, 1);
    }

    #[test]
    fn pieces_join_by_script() {
        let mut t = String::new();
        for p in ["Привет.", " мир ", "", "你好", "世界"] {
            append(&mut t, p);
        }
        assert_eq!(t, "Привет. мир 你好世界");
    }
}
