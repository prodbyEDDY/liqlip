//! TinyASR (vendor/tinyasr): streaming models of 30–40 MB that run inside the app, on the thread
//! of `host`. Safe Rust without native libraries, so it needs no process of its own.
//!
//! The library recognises exactly one language at a time. With `language = auto` a dictation
//! starts at once in the most likely one, and its small language detector listens along: when
//! it is sure of another language, the current sentence is recognised again from its first word.
//! Every sentence may be in a language of its own. Knows nothing about Tauri or the host.

use std::io::Read;
use std::path::Path;

use tinyasr::lid::{self, Mode};
use tinyasr::{Event, Files, Models, Options, Session, Transcription, Vad, VadState, Word, DEFAULT_BEAM};

const RATE: usize = 16_000;
/// Of the vocabulary: 1.3, the default of the library, changed nothing in the measurements, 6 spoiled
/// other words (docs/dictation.md §4.2).
const WORDS_SCORE: f32 = 4.0;
/// Silero hears 32 ms at a time.
const CHUNK: usize = 512;
/// The detector is asked when a sentence has this much speech; after the last one its language
/// is settled.
const ASK_AT: [usize; 7] = [ms(500), ms(700), ms(1000), ms(1500), ms(2000), ms(3000), ms(4500)];
/// Until then words in a doubtful language are not shown: they would be replaced.
const DOUBT: usize = ms(1200);

/// Silence before the first sample. Without it the model may lose a whole sentence that begins
/// right away, and live the first word comes 0.16 s later (the median of 46 recordings).
const LEAD: usize = ms(400);
/// The model may go blank for a moment over a short sound: the words on the screen stay.
const BLANK: usize = ms(600);
/// The newest word is shown when it has stood for this long: half-heard ones change at once.
const HOLD: usize = ms(100);

const fn ms(n: usize) -> usize {
    n * RATE / 1000
}

pub struct Tiny {
    models: Models,
    vad: Vad,
    /// Only with a choice of languages.
    lid: Option<Detector>,
    vocabulary: Vec<String>,
}

fn unpacked(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(dir.join(name)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{name} is missing"),
        _ => format!("{name}: {e}"),
    })?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(std::io::BufReader::new(file)).read_to_end(&mut out).map_err(|e| format!("{name}: {e}"))?;
    Ok(out)
}

impl Tiny {
    pub fn load(dir: &Path, threads: usize, vocabulary: &[String]) -> Result<Tiny, String> {
        let vad = unpacked(dir, "silero_vad.onnx.gz")?;
        let mut models = Models::load(Files { asr: &unpacked(dir, "model.tzf.gz")?, vad: &vad })?;
        models.set_threads(threads);
        // Comes only with the models that have a choice of languages.
        let lid = match dir.join("tinylid.bin.gz").exists() {
            true => Some(Detector::new(lid::Model::from_bytes(&unpacked(dir, "tinylid.bin.gz")?)?, &models.langs())),
            false => None,
        };
        Ok(Tiny { vad: Vad::from_onnx(&vad)?, models, lid, vocabulary: vocabulary.to_vec() })
    }

    #[cfg(test)]
    pub fn langs(&self) -> Vec<&str> {
        self.models.langs()
    }

    /// The language to start with and whether to listen for others. `asked` is the setting
    /// (`""` = auto), `likely` the languages of the user, the most probable first.
    fn start(&self, asked: &str, likely: &[String]) -> (String, bool) {
        let langs = self.models.langs();
        let known = |l: &str| langs.iter().find(|m| same(m, l)).map(|m| m.to_string());
        match known(asked) {
            Some(l) => (l, false),
            None => (likely.iter().find_map(|l| known(l)).unwrap_or_else(|| langs[0].to_string()), self.lid.is_some()),
        }
    }

    fn session(&self, lang: &str) -> Result<Session<'_>, String> {
        let mut s = Session::new(&self.models, lang, Options::default())?;
        s.set_context_phrases(&self.words(), WORDS_SCORE);
        s.push(&[0.0; LEAD]);
        Ok(s)
    }

    fn words(&self) -> Vec<&str> {
        self.vocabulary.iter().map(String::as_str).collect()
    }

    fn decode(&self, audio: &[f32], lang: &str) -> Result<Transcription<'_>, String> {
        let mut t = Transcription::new(&self.models, lang, DEFAULT_BEAM)?;
        t.set_context_phrases(&self.words(), WORDS_SCORE);
        t.push(&[0.0; LEAD]);
        t.push(audio);
        t.finish();
        Ok(t)
    }

    /// A finished recording; `(text, language)`. `gone`: nobody needs the answer any more.
    pub fn transcribe(&self, audio: &[f32], asked: &str, likely: &[String], gone: &dyn Fn() -> bool) -> Result<(String, String), String> {
        let (mut lang, auto) = self.start(asked, likely);
        let lid = self.lid.as_ref().filter(|_| auto);
        let other = |lang: &str, audio: &[f32], ask: Ask| {
            let speech = Ear::default().speech(&self.vad, audio);
            lid.and_then(|d| d.judge(&speech[..speech.len().min(30 * RATE)], lang, likely, ask).switch)
        };
        if let Some(l) = other(&lang, audio, Ask::SentenceEnd) {
            lang = l;
        }
        let mut text = Text::default();
        // Where the piece before ended: a wrong language may skip words, so not at its first word.
        let mut from = 0;
        for piece in self.decode(audio, &lang)? {
            if gone() {
                break;
            }
            // A sentence in another language.
            let end = piece.last().map_or(0, |w| (w.end * RATE as f32) as usize).saturating_sub(LEAD);
            let part = &audio[from..(end + ms(300)).clamp(from, audio.len())];
            from = end.clamp(from, audio.len());
            match other(&lang, part, Ask::SentenceEnd) {
                Some(l) => self.decode(part, &l)?.for_each(|p| text.add(&p)),
                None => text.add(&piece),
            }
        }
        // In a wrong language the model may write nothing at all.
        if text.0.is_empty() && !gone() {
            if let Some(l) = other(&lang, audio, Ask::NoText) {
                self.decode(audio, &l)?.for_each(|p| text.add(&p));
                lang = l;
            }
        }
        Ok((closed(text.0), lang))
    }
}

/// Language codes match by their first part: `uz` is any of `uz-Latn`, `uz-Cyrl`.
fn same(a: &str, b: &str) -> bool {
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    !b.is_empty() && base(a) == base(b)
}

// ── Text ────────────────────────────────────────────────────────────────────

#[derive(Default)]
struct Text(String);

impl Text {
    fn add(&mut self, words: &[Word]) {
        for w in words.iter().filter(|w| !w.text.is_empty()) {
            if !w.join && !self.0.is_empty() {
                self.0.push(' ');
            }
            self.0.push_str(&w.text);
        }
    }
}

/// A word without the marks around it.
fn core(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

// ── Which language ──────────────────────────────────────────────────────────

/// Collects the speech of a sentence: the detector must not hear silence and noise.
#[derive(Default)]
struct Ear {
    state: Option<VadState>,
    rest: Vec<f32>,
    before: Vec<f32>,
    on: bool,
}

impl Ear {
    fn speech(&mut self, vad: &Vad, audio: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        self.rest.extend_from_slice(audio);
        let whole = self.rest.len() / CHUNK * CHUNK;
        let state = self.state.get_or_insert_with(VadState::new);
        for chunk in self.rest[..whole].chunks_exact(CHUNK) {
            let p = vad.chunk(state, chunk);
            let was = self.on;
            self.on = p > 0.5 || was && p > 0.35;
            if self.on {
                if !was {
                    out.append(&mut self.before);
                }
                out.extend_from_slice(chunk);
            }
            self.before = chunk.to_vec();
        }
        self.rest.drain(..whole);
        out
    }
}

/// When the detector is asked: the less there is to lose, the less it has to be sure.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Speaking,
    SentenceEnd,
    NoText,
}

struct Detector {
    model: lid::Model,
    /// The languages of the recogniser: its code and the place in the detector's list.
    langs: Vec<(String, usize)>,
}

#[derive(Debug, Default, PartialEq)]
struct Verdict {
    switch: Option<String>,
    /// The current language does not look right, but it is too early to say.
    doubt: bool,
}

impl Detector {
    fn new(model: lid::Model, codes: &[&str]) -> Detector {
        let mut langs: Vec<(String, usize)> = Vec::new();
        for code in codes {
            let all = model.languages();
            let i = all.iter().position(|l| l.eq_ignore_ascii_case(code)).or_else(|| all.iter().position(|l| same(l, code)));
            // Two spellings of one language sound the same: the first one stands for both.
            if let Some(i) = i.filter(|i| !langs.iter().any(|(_, j)| j == i)) {
                langs.push((code.to_string(), i));
            }
        }
        Detector { model, langs }
    }

    fn judge(&self, speech: &[f32], now: &str, likely: &[String], ask: Ask) -> Verdict {
        if speech.len() < ms(300) {
            return Verdict::default();
        }
        let codes: Vec<&str> = self.langs.iter().map(|(c, _)| c.as_str()).collect();
        let p = self.model.restrict(&self.model.predict(speech, Mode::Fast), &codes);
        let heard: Vec<Heard> = self
            .langs
            .iter()
            .map(|(code, i)| Heard {
                code,
                p: p.get(*i).copied().unwrap_or(0.0),
                close: self.langs.iter().filter(|(_, j)| self.model.sisters(*i).contains(j)).map(|(c, _)| c.as_str()).collect(),
            })
            .collect();
        verdict(&heard, now, likely, speech.len(), ask)
    }
}

struct Heard<'a> {
    code: &'a str,
    p: f32,
    /// Languages that sound alike.
    close: Vec<&'a str>,
}

/// Measured on FLEURS and Windows voices: Russian and English are told apart after 0.7 s of
/// speech (a wrong one never got 0.3), while Russian looks 0.9 Ukrainian for up to 3 s. So the
/// choice between close languages leans on what the user speaks and needs far more to change.
fn verdict(heard: &[Heard], now: &str, likely: &[String], len: usize, ask: Ask) -> Verdict {
    let family = |h: &Heard| -> Vec<usize> {
        (0..heard.len()).filter(|&i| heard[i].code == h.code || h.close.contains(&heard[i].code) || heard[i].close.contains(&h.code)).collect()
    };
    let sum = |f: &[usize]| f.iter().map(|&i| heard[i].p).sum::<f32>();
    let Some(current) = heard.iter().find(|h| h.code == now).or_else(|| heard.iter().find(|h| same(h.code, now))) else {
        return Verdict::default();
    };
    let own = family(current);
    let own_p = sum(&own);
    let far = (0..heard.len()).filter(|i| !own.contains(i)).map(|i| family(&heard[i])).max_by(|a, b| sum(a).total_cmp(&sum(b)));
    if let Some(far) = far {
        let p = sum(&far);
        let sure = p >= 0.5 && p > 2.0 * own_p && (len >= ms(700) || ask != Ask::Speaking);
        // An accent or a bad microphone: nothing gets much, but one gets far more than the other.
        let clearer = p >= 0.2 && p > 3.0 * own_p && len >= ms(1500);
        if sure || clearer || ask == Ask::NoText && p >= 0.1 && p > own_p {
            let usual = likely.iter().find_map(|l| far.iter().copied().find(|&i| same(heard[i].code, l)));
            let best = far.iter().copied().max_by(|&a, &b| heard[a].p.total_cmp(&heard[b].p));
            return Verdict { switch: usual.or(best).map(|i| heard[i].code.to_string()), doubt: false };
        }
        if p > own_p && p > 0.1 && len < DOUBT {
            return Verdict { switch: None, doubt: true };
        }
    }
    let rival = own.iter().map(|&i| &heard[i]).filter(|h| h.code != current.code).max_by(|a, b| a.p.total_cmp(&b.p));
    let sure = |h: &Heard| match likely.iter().any(|l| same(h.code, l)) {
        true => h.p >= 0.95 && len >= ms(1500) || h.p >= 0.6 && h.p > 3.0 * current.p && len >= ms(4000),
        false => h.p >= 0.95 && len >= ms(if ask == Ask::Speaking { 4000 } else { 2500 }),
    };
    Verdict { switch: rival.filter(|h| sure(h)).map(|h| h.code.to_string()), doubt: false }
}

// ── Live ────────────────────────────────────────────────────────────────────

/// One dictation, recognised as it is spoken.
pub struct Live<'m> {
    tiny: &'m Tiny,
    session: Session<'m>,
    auto: bool,
    likely: Vec<String>,
    /// Everything after the last committed word: the current sentence.
    audio: Vec<f32>,
    /// Where `audio` begins on the clock of `session` (samples).
    from: usize,
    ear: Ear,
    /// The speech of `audio`.
    speech: Vec<f32>,
    /// How many of `ASK_AT` are behind.
    asked: usize,
    switches: u32,
    doubt: bool,
    committed: Text,
    open: Vec<Word>,
    /// Samples heard; when the last word of `open` was first guessed, and when `open` came.
    heard: usize,
    newest: usize,
    opened: usize,
}

impl<'m> Live<'m> {
    pub fn new(tiny: &'m Tiny, asked: &str, likely: &[String]) -> Result<Live<'m>, String> {
        let (lang, auto) = tiny.start(asked, likely);
        Ok(Live {
            session: tiny.session(&lang)?,
            tiny,
            auto,
            likely: likely.to_vec(),
            audio: Vec::new(),
            from: LEAD,
            ear: Ear::default(),
            speech: Vec::new(),
            asked: 0,
            switches: 0,
            doubt: false,
            committed: Text::default(),
            open: Vec::new(),
            heard: 0,
            newest: 0,
            opened: 0,
        })
    }

    pub fn push(&mut self, samples: &[f32]) -> Result<(), String> {
        // Small steps: a sentence ends exactly where the library says, not a second later.
        for block in samples.chunks(ms(100)) {
            self.heard += block.len();
            if self.auto {
                self.audio.extend_from_slice(block);
                let new = self.ear.speech(&self.tiny.vad, block);
                self.speech.extend(new);
                let due = ASK_AT.iter().filter(|&&n| n <= self.speech.len()).count();
                if due > self.asked {
                    self.asked = due;
                    if self.changed(Ask::Speaking)? {
                        continue;
                    }
                }
            }
            let events = self.session.push(block);
            self.take(events)?;
        }
        Ok(())
    }

    /// Asks the detector; `true`: the sentence was started again in another language.
    fn changed(&mut self, ask: Ask) -> Result<bool, String> {
        let Some(lid) = self.tiny.lid.as_ref().filter(|_| self.auto && self.switches < 2) else { return Ok(false) };
        let v = lid.judge(&self.speech, self.session.lang(), &self.likely, ask);
        self.doubt = v.doubt;
        let Some(lang) = v.switch else { return Ok(false) };
        self.switches += 1;
        self.session = self.tiny.session(&lang)?;
        self.from = LEAD;
        self.open.clear();
        let audio = self.audio.clone();
        let events = self.session.replay(&audio);
        self.take(events)?;
        Ok(true)
    }

    fn take(&mut self, events: Vec<Event>) -> Result<(), String> {
        for e in events {
            match e {
                Event::Commit(words) => {
                    // Committed text is final: the last chance to notice another language.
                    if self.asked < ASK_AT.len() && self.changed(Ask::SentenceEnd)? {
                        return Ok(());
                    }
                    self.committed.add(&words);
                    self.open.clear();
                    if let Some(w) = words.last().filter(|_| self.auto) {
                        self.next_sentence((w.end * RATE as f32) as usize);
                    }
                }
                Event::Partial { open, tail } => {
                    let words: Vec<Word> = open.into_iter().chain(tail).collect();
                    if words.is_empty() && self.heard - self.opened < BLANK {
                        continue;
                    }
                    self.opened = self.heard;
                    // The word may move by a place when an earlier one is split or joined.
                    let known = |w: &Word| self.open.iter().rev().take(2).any(|o| core(&o.text) == core(&w.text));
                    if words.last().is_some_and(|w| !known(w)) {
                        self.newest = self.heard;
                    }
                    self.open = words;
                }
                // `Replace` comes only with the paragraph model, which is not used.
                Event::Eou { .. } | Event::Replace(_) => {}
            }
        }
        Ok(())
    }

    fn next_sentence(&mut self, start: usize) {
        self.audio.drain(..start.saturating_sub(self.from).min(self.audio.len()));
        self.from = start.max(self.from);
        self.ear = Ear::default();
        self.speech = self.ear.speech(&self.tiny.vad, &self.audio);
        self.asked = 0;
        self.switches = 0;
        self.doubt = false;
    }

    /// `(committed, tentative)`
    pub fn text(&self) -> (String, String) {
        let mut t = Text::default();
        if !(self.doubt && self.speech.len() < DOUBT) {
            let fresh = self.heard - self.newest < HOLD;
            t.add(&self.open[..self.open.len() - usize::from(fresh && !self.open.is_empty())]);
        }
        // The model ends every guess with a full stop, and a pause with "...".
        let open = t.0.trim_end_matches(['.', '。', '।']).to_string();
        (self.committed.0.clone(), open)
    }

    pub fn finish(mut self) -> Result<(String, String), String> {
        let events = self.session.finish();
        let before = self.committed.0.len();
        self.take(events)?;
        if self.committed.0.len() == before && !self.open.is_empty() {
            // Restarted in another language by the last commit.
            let events = self.session.finish();
            self.auto = false;
            self.take(events)?;
        }
        let lang = self.session.lang().to_string();
        if self.committed.0.is_empty() && self.auto && self.speech.len() >= ms(500) {
            return self.tiny.transcribe(&self.audio, "", &[lang], &|| false);
        }
        Ok((self.committed.0, lang))
    }
}

/// The library ends a recording that stops before the end of a thought with "...". Nobody
/// dictates that.
fn closed(text: String) -> String {
    match text.strip_suffix("...") {
        Some(t) => format!("{t}."),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// en | ru ~ uk
    fn heard(en: f32, ru: f32, uk: f32) -> Vec<Heard<'static>> {
        vec![
            Heard { code: "en", p: en, close: vec![] },
            Heard { code: "ru", p: ru, close: vec!["uk"] },
            Heard { code: "uk", p: uk, close: vec!["ru"] },
        ]
    }

    fn ask(p: (f32, f32, f32), now: &str, likely: &[&str], len_ms: usize, ask: Ask) -> Verdict {
        let likely: Vec<String> = likely.iter().map(|l| l.to_string()).collect();
        verdict(&heard(p.0, p.1, p.2), now, &likely, ms(len_ms), ask)
    }

    fn to(lang: &str) -> Verdict {
        Verdict { switch: Some(lang.into()), doubt: false }
    }

    #[test]
    fn a_far_language_changes_soon() {
        assert_eq!(ask((0.7, 0.05, 0.05), "ru", &["ru", "en"], 700, Ask::Speaking), to("en"));
        assert_eq!(ask((0.7, 0.05, 0.05), "ru", &["ru", "en"], 500, Ask::Speaking), Verdict { switch: None, doubt: true }, "too early");
        assert_eq!(ask((0.7, 0.05, 0.05), "ru", &["ru", "en"], 500, Ask::SentenceEnd), to("en"), "the sentence has ended");
        assert_eq!(ask((0.3, 0.4, 0.1), "ru", &["ru", "en"], 1000, Ask::Speaking), Verdict::default(), "English terms inside");
        assert_eq!(ask((0.02, 0.03, 0.0), "en", &["en"], 500, Ask::Speaking), Verdict::default(), "nothing is clear yet");
        assert_eq!(ask((0.3, 0.05, 0.02), "ru", &["ru"], 2000, Ask::Speaking), to("en"), "an accent");
        assert_eq!(ask((0.15, 0.1, 0.02), "ru", &["ru"], 2000, Ask::Speaking), Verdict::default());
        assert_eq!(ask((0.15, 0.1, 0.02), "ru", &["ru"], 2000, Ask::NoText), to("en"), "nothing to lose");
    }

    #[test]
    fn close_languages_follow_the_user() {
        // Russian after English sounds Ukrainian at first.
        assert_eq!(ask((0.02, 0.1, 0.8), "en", &["en", "ru"], 1000, Ask::Speaking), to("ru"));
        assert_eq!(ask((0.02, 0.1, 0.8), "en", &["en"], 1000, Ask::Speaking), to("uk"), "speaks neither: the likelier one");
        assert_eq!(ask((0.0, 0.05, 0.91), "ru", &["ru", "uk"], 3000, Ask::Speaking), Verdict::default());
        assert_eq!(ask((0.0, 0.01, 0.98), "ru", &["ru", "uk"], 1500, Ask::Speaking), to("uk"));
        assert_eq!(ask((0.0, 0.01, 0.98), "ru", &["ru", "en"], 1500, Ask::Speaking), Verdict::default(), "not a language of the user");
        assert_eq!(ask((0.0, 0.01, 0.98), "ru", &["ru", "en"], 4500, Ask::Speaking), to("uk"), "but it is, after all");
        assert_eq!(ask((0.0, 0.01, 0.98), "ru", &["ru", "en"], 2500, Ask::SentenceEnd), to("uk"), "no more to wait for");
        assert_eq!(ask((0.0, 0.7, 0.2), "uk", &["uk", "ru"], 4500, Ask::Speaking), to("ru"));
    }

    #[test]
    fn spellings_and_codes() {
        assert!(same("uz-Latn", "uz") && same("no-Bokmål", "no") && !same("en", "") && !same("kk", "ky"));
        assert_eq!(core("«Привет!»"), "привет");
    }

    #[test]
    fn words_join_and_sentences_close() {
        let w = |t: &str, join| Word { text: t.into(), start: 0.0, end: 0.0, join };
        let mut t = Text::default();
        t.add(&[w("Да,", false), w("конечно.", false)]);
        t.add(&[w("好", false), w("的", true)]);
        assert_eq!(t.0, "Да, конечно. 好的");
        assert_eq!(closed("Yes, okay...".into()), "Yes, okay.");
        assert_eq!(closed("Готово!".into()), "Готово!");
    }
}
