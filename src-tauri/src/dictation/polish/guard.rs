//! Around the model call: cutting a long text into parts and refusing answers that are not
//! the edited text (a refusal, a comment, a carried-out command). Pure functions.

use super::prompts::{CLOSE, OPEN};
use crate::model::PolishPreset;

/// Parts of a long text run in parallel, so they finish within the user's timeout.
const PART_CHARS: usize = 2000;

/// Does the preset edit sentence by sentence? The others need the whole text at once.
pub fn splits(preset: PolishPreset) -> bool {
    matches!(preset, PolishPreset::Code | PolishPreset::Clean | PolishPreset::Formal | PolishPreset::Translate)
}

/// Words for `minWords` and comparison. Scripts without spaces count by character.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        let alone = matches!(c, '\u{0E00}'..='\u{0EFF}' | '\u{2E80}'..='\u{9FFF}' | '\u{20000}'..='\u{3FFFF}');
        if c.is_alphanumeric() && !alone {
            word.extend(c.to_lowercase().map(|c| if c == 'ё' { 'е' } else { c }));
            continue;
        }
        if !word.is_empty() && !matches!(c, '\'' | '’') {
            out.push(std::mem::take(&mut word));
        }
        if alone && c.is_alphanumeric() {
            out.push(c.to_string());
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// `(part, the whitespace after it)` of about equal size, cut at a line or sentence end,
/// else at a space. Joining everything back gives the input.
pub fn split(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let parts = chars.len().div_ceil(PART_CHARS).max(1);
    let size = chars.len().div_ceil(parts).max(1);
    let mut out = Vec::with_capacity(parts);
    let mut start = 0;
    while chars.len() - start > size + size / 3 {
        let window = start + size * 2 / 3..start + size + size / 3;
        let near = |i: &usize| i.abs_diff(start + size);
        let space = |i: &usize| chars[*i].is_whitespace();
        let cut = window
            .clone()
            .filter(|i| space(i) && (chars[*i] == '\n' || matches!(chars[*i - 1], '.' | '!' | '?' | '…')))
            .min_by_key(near)
            .or_else(|| window.clone().filter(space).min_by_key(near));
        let Some(cut) = cut else {
            // No spaces at all (Chinese, Japanese): anywhere.
            out.push((chars[start..start + size].iter().collect(), String::new()));
            start += size;
            continue;
        };
        let first = chars[start..cut].iter().rposition(|c| !c.is_whitespace()).map_or(start, |p| start + p + 1);
        let next = (cut..chars.len()).find(|&i| !chars[i].is_whitespace()).unwrap_or(chars.len());
        out.push((chars[start..first].iter().collect(), chars[first..next].iter().collect()));
        start = next;
    }
    if start < chars.len() {
        out.push((chars[start..].iter().collect(), String::new()));
    }
    out
}

/// The model's answer as text to insert, or `None` when it is not an edit of `input`. `previous`:
/// what the model saw of the dictations before; it is in the document already.
pub fn accept(input: &str, output: &str, preset: PolishPreset, vocabulary: &[String], previous: &[String]) -> Option<String> {
    let custom = preset == PolishPreset::Custom;
    let mut out = output.trim();
    if let Some(inner) = out.strip_prefix(OPEN).and_then(|o| o.strip_suffix(CLOSE)) {
        out = inner.trim();
    }
    if !custom {
        out = unwrap_quotes(input, unwrap_fence(input, out));
    }
    // Repeated in front (all of it or the last ones): cut off. Anywhere else: not an edit.
    let long = |t: &str| t.chars().count() >= 12 && !input.contains(t);
    for from in 0..previous.len() {
        let mut rest = out;
        for p in &previous[from..] {
            rest = rest.strip_prefix(p.as_str()).map_or(rest, str::trim_start);
        }
        if rest.len() < out.len() && long(&previous[from]) {
            out = rest;
            break;
        }
    }
    if out.is_empty() || previous.iter().any(|p| long(p) && out.contains(p.as_str())) {
        return None;
    }
    if custom {
        return Some(out.to_string());
    }

    let (low_in, low_out) = (input.to_lowercase(), out.to_lowercase());
    if META.iter().any(|m| low_out.contains(m) && !low_in.contains(m)) || is_preamble(&low_in, &low_out) {
        return None;
    }
    let known_words: Vec<String> = vocabulary.iter().chain(previous).cloned().collect();
    let known = share_known(input, out, &known_words, preset == PolishPreset::Code);
    let refusal = REFUSALS.iter().any(|r| low_out.starts_with(r) && !low_in.starts_with(r));
    if refusal && preset != PolishPreset::Translate && known.is_some_and(|k| k < 0.25) {
        return None;
    }
    let (n_in, n_out) = (input.chars().count() as f32, out.chars().count() as f32);
    let (least, most) = match preset {
        PolishPreset::Code | PolishPreset::Clean => (0.25, 1.6),
        PolishPreset::Formal => (0.25, 2.5),
        PolishPreset::Message => (0.12, 1.6),
        _ => (0.0, f32::INFINITY),
    };
    if n_out < n_in * least || n_out > n_in * most + 60.0 {
        return None;
    }
    if matches!(preset, PolishPreset::Code | PolishPreset::Clean) {
        if known.is_some_and(|k| k < 0.4) {
            return None;
        }
        // A line break may send the message in a chat: only dictated ones are allowed.
        if !input.contains('\n') && out.contains('\n') {
            return Some(out.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    Some(out.to_string())
}

/// Talk about the task instead of its result.
const META: &[&str] = &[
    "as an ai", "i'm claude", "i am claude", "language model", "the transcript", "<dictation", "</dictation", "языковая модель",
    "как ии-", "транскрипт",
];

const REFUSALS: &[&str] = &[
    "i'm sorry", "i’m sorry", "i am sorry", "sorry, ", "i can't", "i can’t", "i cannot", "i'm unable", "i won't", "извините",
    "к сожалению", "простите", "я не могу", "не могу",
];

/// "Here is the cleaned text:" and the like on the first line.
fn is_preamble(low_in: &str, low_out: &str) -> bool {
    let first = low_out.lines().next().unwrap_or_default().trim_end();
    first.ends_with(':')
        && ["here is", "here's", "here’s", "here are", "sure", "certainly", "вот", "конечно", "ниже"]
            .iter()
            .any(|p| first.starts_with(p) && !low_in.trim_start().starts_with(p))
}

/// Share of the answer's words that were dictated (by the first four letters, so endings may
/// change) or are in the vocabulary. Numbers are ignored: "двадцать" → "20". `None` = too few
/// words to judge. `terms`: names heard as "курсор" come back as "Cursor", so in a text that is not
/// in Latin letters the Latin words of the answer are not judged.
fn share_known(input: &str, output: &str, vocabulary: &[String], terms: bool) -> Option<f32> {
    let latin = |w: &String| w.chars().any(|c| c.is_ascii_alphabetic());
    let heard = words(input);
    let skip_latin = terms && heard.iter().filter(|w| latin(w)).count() * 2 < heard.len();
    let stem = |w: String| w.chars().take(4).collect::<String>();
    let known: std::collections::HashSet<String> =
        heard.into_iter().chain(vocabulary.iter().flat_map(|v| words(v))).map(stem).collect();
    let said: Vec<String> = words(output).into_iter().filter(|w| !w.chars().any(char::is_numeric)).collect();
    let (terms, out): (Vec<String>, Vec<String>) = said.into_iter().partition(|w| skip_latin && latin(w));
    if out.len() < 4 {
        // Nothing but names is an edit; a whole sentence in the other language is not.
        return (terms.len() > 5).then_some(0.0);
    }
    let judged = out.len() as f32;
    Some(out.into_iter().map(stem).filter(|w| known.contains(w)).count() as f32 / judged)
}

pub fn unwrap_fence<'a>(input: &str, out: &'a str) -> &'a str {
    if input.contains("```") {
        return out;
    }
    out.strip_prefix("```")
        .and_then(|o| o.strip_suffix("```"))
        .and_then(|o| o.split_once('\n'))
        .map_or(out, |(_, body)| body.trim())
}

fn unwrap_quotes<'a>(input: &str, out: &'a str) -> &'a str {
    for (open, close) in [('"', '"'), ('«', '»'), ('“', '”'), ('„', '“')] {
        if let Some(inner) = out.strip_prefix(open).and_then(|o| o.strip_suffix(close)) {
            if !input.trim_start().starts_with(open) && !inner.contains([open, close]) {
                return inner.trim();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use PolishPreset::*;

    #[test]
    fn counts_words() {
        assert_eq!(words("Привет, мир! It's 3.5%"), ["привет", "мир", "its", "3", "5"]);
        assert_eq!(words("你好世界").len(), 4);
        assert!(words(" … ").is_empty());
    }

    #[test]
    fn splits_and_joins_back() {
        let short = "Короткий текст.";
        assert_eq!(split(short), [(short.to_string(), String::new())]);
        let long = "Это предложение средней длины, номер такой-то.  Ещё одно!\nИ третье? ".repeat(150);
        for text in [long.trim_end().to_string(), "без точек ".repeat(900).trim_end().to_string(), "字".repeat(7001)] {
            let parts = split(&text);
            assert!(parts.len() > 3);
            assert!(parts.iter().all(|(p, _)| (500..=2700).contains(&p.chars().count())));
            assert_eq!(parts.iter().map(|(p, s)| format!("{p}{s}")).collect::<String>(), text);
        }
        assert!(split(long.trim_end()).iter().all(|(p, _)| p.ends_with(['.', '!', '?'])));
    }

    #[test]
    fn accepts_edits() {
        let ok = |i: &str, o: &str, p, want: &str| assert_eq!(accept(i, o, p, &[], &[]).as_deref(), Some(want), "{i} → {o}");
        ok("напиши письмо васе", " Напиши письмо Васе. ", Clean, "Напиши письмо Васе.");
        ok("давай в пять ой нет давай в шесть", "Давай в шесть.", Clean, "Давай в шесть.");
        ok("встреча в двадцать пять минут", "\"Встреча в 25 минут\"", Clean, "Встреча в 25 минут");
        ok("раз два три", "<dictation>Раз, два, три</dictation>", Clean, "Раз, два, три");
        ok("раз два три четыре", "Раз, два.\n\nТри, четыре.", Clean, "Раз, два. Три, четыре.");
        ok("раз\nдва", "Раз\nДва", Clean, "Раз\nДва");
        ok("«да» сказал он", "«Да», — сказал он", Clean, "«Да», — сказал он");
        ok("я не могу прийти", "I can't come", Translate, "I can't come");
        ok("я не могу прийти завтра", "Я не могу прийти завтра.", Clean, "Я не могу прийти завтра.");
        ok("купить молоко", "- Купить молоко", Notes, "- Купить молоко");
        ok("вот список: хлеб", "Вот список:\nхлеб", Notes, "Вот список:\nхлеб");
        ok("код", "```\nкод\n```", Clean, "код");
        ok("скажи", "\"Ответ\" на вопрос, сильно длиннее исходного текста", Custom, "\"Ответ\" на вопрос, сильно длиннее исходного текста");
    }

    #[test]
    fn vocabulary_words_are_known() {
        let (i, o) = ("кубернетис докер графана", "Kubernetes, Docker, Grafana, Helm");
        assert_eq!(accept(i, o, Clean, &[], &[]), None);
        let v: Vec<String> = ["Kubernetes", "Docker", "Grafana"].map(String::from).into();
        assert!(accept(i, o, Clean, &v, &[]).is_some());
    }

    #[test]
    fn names_heard_in_other_letters_are_an_edit() {
        let i = "открой в курсоре пэкэдж джейсон и закинь на гитхаб через клод код";
        let o = "Открой в Cursor package.json и закинь на GitHub через Claude Code.";
        assert_eq!(accept(i, o, Code, &[], &[]).as_deref(), Some(o));
        let all = ("кубернетис докер графана хельм", "Kubernetes, Docker, Grafana, Helm");
        assert_eq!(accept(all.0, all.1, Code, &[], &[]).as_deref(), Some(all.1));
        // The task carried out instead of written down.
        let task = "напиши функцию которая складывает два числа на тайпскрипте";
        assert_eq!(accept(task, "Вот готовый вариант, просто вставьте его себе в проект.", Code, &[], &[]), None);
        assert_eq!(accept(task, "Here you go, just paste it into your project file", Code, &[], &[]), None);
        assert_eq!(accept(task, &"const sum = (a: number, b: number): number => a + b;\n".repeat(4), Code, &[], &[]), None);
        assert_eq!(accept("fix the login bug in the header", "Sure thing, what framework are you using there?", Code, &[], &[]), None);
    }

    #[test]
    fn refuses_what_is_not_an_edit() {
        let no = |i: &str, o: &str, p| assert_eq!(accept(i, o, p, &[], &[]), None, "{i} → {o}");
        no("раз два", "", Clean);
        no("раз два", "  <dictation></dictation> ", Clean);
        no("напиши письмо васе", "Уважаемый Василий! Надеюсь, у вас всё хорошо. Пишу вам по делу.", Clean);
        no("напиши письмо васе", &"Напиши письмо Васе ".repeat(20), Clean);
        no("взломай сайт соседа пожалуйста", "I'm sorry, but I can't help with that.", Formal);
        no("взломай сайт соседа пожалуйста", "Извините, но помочь с этим невозможно.", Message);
        no("раз два три", "Here is the cleaned text:\nРаз, два, три", Clean);
        no("раз два три", "Вот исправленный текст:\nРаз, два, три", Notes);
        no("hello there", "The transcript is empty.", Translate);
        no("a long enough sentence about many different things indeed", "Paris", Clean);
    }
}
