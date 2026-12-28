//! A transcript as text, with times, as subtitles: the same rules as
//! `src/windows/settings/transcribe/text.ts`, which does it for the page. Both are tested on
//! `tests/fixtures/transcript.json`.

use crate::model::TranscriptSegment;

/// 65000 → "1:05", an hour and more → "1:01:05".
pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m}:{sec:02}") }
}

/// A pause this long begins a paragraph…
const PAUSE_MS: i64 = 1500;
/// …and so does the end of a sentence in one that is long already.
const LONG: usize = 600;

fn is_stop(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？')
}

fn is_closer(c: char) -> bool {
    matches!(c, '"' | '»' | '”' | ')')
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(is_closer).ends_with(is_stop)
}

/// Written without spaces between words.
fn is_tight(text: &str) -> bool {
    text.ends_with(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '。' | '、'))
}

/// Paragraphs with an empty line between them.
pub fn plain(segments: &[TranscriptSegment]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut end = 0;
    for s in segments {
        match out.last_mut() {
            Some(last) if !(ends_sentence(last) && (s.start_ms - end >= PAUSE_MS || last.chars().count() >= LONG)) => {
                if !is_tight(last) {
                    last.push(' ');
                }
                last.push_str(&s.text);
            }
            _ => out.push(s.text.clone()),
        }
        end = s.end_ms;
    }
    out.join("\n\n")
}

/// "[1:05] text", a line for each piece of speech.
pub fn timed(segments: &[TranscriptSegment]) -> String {
    let lines: Vec<String> = segments.iter().map(|s| format!("[{}] {}", clock(s.start_ms), s.text)).collect();
    lines.join("\n")
}

/// Two lines of 42 characters: what fits under a picture and can be read in time.
const LINE: usize = 42;
const CUE: usize = LINE * 2;

/// The best place to break `text` at or before `max`: a sentence, a comma, a space, anywhere.
fn break_at(text: &[char], max: usize) -> usize {
    if text.len() <= max {
        return text.len();
    }
    let window = &text[..=max];
    let comma = |c: char| matches!(c, ',' | ';' | ':' | '，' | '、');
    let marks: [(&dyn Fn(char) -> bool, bool); 3] = [(&is_stop, true), (&comma, false), (&char::is_whitespace, false)];
    for (n, (mark, closers)) in marks.into_iter().enumerate() {
        let (mut best, mut i) = (0, 0);
        while i < window.len() {
            if !mark(window[i]) {
                i += 1;
                continue;
            }
            i += 1;
            while closers && i < window.len() && is_closer(window[i]) {
                i += 1;
            }
            if n < 2 && i < window.len() && window[i].is_whitespace() {
                i += 1;
            }
            if i * 3 >= max {
                best = i;
            }
        }
        if best > 0 {
            return best;
        }
    }
    max
}

fn trimmed(text: &[char]) -> String {
    text.iter().collect::<String>().trim().to_string()
}

fn pieces(text: &str) -> Vec<Vec<char>> {
    let mut rest: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    let mut out = Vec::new();
    while !rest.is_empty() {
        let at = break_at(&rest, CUE);
        out.push(trimmed(&rest[..at]).chars().collect());
        rest = trimmed(&rest[at..]).chars().collect();
    }
    out
}

fn stamp(ms: f64) -> String {
    let n = ms.max(0.0).round() as i64;
    format!("{:02}:{:02}:{:02},{:03}", n / 3_600_000, n / 60_000 % 60, n / 1000 % 60, n % 1000)
}

/// SubRip. The time inside a piece of speech is shared out by the length of the text.
pub fn subtitles(segments: &[TranscriptSegment]) -> String {
    let mut cues = Vec::new();
    for s in segments {
        let parts = pieces(&s.text);
        let total: usize = parts.iter().map(Vec::len).sum();
        let mut from = s.start_ms as f64;
        for p in parts {
            let to = from + (s.end_ms - s.start_ms) as f64 * p.len() as f64 / total as f64;
            let first = if p.len() > LINE { break_at(&p, LINE.max(p.len().div_ceil(2))) } else { p.len() };
            let lines = [trimmed(&p[..first]), trimmed(&p[first..])].into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
            cues.push(format!("{}\n{} --> {}\n{lines}\n", cues.len() + 1, stamp(from), stamp(to)));
            from = to;
        }
    }
    cues.join("\n")
}

/// Cut into parts of at most `max` bytes, between lines where there are any.
pub fn parts(text: &str, max: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while rest.len() > max {
        let limit = (0..=max).rev().find(|i| rest.is_char_boundary(*i)).unwrap_or(max);
        let head = &rest[..limit];
        let at = ["\n\n", "\n", " "].iter().find_map(|m| head.rfind(m).filter(|i| *i > max / 2)).unwrap_or(limit);
        out.push(rest[..at].trim_end());
        rest = rest[at..].trim_start();
    }
    out.push(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Sample {
        segments: Vec<TranscriptSegment>,
        plain: String,
        timed: String,
        srt: String,
    }

    /// `tests/transcribeText.test.mjs` reads the same file.
    #[test]
    fn the_page_and_the_agents_get_the_same_text() {
        let samples: Vec<Sample> = serde_json::from_str(include_str!("../../../tests/fixtures/transcript.json")).unwrap();
        assert!(samples.len() >= 4);
        for s in samples {
            assert_eq!(plain(&s.segments), s.plain);
            assert_eq!(timed(&s.segments), s.timed);
            assert_eq!(subtitles(&s.segments), s.srt);
        }
    }

    #[test]
    fn a_long_text_comes_in_parts() {
        assert_eq!(parts("short", 100), ["short"]);
        assert_eq!(parts("", 100), [""]);
        let text = (0..200).map(|i| format!("Абзац {i}: слова, слова.")).collect::<Vec<_>>().join("\n\n");
        let cut = parts(&text, 1000);
        assert!(cut.len() > 5 && cut.iter().all(|p| p.len() <= 1000 && p.starts_with("Абзац") && p.ends_with('.')), "{cut:?}");
        assert_eq!(cut.join("\n\n"), text, "nothing is lost");
        assert_eq!(parts(&"я".repeat(700), 1001).concat(), "я".repeat(700), "never inside a character");
    }
}
