//! What was typed just now, against the snippet keywords — pure, no Win32 (ARCHITECTURE §6.10).
//! `native.rs` feeds it one key at a time; it answers "this key completed a keyword".
//!
//! The memory is a handful of characters (the longest keyword and the one before it), it never
//! leaves this struct and is dropped by anything that may have moved the caret.

/// The keyboard layouts a key is read in: the active one and up to three other installed ones.
pub const LAYOUTS: usize = 4;
pub const KEYWORD_MIN: usize = 2;
pub const KEYWORD_MAX: usize = 32;

/// One typed character: `chars[0]` as it appeared, the rest as the same key gives it in the other
/// installed layouts (always in the same order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typed {
    pub chars: [Option<char>; LAYOUTS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Char(Typed),
    Backspace,
    /// The caret may be anywhere now: Enter, Tab, an arrow, a shortcut, a click, another window.
    Break,
}

/// A keyword has just been typed in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub snippet: i64,
    /// Characters to erase before the text goes in.
    pub erase: u32,
}

struct Keyword {
    snippet: i64,
    chars: Vec<char>,
}

#[derive(Default)]
pub struct Engine {
    keywords: Vec<Keyword>,
    /// The longest keyword and the character before it.
    keep: usize,
    typed: Vec<Typed>,
}

/// Letters are compared without case: Caps Lock must not matter.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// A keyword starts with a sign (`!sig`, `;адрес`), so ordinary words never turn into a snippet.
/// The same rule as `keywordIssue` in `src/lib/snippets/keyword.ts`.
pub fn usable(keyword: &str) -> bool {
    let n = keyword.chars().count();
    (KEYWORD_MIN..=KEYWORD_MAX).contains(&n)
        && !keyword.chars().any(|c| c.is_whitespace() || c.is_control())
        && keyword.chars().next().is_some_and(|c| !c.is_alphanumeric())
}

/// Where a keyword may start: after a space, an opening bracket or a quote — not inside a path,
/// an address or a word.
fn opens(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{' | '<' | '"' | '\'' | '«' | '“' | '„'))
}

impl Engine {
    pub fn set_keywords(&mut self, list: &[(i64, String)]) {
        self.keywords = list
            .iter()
            .filter(|(_, k)| usable(k))
            .map(|(id, k)| Keyword { snippet: *id, chars: k.chars().map(fold).collect() })
            .collect();
        self.keep = self.keywords.iter().map(|k| k.chars.len() + 1).max().unwrap_or(0);
        self.typed.clear();
    }

    pub fn reset(&mut self) {
        self.typed.clear();
    }

    pub fn stroke(&mut self, s: Stroke) -> Option<Hit> {
        match s {
            Stroke::Break => self.typed.clear(),
            Stroke::Backspace => {
                self.typed.pop();
            }
            Stroke::Char(t) => {
                if self.typed.len() >= self.keep.max(1) {
                    self.typed.remove(0);
                }
                self.typed.push(t);
                if let Some(hit) = self.hit() {
                    self.typed.clear();
                    return Some(hit);
                }
            }
        }
        None
    }

    fn hit(&self) -> Option<Hit> {
        self.keywords
            .iter()
            .filter(|k| self.ends_with(&k.chars))
            .max_by_key(|k| k.chars.len())
            .map(|k| Hit { snippet: k.snippet, erase: k.chars.len() as u32 })
    }

    fn ends_with(&self, word: &[char]) -> bool {
        self.typed.len() >= word.len() && self.matches(self.typed.len() - word.len(), word)
    }

    /// `word` is what was typed from `start` on, as it looks or as the keys read in one of the
    /// other layouts.
    fn matches(&self, start: usize, word: &[char]) -> bool {
        let before = start.checked_sub(1).and_then(|i| self.typed[i].chars[0]);
        let same = |layout: usize| {
            self.typed[start..].iter().zip(word).all(|(t, w)| t.chars[layout].map(fold) == Some(*w))
        };
        // In another layout the first key must give a sign too: `;` is the letter "ж" on a Russian
        // keyboard, and `;bk` would fire inside the word "жил".
        let sign = self.typed[start].chars[0].is_some_and(|c| !c.is_alphanumeric());
        opens(before) && (same(0) || (sign && (1..LAYOUTS).any(same)))
    }

    /// The beginning of a keyword is on the screen: a click now would move the caret away from it.
    pub fn partial(&self) -> bool {
        (0..self.typed.len()).any(|start| {
            let n = self.typed.len() - start;
            self.keywords.iter().any(|k| k.chars.len() > n && self.matches(start, &k.chars[..n]))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = "`qwertyuiop[]asdfghjkl;'zxcvbnm,./!@# ()\"1";
    const RU: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю.!\"№ ()Э1";

    fn other(c: char, from: &str, to: &str) -> Option<char> {
        from.chars().position(|x| x == c).and_then(|i| to.chars().nth(i))
    }

    fn en(c: char) -> Stroke {
        Stroke::Char(Typed { chars: [Some(c), other(fold(c), EN, RU), None, None] })
    }

    fn ru(c: char) -> Stroke {
        Stroke::Char(Typed { chars: [Some(c), other(fold(c), RU, EN), None, None] })
    }

    fn engine(words: &[&str]) -> Engine {
        let mut e = Engine::default();
        e.set_keywords(&words.iter().enumerate().map(|(i, w)| (i as i64 + 1, w.to_string())).collect::<Vec<_>>());
        e
    }

    /// Snippet ids that fired while typing `text`.
    fn typed(e: &mut Engine, text: &str, key: fn(char) -> Stroke) -> Vec<i64> {
        text.chars().filter_map(|c| e.stroke(key(c))).map(|h| h.snippet).collect()
    }

    #[test]
    fn fires_on_the_last_character() {
        let mut e = engine(&["!sig"]);
        assert_eq!(typed(&mut e, "hello !si", en), Vec::<i64>::new());
        assert_eq!(e.stroke(en('g')), Some(Hit { snippet: 1, erase: 4 }));
        assert_eq!(typed(&mut e, "g", en), Vec::<i64>::new(), "once");
        assert_eq!(typed(&mut e, " !SIG", en), vec![1], "Caps Lock");
        assert_eq!(typed(&mut e, " (!sig", en), vec![1]);
    }

    #[test]
    fn not_inside_a_word_or_an_address() {
        let mut e = engine(&["!sig", "/etc"]);
        assert_eq!(typed(&mut e, "wow!sig", en), Vec::<i64>::new());
        assert_eq!(typed(&mut e, " c:/etc", en), Vec::<i64>::new());
        assert_eq!(typed(&mut e, " /etc", en), vec![2]);
        // The character before a full-length keyword is still known.
        let mut e = engine(&["!s"]);
        assert_eq!(typed(&mut e, "abcdefa!s", en), Vec::<i64>::new());
    }

    #[test]
    fn works_in_the_other_layout() {
        let mut e = engine(&["!sig", "!адрес"]);
        assert_eq!(typed(&mut e, "привет !ышп", ru), vec![1]);
        assert_eq!(typed(&mut e, " !flhtc", en), vec![2]);
        assert_eq!(typed(&mut e, " !адрес", ru), vec![2]);
    }

    #[test]
    fn an_ordinary_word_never_fires() {
        // The keys of ";bk" are the word "жил".
        let mut e = engine(&[";bk"]);
        assert_eq!(typed(&mut e, "он жил", ru), Vec::<i64>::new());
        assert_eq!(typed(&mut e, " ;bk", en), vec![1]);
        assert!(!usable("sig") && !usable("1st") && !usable("адрес"));
        assert!(!usable("!") && !usable("") && !usable("!a b") && !usable(&format!("!{}", "a".repeat(32))));
        assert!(usable("!sig") && usable(";;") && usable(":)") && usable("ё!") == false);
        let mut e = engine(&["sig"]);
        assert_eq!(typed(&mut e, " sig", en), Vec::<i64>::new(), "an unusable keyword is left out");
    }

    #[test]
    fn backspace_and_breaks() {
        let mut e = engine(&["!sig"]);
        typed(&mut e, "!sx", en);
        e.stroke(Stroke::Backspace);
        assert_eq!(typed(&mut e, "ig", en), vec![1]);
        typed(&mut e, "!si", en);
        e.stroke(Stroke::Break);
        assert_eq!(typed(&mut e, "g", en), Vec::<i64>::new());
        for _ in 0..5 {
            e.stroke(Stroke::Backspace);
        }
        assert_eq!(typed(&mut e, "!sig", en), vec![1]);
    }

    #[test]
    fn partial_only_while_a_keyword_is_being_typed() {
        let mut e = engine(&["!sig"]);
        assert!(!e.partial());
        typed(&mut e, "a ", en);
        assert!(!e.partial());
        typed(&mut e, "!", en);
        assert!(e.partial());
        typed(&mut e, "s", en);
        assert!(e.partial());
        typed(&mut e, "x", en);
        assert!(!e.partial());
        let mut e = engine(&["!sig"]);
        typed(&mut e, " !ы", ru);
        assert!(e.partial(), "in the other layout too");
    }

    #[test]
    fn the_memory_is_short() {
        let mut e = engine(&["!sig"]);
        typed(&mut e, &"q".repeat(500), en);
        assert_eq!(e.typed.len(), 5);
        let mut e = engine(&[]);
        typed(&mut e, "secret", en);
        assert!(e.typed.len() <= 1);
    }
}
