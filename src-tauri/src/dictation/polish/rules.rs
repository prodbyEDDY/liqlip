//! Local text rules: pure functions, no I/O. They run on whole dictations and on live segments
//! alike, so nothing here assumes that the text starts or ends a sentence.
//!
//! Order: spacing → fillers → punctuation tidy → capitals → voice commands ([`prepare`]), then
//! the punctuation / capitals switches and replacements ([`finish`]).

use std::collections::HashMap;

use crate::model::{DictationSettings, Replacement};

/// Signs spoken as a command are carried as private-use characters until [`finish`], so that
/// `punctuation: false` removes the model's signs but keeps the dictated ones.
const MARKS: &[(char, char)] =
    &[('.', '\u{E001}'), (',', '\u{E002}'), ('?', '\u{E003}'), ('!', '\u{E004}'), (':', '\u{E005}'), (';', '\u{E006}')];

fn mark(sign: char) -> char {
    MARKS.iter().find(|(s, _)| *s == sign).map_or(sign, |(_, m)| *m)
}

/// Marks → the real signs.
pub fn resolve(text: &str) -> String {
    text.chars().map(|c| MARKS.iter().find(|(_, m)| *m == c).map_or(c, |(s, _)| *s)).collect()
}

/// Everything before the switches; what the model gets (after [`resolve`]).
pub fn prepare(text: &str, s: &DictationSettings) -> String {
    let lang = Lang::of(text, &s.language);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = text.split('\n').map(collapse_spaces).collect();
    if s.remove_fillers {
        lines.iter_mut().for_each(|l| *l = remove_fillers(l, &lang));
    }
    lines.iter_mut().for_each(|l| *l = tidy_signs(l, &lang));
    let mut t = lines.join("\n");
    if s.capitalization {
        t = capitalize_sentences(&t);
    }
    if s.voice_commands {
        t = t.split('\n').map(|l| voice_commands(l, s.capitalization)).collect::<Vec<_>>().join("\n");
    }
    limit_blank_lines(&t)
}

/// The switches (when `switches`), the dictated signs and the replacements.
pub fn finish(text: &str, s: &DictationSettings, switches: bool) -> String {
    let mut t = text.to_string();
    if switches && !s.punctuation {
        t = t.split('\n').map(strip_punctuation).collect::<Vec<_>>().join("\n");
    }
    if switches && !s.capitalization {
        t = t.to_lowercase();
    }
    replace_words(&resolve(&t), &s.replacements)
}

// ── Language ────────────────────────────────────────────────────────────────

/// Which filler / stutter lists are safe: "um" is a word in Portuguese and German.
struct Lang {
    ru: bool,
    en: bool,
    /// "uh" is a word nowhere we know of, so `auto` is enough for it.
    auto: bool,
}

impl Lang {
    fn of(text: &str, code: &str) -> Lang {
        const EN: &[&str] =
            &["the", "and", "you", "is", "that", "this", "we", "it", "are", "to", "i'm", "hello", "hi", "yes", "okay", "think"];
        let code = code.to_lowercase();
        let auto = code == "auto" || code.is_empty();
        let en = code == "en"
            || code.starts_with("en-")
            || (auto && text.split_whitespace().any(|w| EN.contains(&edges(w).1.to_lowercase().as_str())));
        Lang { ru: auto || code == "ru" || code.starts_with("ru-"), en, auto }
    }
}

// ── Helpers ─────────────────────────────────────────────────────────────────

/// Leading signs, the word, trailing signs. All three are empty-safe.
fn edges(tok: &str) -> (&str, &str, &str) {
    let Some(start) = tok.find(char::is_alphanumeric) else { return (tok, "", "") };
    let (last, c) = tok.char_indices().rfind(|(_, c)| c.is_alphanumeric()).unwrap_or((start, ' '));
    let end = last + c.len_utf8();
    (&tok[..start], &tok[start..end], &tok[end..])
}

fn is_cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&c)
}

fn is_dash(tok: &str) -> bool {
    matches!(tok, "—" | "–" | "-")
}

fn upper_first(s: &str) -> String {
    // Only the first letter, after opening quotes or brackets.
    let Some((i, c)) = s.char_indices().find(|(_, c)| c.is_alphanumeric()) else { return s.to_string() };
    format!("{}{}{}", &s[..i], c.to_uppercase(), &s[i + c.len_utf8()..])
}

/// Runs of spaces and tabs → one space, none at the edges. A no-break space is left alone
/// (it groups digits).
fn collapse_spaces(line: &str) -> String {
    line.split([' ', '\t']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// No spaces around line breaks, at most one blank line in a row.
fn limit_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut breaks = 0;
    for c in text.chars() {
        breaks = if c == '\n' { breaks + 1 } else { 0 };
        if breaks <= 2 {
            out.push(c);
        }
    }
    out
}

// ── Fillers ─────────────────────────────────────────────────────────────────

/// Function words whose immediate repetition is a stutter. Words that are doubled on purpose
/// ("да да", "очень очень", "very very", "had had", "that that", "in in") are not listed.
const STUTTER_RU: &[&str] = &[
    "я", "мы", "он", "она", "они", "в", "на", "и", "с", "к", "у", "а", "но", "за", "из", "от", "до", "по", "для", "что",
    "чтобы", "это", "как", "если", "когда", "или",
];
const STUTTER_EN: &[&str] =
    &["i", "the", "a", "an", "to", "and", "of", "we", "they", "my", "for", "with", "but", "i'm"];

fn is_stutter(word: &str, lang: &Lang) -> bool {
    (lang.ru && STUTTER_RU.contains(&word)) || (lang.en && STUTTER_EN.contains(&word))
}

fn is_filler(core: &str, prev: Option<&str>, delimited: bool, lang: &Lang) -> bool {
    let letters = core.chars().filter(|c| c.is_alphabetic()).count();
    if letters >= 2 && !core.chars().any(char::is_lowercase) {
        return false; // an acronym: "МММ", "ER"
    }
    let lower = core.to_lowercase();
    let w: String = lower.chars().filter(|c| *c != '-').collect();
    // `w` is one or more of each letter of `pattern`, in order.
    let drawn = |pattern: &str| {
        let mut rest = w.as_str();
        pattern.chars().all(|p| {
            let cut = rest.trim_start_matches(p);
            let ok = cut.len() < rest.len();
            rest = cut;
            ok
        }) && rest.is_empty()
    };
    let prev = prev.map(|p| edges(p).1.to_lowercase()).unwrap_or_default();
    if lang.ru {
        if drawn("э") || drawn("эм") {
            return !(prev.starts_with("букв") || prev.starts_with("звук"));
        }
        if drawn("м") {
            // "мм" is also millimetres.
            let n = w.chars().count();
            let units = prev.chars().any(|c| c.is_ascii_digit());
            return n >= 3 || (n == 2 && (lower.contains('-') || (delimited && !units)));
        }
    }
    ((lang.en || lang.auto) && (drawn("uh") || drawn("uhm"))) || (lang.en && (drawn("um") || drawn("erm")))
}

fn remove_fillers(line: &str, lang: &Lang) -> String {
    let toks: Vec<&str> = line.split(' ').filter(|t| !t.is_empty()).collect();
    let mut out: Vec<String> = Vec::with_capacity(toks.len());
    let mut capital = false; // the removed word started the sentence
    let mut removed = false; // the previous token was removed
    for (i, tok) in toks.iter().enumerate() {
        let (lead, core, trail) = edges(tok);
        let last = i + 1 == toks.len();
        let after_sign = out.last().is_none_or(|p| p.ends_with(|c: char| !c.is_alphanumeric()));
        let plain_trail = trail.chars().all(|c| matches!(c, ',' | '.' | '…' | '!' | '?'));
        let delimited = after_sign && (last || !trail.is_empty());
        if lead.is_empty() && plain_trail && is_filler(core, out.last().map(String::as_str), delimited, lang) {
            capital |= core.chars().next().is_some_and(char::is_uppercase);
            removed = true;
            if let Some(prev) = out.last_mut() {
                let ends_sentence = matches!(trail, "." | "!" | "?");
                // "Я, эм, думаю" → "Я думаю"; "думаю, эм." → "думаю."
                if prev.ends_with(',') && !trail.is_empty() {
                    prev.pop();
                }
                if ends_sentence && prev.ends_with(char::is_alphanumeric) {
                    prev.push_str(trail);
                }
            }
            continue;
        }
        if removed && is_dash(tok) && out.last().is_none_or(|p| is_dash(p)) {
            continue; // the dash that set the filler off
        }
        let mut word = (*tok).to_string();
        // "я-я-я" → "я"
        let mut parts = core.split('-');
        if let Some(first) = parts.next().filter(|f| f.len() < core.len()) {
            let low = first.to_lowercase();
            if is_stutter(&low, lang) && parts.all(|p| p.to_lowercase() == low) {
                word = format!("{lead}{first}{trail}");
            }
        }
        // "я я" / "я, я" → "я"
        if let Some(prev) = out.last_mut() {
            let merged = {
                let (pl, pc, pt) = edges(prev);
                let (lead, core, trail) = edges(&word);
                let low = core.to_lowercase();
                (lead.is_empty() && (pt.is_empty() || pt == ",") && pc.to_lowercase() == low && is_stutter(&low, lang))
                    .then(|| format!("{pl}{pc}{trail}"))
            };
            if let Some(m) = merged {
                *prev = m;
                continue;
            }
        }
        if std::mem::take(&mut capital) {
            word = upper_first(&word);
        }
        removed = false;
        out.push(word);
    }
    out.join(" ")
}

// ── Punctuation tidy ────────────────────────────────────────────────────────

/// No space before a sign, no doubled signs. Signs glued to what follows (".env", "::x", ":)",
/// "1..5") are not punctuation and stay. French keeps its space before "!?:;".
fn tidy_signs(line: &str, lang: &Lang) -> String {
    let chars: Vec<char> = line.chars().collect();
    let is_sign = |c: char| matches!(c, '.' | ',' | '!' | '?' | ';' | ':');
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = if c == ' ' { i + 1 } else { i };
        let mut end = start;
        while end < chars.len() && is_sign(chars[end]) {
            end += 1;
        }
        let closes = end > start && chars.get(end).is_none_or(|n| n.is_whitespace());
        let before = out.chars().last();
        if !closes || before.is_none_or(char::is_whitespace) {
            out.push(c);
            i += 1;
            continue;
        }
        let run: String = chars[start..end].iter().collect();
        if c == ' ' {
            let letter = out.chars().rev().find(|c| c.is_alphanumeric());
            let tight = lang.en || letter.is_some_and(is_cyrillic);
            let joins = run != ".." && (matches!(chars[start], '.' | ',') || tight);
            if !joins {
                out.push(' ');
                out.push_str(&run);
                i = end;
                continue;
            }
        }
        // A run may continue signs already written ("слово. ." → "..").
        let kept = out.trim_end_matches(['.', ',', '!', '?']).len();
        let whole = format!("{}{run}", &out[kept..]);
        out.truncate(kept);
        out.push_str(&squeeze(&whole));
        i = end;
    }
    out
}

fn squeeze(run: &str) -> String {
    let mut r = run.to_string();
    for (from, to) in [(",,", ","), (",.", "."), (",!", "!"), (",?", "?")] {
        while r.contains(from) {
            r = r.replace(from, to);
        }
    }
    match r.as_str() {
        ".." => ".".into(),
        "?." => "?".into(),
        "!." => "!".into(),
        _ => r,
    }
}

// ── Capitals ────────────────────────────────────────────────────────────────

/// Words of three letters and more that usually end with a dot in mid-sentence. Shorter ones
/// ("г.", "ул.", "Mr.") never start a sentence here at all.
const ABBREVIATIONS: &[&str] = &[
    "etc", "approx", "vol", "inc", "ltd", "dept", "sec", "min", "max", "ext", "fig", "prof", "est", "misc", "tel", "mrs",
    "jan", "feb", "aug", "sept", "oct", "nov", "dec", "bzw", "usw", "ggf", "evtl", "руб", "коп", "тыс", "млн", "млрд",
    "стр", "рис", "мин", "сек", "час", "тел", "доп", "чел", "просп", "пер", "обл", "ред", "англ", "рус", "лат", "напр",
    "проф", "акад", "гор", "пос", "янв", "фев", "апр", "авг", "сен", "окт", "ноя", "дек",
];

/// A capital after a sentence end inside the text. The first word is left as recognised: a live
/// segment may continue a sentence.
fn capitalize_sentences(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = chars.clone();
    for i in 1..chars.len() {
        if !matches!(chars[i], '.' | '!' | '?') || !chars.get(i + 1).is_some_and(|c| c.is_whitespace()) {
            continue;
        }
        let word_start = chars[..i].iter().rposition(|c| !c.is_alphabetic()).map_or(0, |p| p + 1);
        let word: String = chars[word_start..i].iter().collect::<String>().to_lowercase();
        let ends = if chars[i] == '.' {
            word.chars().count() >= 3
                && !ABBREVIATIONS.contains(&word.as_str())
                && (word_start == 0 || !matches!(chars[word_start - 1], '.' | '/' | '@' | '-' | '_'))
        } else {
            chars[i - 1].is_alphanumeric()
        };
        let Some(next) = (i + 1..chars.len()).find(|&j| !chars[j].is_whitespace()) else { break };
        if !ends || !chars[next].is_lowercase() {
            continue;
        }
        let stop = (next..chars.len()).find(|&j| chars[j].is_whitespace()).unwrap_or(chars.len());
        let word = &chars[next..stop];
        // "iPhone", "example.com", "user@host", "npm/yarn" are written as they are.
        let literal = word.iter().enumerate().any(|(k, c)| {
            c.is_uppercase()
                || c.is_numeric()
                || matches!(c, '/' | '@' | '_' | '\\')
                || (*c == '.' && word.get(k + 1).is_some_and(|n| n.is_alphanumeric()))
        });
        if !literal {
            let mut up = chars[next].to_uppercase();
            if let (Some(u), None) = (up.next(), up.next()) {
                out[next] = u;
            }
        }
    }
    out.into_iter().collect()
}

// ── Voice commands ──────────────────────────────────────────────────────────

enum Command {
    Break(&'static str),
    Sign(char),
}

/// Phrase, what it becomes, and whether it also works unpunctuated at the very end
/// ("…до завтра точка"). Everywhere else the phrase must stand apart, between signs.
const COMMANDS: &[(&[&str], Command, bool)] = &[
    (&["новая", "строка"], Command::Break("\n"), true),
    (&["с", "новой", "строки"], Command::Break("\n"), false),
    (&["новый", "абзац"], Command::Break("\n\n"), true),
    (&["new", "line"], Command::Break("\n"), true),
    (&["newline"], Command::Break("\n"), true),
    (&["new", "paragraph"], Command::Break("\n\n"), true),
    (&["точка", "с", "запятой"], Command::Sign(';'), false),
    (&["точка"], Command::Sign('.'), true),
    (&["запятая"], Command::Sign(','), true),
    (&["двоеточие"], Command::Sign(':'), false),
    (&["вопросительный", "знак"], Command::Sign('?'), true),
    (&["знак", "вопроса"], Command::Sign('?'), true),
    (&["восклицательный", "знак"], Command::Sign('!'), true),
    (&["full", "stop"], Command::Sign('.'), true),
    (&["period"], Command::Sign('.'), false),
    (&["comma"], Command::Sign(','), false),
    (&["colon"], Command::Sign(':'), false),
    (&["semicolon"], Command::Sign(';'), false),
    (&["question", "mark"], Command::Sign('?'), true),
    (&["exclamation", "mark"], Command::Sign('!'), true),
    (&["exclamation", "point"], Command::Sign('!'), true),
];

/// Words after which a closing "точка" / "new line" is a noun, not a command.
const NOT_BEFORE_COMMAND: &[&str] = &[
    "это", "эта", "этот", "та", "тот", "не", "нет", "без", "про", "с", "в", "на", "и", "или", "одна", "один",
    "ещё", "еще", "есть", "была", "был", "будет", "нужна", "нужен", "моя", "твоя", "наша", "ваша", "мой", "его", "её",
    "ее", "их", "вот", "слово", "команда", "фраза", "называется", "стоит",
    "a", "an", "the", "this", "that", "each", "every", "no", "is", "was", "one", "another", "my", "your", "his", "her",
    "our", "their", "of", "in", "on", "for", "with", "word", "say", "add", "insert", "called", "or", "and", "per", "to",
    "first", "next", "whole", "entire", "brand",
];

/// The same, but natural right before a spoken "?" or "!" ("ты где вопросительный знак").
const NOT_BEFORE_STOP: &[&str] = &["где", "как", "значит", "дальше", "там", "тут", "здесь"];

fn is_noun_context(prev: &str, cmd: &Command) -> bool {
    let w = edges(prev).1.to_lowercase();
    if !matches!(cmd, Command::Sign('?' | '!')) && NOT_BEFORE_STOP.contains(&w.as_str()) {
        return true;
    }
    // Adjectives: "болевая точка", "вторая новая строка", "большой восклицательный знак".
    NOT_BEFORE_COMMAND.contains(&w.as_str())
        || (w.chars().count() > 3 && ["ая", "яя", "ья", "ый", "ий", "ой"].iter().any(|e| w.ends_with(e)))
}

fn voice_commands(line: &str, capitals: bool) -> String {
    let toks: Vec<&str> = line.split(' ').filter(|t| !t.is_empty()).collect();
    let mut out = String::with_capacity(line.len());
    let mut capital = false;
    let mut i = 0;
    while i < toks.len() {
        if let Some((n, cmd)) = command_at(&toks, i, &out) {
            match cmd {
                Command::Break(b) => {
                    out.truncate(out.trim_end_matches([' ', ',']).len());
                    out.push_str(b);
                }
                Command::Sign(s) => {
                    out.truncate(out.trim_end_matches([' ', ',', '.', '…', '!', '?', ';', ':']).len());
                    out.push(mark(*s));
                    capital = capitals && matches!(s, '.' | '!' | '?');
                }
            }
            i += n;
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push(' ');
        }
        if std::mem::take(&mut capital) {
            out.push_str(&upper_first(toks[i]));
        } else {
            out.push_str(toks[i]);
        }
        i += 1;
    }
    out
}

fn command_at(toks: &[&str], i: usize, out: &str) -> Option<(usize, &'static Command)> {
    COMMANDS.iter().find_map(|(phrase, cmd, at_end)| {
        let part = toks.get(i..i + phrase.len())?;
        let last = part.len() - 1;
        for (k, (tok, want)) in part.iter().zip(*phrase).enumerate() {
            let (lead, core, trail) = edges(tok);
            let sign_ok = if k == last {
                trail.chars().all(|c| matches!(c, ',' | '.' | '…' | '!' | '?' | ';' | ':'))
            } else {
                trail.is_empty()
            };
            if !lead.is_empty() || !sign_ok || core.to_lowercase() != *want {
                return None;
            }
        }
        let ends_text = i + phrase.len() == toks.len();
        let left = out.chars().last().is_none_or(|c| {
            matches!(c, '\n' | ',' | '.' | '…' | '!' | '?' | ';' | ':') || MARKS.iter().any(|(_, m)| *m == c)
        });
        let right = ends_text || !edges(part[last]).2.is_empty();
        let closing = *at_end && ends_text && i > 0 && !is_noun_context(toks[i - 1], cmd);
        ((left && right) || closing).then_some((phrase.len(), cmd))
    })
}

/// "Press enter" at the very end: the text without it, and whether it was there. Only the end of
/// the whole dictation counts, so this is not one of [`COMMANDS`]. A sent message cannot be taken
/// back, so in doubt it is text: the phrase must follow a pause (a sign), and after a comma the
/// sentence must not be about pressing Enter ("чтобы отправить, нажми энтер").
pub fn split_submit(text: &str) -> (&str, bool) {
    const VERBS: &[&str] = &["нажми", "нажмите", "нажать", "press", "hit"];
    const KEYS: &[&str] = &["энтер", "ентер", "интер", "enter"];
    const ABOUT: &[&str] = &[
        "чтобы", "чтоб", "если", "когда", "для", "потом", "затем", "после", "сначала", "и", "а", "или", "надо", "нужно",
        "to", "if", "when", "then", "after", "before", "first", "and", "or", "you", "just",
    ];
    let whole = text.trim_end();
    let mut words = whole.rsplitn(3, char::is_whitespace);
    let (Some(key), Some(verb)) = (words.next(), words.next()) else { return (text, false) };
    let before = words.next().unwrap_or("").trim_end();
    let ((lead, key, trail), (verb_lead, verb, verb_trail)) = (edges(key), edges(verb));
    let is = |list: &[&str], w: &str| list.contains(&w.to_lowercase().as_str());
    let plain = lead.is_empty() && verb_lead.is_empty() && verb_trail.is_empty();
    if !plain || !trail.chars().all(|c| matches!(c, '.' | '!' | '…')) || !is(KEYS, key) || !is(VERBS, verb) {
        return (text, false);
    }
    let apart = match before.chars().last() {
        None | Some('.' | '!' | '?' | '…') => true,
        Some(',') => {
            let sentence = before.rsplit(['.', '!', '?', '…', '\n']).next().unwrap_or(before);
            !sentence.split_whitespace().any(|w| is(ABOUT, edges(w).1))
        }
        _ => false,
    };
    if apart {
        (before.trim_end_matches(','), true)
    } else {
        (text, false)
    }
}

// ── Switches ────────────────────────────────────────────────────────────────

/// Remove sentence punctuation; keep marks inside words and numbers ("3.5", "1,25", "don't",
/// "кто-то", ".env", "-5") and signs that are not punctuation ("%", "@", "C++").
fn strip_punctuation(line: &str) -> String {
    const EDGE: &[char] = &[
        '.', ',', '!', '?', ';', ':', '"', '\'', '(', ')', '[', ']', '{', '}', '«', '»', '…', '—', '–', '-', '„', '“',
        '”', '‘', '’', '¿', '¡',
    ];
    let mut words: Vec<String> = Vec::new();
    for tok in line.split(' ') {
        let mut t = tok;
        while let Some(c) = t.chars().next().filter(|c| EDGE.contains(c)) {
            let next = t[c.len_utf8()..].chars().next();
            if (c == '.' && next.is_some_and(char::is_alphanumeric)) || (c == '-' && next.is_some_and(|n| n.is_ascii_digit())) {
                break;
            }
            t = &t[c.len_utf8()..];
        }
        while let Some(c) = t.chars().next_back().filter(|c| EDGE.contains(c)) {
            let rest = &t[..t.len() - c.len_utf8()];
            if (c == ')' && rest.contains('(')) || (c == ']' && rest.contains('[')) {
                break; // "f(x)"
            }
            t = rest;
        }
        if t.is_empty() {
            continue;
        }
        if t.contains("://") {
            words.push(t.to_string());
            continue;
        }
        // "да,нет" is two words; "1,25" is one.
        let cs: Vec<char> = t.chars().collect();
        let w: String = cs
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let digits = i > 0 && cs[i - 1].is_ascii_digit() && cs.get(i + 1).is_some_and(char::is_ascii_digit);
                if matches!(c, ',' | '…' | '—') && !digits { ' ' } else { c }
            })
            .collect();
        words.push(collapse_spaces(&w));
    }
    words.join(" ")
}

// ── Replacements ────────────────────────────────────────────────────────────

fn fold(c: char) -> char {
    // One character per character: "İ" and the like keep their first folded letter.
    c.to_lowercase().next().unwrap_or(c)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || ('\u{0300}'..='\u{036F}').contains(&c)
}

/// Is `at` (between two characters) inside a word? An apostrophe or hyphen between letters
/// does not split one: "it" is not found in "it's", nor "кто" in "кто-то".
fn inside_word(chars: &[char], at: usize) -> bool {
    if at == 0 || at >= chars.len() {
        return false;
    }
    let (a, b) = (chars[at - 1], chars[at]);
    let joiner = |c: char| matches!(c, '\'' | '’' | '-');
    (is_word(a) && is_word(b))
        || (joiner(b) && is_word(a) && chars.get(at + 1).is_some_and(|&c| is_word(c)))
        || (joiner(a) && is_word(b) && at >= 2 && is_word(chars[at - 2]))
}

/// Whole words, any case, longest first, in one pass: a result is never replaced again.
fn replace_words(text: &str, rules: &[Replacement]) -> String {
    let mut by_first: HashMap<char, Vec<(Vec<char>, &str)>> = HashMap::new();
    for r in rules {
        let from: Vec<char> = collapse_spaces(&r.from).chars().map(fold).collect();
        if let Some(&first) = from.first() {
            by_first.entry(first).or_default().push((from, r.to.as_str()));
        }
    }
    if by_first.is_empty() {
        return text.to_string();
    }
    by_first.values_mut().for_each(|v| v.sort_by_key(|(f, _)| std::cmp::Reverse(f.len())));

    let chars: Vec<char> = text.chars().collect();
    // Folded once, not for every rule: a long text meets a thousand rules at every word.
    let folded: Vec<char> = chars.iter().copied().map(fold).collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let hit = by_first.get(&folded[i]).and_then(|v| {
            v.iter().find_map(|(from, to)| {
                let end = match_at(&folded, i, from)?;
                let bounded = !(is_word(from[0]) && inside_word(&chars, i))
                    && !(is_word(from[from.len() - 1]) && inside_word(&chars, end));
                bounded.then_some((end, *to))
            })
        });
        let Some((end, to)) = hit else {
            out.push(chars[i]);
            i += 1;
            continue;
        };
        out.push_str(to);
        i = end;
        if to.is_empty() {
            // A deleted word takes one of its two spaces with it.
            let at_start = out.is_empty() || out.ends_with(['\n', ' ']);
            match chars.get(i) {
                Some(' ') if at_start => i += 1,
                None | Some('\n' | '.' | ',' | '!' | '?' | ';' | ':') if out.ends_with(' ') => {
                    out.pop();
                }
                _ => {}
            }
        }
    }
    out
}

/// A space in the rule also finds a non-breaking one.
fn match_at(folded: &[char], start: usize, from: &[char]) -> Option<usize> {
    let end = start + from.len();
    let same = |(&c, &f): (&char, &char)| c == f || (f == ' ' && c == '\u{A0}');
    folded.get(start..end)?.iter().zip(from).all(same).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(text: &str, s: &DictationSettings) -> String {
        finish(&prepare(text, s), s, true)
    }

    fn check(s: &DictationSettings, table: &[(&str, &str)]) {
        for (input, want) in table {
            assert_eq!(local(input, s), *want, "input: {input:?}");
        }
    }

    fn with(f: impl FnOnce(&mut DictationSettings)) -> DictationSettings {
        let mut s = DictationSettings::default();
        f(&mut s);
        s
    }

    #[test]
    fn without_other_rules_it_only_tidies() {
        check(
            &DictationSettings { remove_fillers: false, ..Default::default() },
            &[
                ("", ""),
                ("   ", ""),
                ("Привет, мир!", "Привет, мир!"),
                ("  Привет ,  мир . ", "Привет, мир."),
                ("привет", "привет"),
                ("и так далее", "и так далее"),
                ("Готово.. Дальше,, потом", "Готово. Дальше, потом"),
                ("Да,. Нет?. Ого!.", "Да. Нет? Ого!"),
                ("Ну... ладно", "Ну... ладно"),
                ("Что?.. Да!", "Что?.. Да!"),
                ("Что ?", "Что?"),
                ("Hello , world ! How are you ?", "Hello, world! How are you?"),
                ("Bonjour ! Ça va ?", "Bonjour ! Ça va ?"),
                ("файл .env и .NET", "файл .env и .NET"),
                ("std::fs и 1..5", "std::fs и 1..5"),
                ("смайл :)", "смайл :)"),
                ("cd ..", "cd .."),
                ("цена 3.5 и 1,25", "цена 3.5 и 1,25"),
                ("ну, как бы, вот", "ну, как бы, вот"),
                ("эм, я думаю", "эм, я думаю"),
                ("a\r\nb\n\n\n\nc", "a\nb\n\nc"),
                ("10\u{A0}000 рублей", "10\u{A0}000 рублей"),
            ],
        );
    }

    #[test]
    fn capitals_after_sentences() {
        check(
            &DictationSettings::default(),
            &[
                ("Готово. дальше", "Готово. Дальше"),
                ("правда? да! конечно", "правда? Да! Конечно"),
                ("это 5 тыс. рублей", "это 5 тыс. рублей"),
                ("и т.д. и т.п. всё", "и т.д. и т.п. всё"),
                ("ул. ленина", "ул. ленина"),
                ("etc. and more", "etc. and more"),
                ("Купил. iPhone новый", "Купил. iPhone новый"),
                ("Сайт. example.com открой", "Сайт. example.com открой"),
                ("см. example.com. дальше", "см. example.com. дальше"),
                ("Готово.\nдальше", "Готово.\nДальше"),
                ("Ну... ладно", "Ну... ладно"),
            ],
        );
    }

    #[test]
    fn punctuation_off() {
        let s = with(|s| s.punctuation = false);
        check(
            &s,
            &[
                ("Привет, мир! Это 3.5% — кто-то сказал: «да».", "Привет мир Это 3.5% кто-то сказал да"),
                ("Don't stop, 1,25 is fine.", "Don't stop 1,25 is fine"),
                ("It’s well-known.", "It’s well-known"),
                ("да,нет", "да нет"),
                ("минус -5 градусов", "минус -5 градусов"),
                ("вызови f(x), потом .env", "вызови f(x) потом .env"),
                ("C++ и C#.", "C++ и C#"),
                ("открой https://a.b/c?d=1,2.", "открой https://a.b/c?d=1,2"),
                ("Раз.\nДва.", "Раз\nДва"),
                ("— …", ""),
                ("в 10:30, ровно", "в 10:30 ровно"),
            ],
        );
    }

    #[test]
    fn capitals_off() {
        let s = with(|s| s.capitalization = false);
        check(&s, &[("Привет. Как Дела", "привет. как дела"), ("Готово. дальше", "готово. дальше")]);
        let both = with(|s| {
            s.capitalization = false;
            s.punctuation = false;
        });
        check(&both, &[("Привет, Мир. NASA!", "привет мир nasa")]);
    }

    #[test]
    fn fillers() {
        let s = with(|s| s.remove_fillers = true);
        check(
            &s,
            &[
                ("Эм, привет", "Привет"),
                ("Э-э, ну я думаю", "Ну я думаю"),
                ("Я, эм, думаю", "Я думаю"),
                ("Я эм думаю", "Я думаю"),
                ("Я думаю, эм.", "Я думаю."),
                ("Я э-э-э... думаю", "Я думаю"),
                ("Я — эм — думаю", "Я — думаю"),
                ("Эммм м-м ммм да", "Да"),
                ("Мм, хорошо", "Хорошо"),
                ("Размер 5 мм, да", "Размер 5 мм, да"),
                ("Размер 5 мм", "Размер 5 мм"),
                ("в мм или см", "в мм или см"),
                ("буква э в слове", "буква э в слове"),
                ("Пирамида МММ", "Пирамида МММ"),
                ("Это эхо, эй", "Это эхо, эй"),
                ("эм", ""),
                ("Um, I think so", "I think so"),
                ("I, uh, think, um, so.", "I think so."),
                ("Uh-huh, the umbrella", "Uh-huh, the umbrella"),
                ("Eu tenho um carro", "Eu tenho um carro"),
                ("Wir gehen um acht", "Wir gehen um acht"),
                ("the ER doctor", "the ER doctor"),
                ("ну, как бы, типа like", "ну, как бы, типа like"),
            ],
        );
        let pt = with(|s| {
            s.remove_fillers = true;
            s.language = "pt".into();
        });
        check(&pt, &[("Um, dois, that", "Um, dois, that")]);
    }

    #[test]
    fn stutter() {
        let s = with(|s| s.remove_fillers = true);
        check(
            &s,
            &[
                ("Я я думаю", "Я думаю"),
                ("я, я, я думаю", "я думаю"),
                ("Я-я-я думаю", "Я думаю"),
                ("пошли в в магазин", "пошли в магазин"),
                ("the the house is", "the house is"),
                ("да да, очень очень", "да да, очень очень"),
                ("чуть-чуть, еле-еле, кто-то", "чуть-чуть, еле-еле, кто-то"),
                ("I had had that that day", "I had had that that day"),
                ("номер 5 5 5", "номер 5 5 5"),
                ("это я. Я думаю", "это я. Я думаю"),
                ("very very good and and nice", "very very good and nice"),
            ],
        );
    }

    #[test]
    fn commands_ru() {
        let s = with(|s| s.voice_commands = true);
        check(
            &s,
            &[
                ("Привет. Новая строка. Как дела?", "Привет.\nКак дела?"),
                ("Привет, новая строка, как дела", "Привет\nкак дела"),
                ("Привет новая строка", "Привет\n"),
                ("Новая строка.", "\n"),
                ("Конец. Новый абзац. Начало", "Конец.\n\nНачало"),
                ("Раз. С новой строки. Два", "Раз.\nДва"),
                ("встретимся завтра точка", "встретимся завтра."),
                ("привет, точка, как дела", "привет. Как дела"),
                ("Ты где, вопросительный знак.", "Ты где?"),
                ("Ты где вопросительный знак", "Ты где?"),
                ("Да, запятая, но нет", "Да, но нет"),
                ("Список, двоеточие, хлеб", "Список: хлеб"),
                ("Раз, точка с запятой, два", "Раз; два"),
                ("Раз. Точка. Новая строка. Два", "Раз.\nДва"),
                // Not commands
                ("Это новая строка", "Это новая строка"),
                ("Начни с новой строки", "Начни с новой строки"),
                ("новая строка кода не работает", "новая строка кода не работает"),
                ("Это болевая точка", "Это болевая точка"),
                ("Это точка", "Это точка"),
                ("Скажи где точка", "Скажи где точка"),
                ("точка зрения", "точка зрения"),
                ("поставь точку", "поставь точку"),
                ("тут нужна запятая.", "тут нужна запятая."),
                ("Большой восклицательный знак", "Большой восклицательный знак"),
                ("слова «новая строка» тут", "слова «новая строка» тут"),
            ],
        );
        check(&DictationSettings::default(), &[("Привет. Новая строка. Да", "Привет. Новая строка. Да")]);
    }

    #[test]
    fn commands_en() {
        let s = with(|s| s.voice_commands = true);
        check(
            &s,
            &[
                ("Hello, new line, how are you", "Hello\nhow are you"),
                ("Hello. New paragraph. Bye", "Hello.\n\nBye"),
                ("Hello new line", "Hello\n"),
                ("see you tomorrow full stop", "see you tomorrow."),
                ("Really, question mark.", "Really?"),
                ("Done. Period. next", "Done. Next"),
                ("it was a trial period", "it was a trial period"),
                ("we launched a new line", "we launched a new line"),
                ("a new line of products", "a new line of products"),
                ("this is a question mark", "this is a question mark"),
            ],
        );
    }

    #[test]
    fn press_enter_only_after_a_pause_at_the_end() {
        for (text, rest) in [
            ("Сделай деплой. Нажми энтер.", "Сделай деплой."),
            ("Сделай деплой, нажми Enter", "Сделай деплой"),
            ("Готово? Нажмите энтер!", "Готово?"),
            ("Run the tests. Press Enter.", "Run the tests."),
            ("Ship it, hit enter.", "Ship it"),
            ("Если что, пиши. Нажми энтер.", "Если что, пиши."),
            ("Нажми энтер.", ""),
            ("press enter", ""),
        ] {
            assert_eq!(split_submit(text), (rest, true), "{text}");
        }
        for text in [
            "Чтобы отправить, нажми энтер.",
            "Открой файл, а потом, нажми энтер",
            "Введи пароль и нажми энтер.",
            "To send it, press Enter.",
            "нажми энтер и подожди",
            "Нажми энтер. Подожди.",
            "Мне нажать энтер?",
            "Нажми энтер?",
            "Кнопка «нажми энтер»",
            "энтер",
            "",
        ] {
            assert_eq!(split_submit(text), (text, false), "{text}");
        }
    }

    #[test]
    fn dictated_signs_survive_punctuation_off() {
        let s = with(|s| {
            s.voice_commands = true;
            s.punctuation = false;
        });
        check(
            &s,
            &[
                ("Привет, точка, как дела?", "Привет. Как дела"),
                ("Привет. Новая строка. Как дела?", "Привет\nКак дела"),
            ],
        );
    }

    #[test]
    fn replacements() {
        let rules = [
            ("гитхаб", "GitHub"),
            ("тайп скрипт", "TypeScript"),
            ("скрипт", "script"),
            ("a", "b"),
            ("b", "a"),
            ("кто", "WHO"),
            ("it", "IT"),
            ("c++", "C++"),
            ("удали", ""),
            ("подпись", "С уважением,\nЭдди"),
            ("  ", "x"),
        ];
        let s = with(|s| {
            s.replacements = rules.iter().map(|(f, t)| Replacement { from: (*f).into(), to: (*t).into() }).collect();
        });
        check(
            &s,
            &[
                ("Залей на Гитхаб.", "Залей на GitHub."),
                ("ГИТХАБ, гитхаб", "GitHub, GitHub"),
                ("гитхабы и мойгитхаб", "гитхабы и мойгитхаб"),
                ("Тайп скрипт и скрипт", "TypeScript и script"),
                ("a b", "b a"),
                ("кто-то, кто", "кто-то, WHO"),
                ("it's it", "it's IT"),
                ("c++ рулит", "C++ рулит"),
                ("раз удали два", "раз два"),
                ("удали раз удали.", "раз."),
                ("подпись", "С уважением,\nЭдди"),
                ("«гитхаб»", "«GitHub»"),
                ("гитхаб_1", "гитхаб_1"),
            ],
        );
        // Last: after the switches, so the case of the result is the user's.
        let mut lower = s.clone();
        lower.capitalization = false;
        lower.punctuation = false;
        check(&lower, &[("Залей на Гитхаб.", "залей на GitHub")]);
    }

    #[test]
    fn long_text_is_fast() {
        let s = with(|s| {
            s.remove_fillers = true;
            s.voice_commands = true;
            s.replacements =
                (0..1000).map(|i| Replacement { from: format!("слово{i}"), to: format!("word{i}") }).collect();
        });
        let text = "Эм, слово7 идёт в в магазин, потом слово999. ".repeat(1500);
        let t = std::time::Instant::now();
        // One pass: a debug build on a busy Intel runner needs up to 3 s for it.
        let out = local(&text, &s);
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
        assert!(out.starts_with("Word7") || out.starts_with("word7"));
    }
}
