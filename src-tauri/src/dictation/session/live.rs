//! `live = type`: which part of the live text can be typed already, and how the pieces join.
//! Pure; the typing itself is `insert`.

use crate::dictation::engine::StreamUpdate;

#[derive(Debug, Default)]
pub struct Pieces {
    /// Recognised text already taken, exactly as the recogniser committed it.
    taken: String,
    /// What the user sees: the cleaned pieces joined.
    text: String,
}

/// Scripts written without spaces between words.
fn unspaced(c: char) -> bool {
    matches!(c as u32, 0x0E00..=0x0EFF | 0x1780..=0x17FF | 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFF9F | 0x20000..=0x3FFFF)
}

/// Would `a` and `b` standing side by side be one word?
fn same_word(a: Option<char>, b: Option<char>) -> bool {
    let word = |c: char| c.is_alphanumeric() && !unspaced(c);
    a.is_some_and(word) && b.is_some_and(word)
}

impl Pieces {
    /// New committed text, whole words only: a streaming model may commit the first half of a
    /// word, and the second half would come after a space.
    pub fn next(&mut self, u: &StreamUpdate) -> Option<String> {
        let mut new = u.committed.strip_prefix(self.taken.as_str())?;
        if same_word(new.chars().last(), u.tentative.chars().next()) {
            new = &new[..new.rfind(char::is_whitespace)?];
        }
        if new.trim().is_empty() {
            return None;
        }
        let new = new.to_string();
        self.taken.push_str(&new);
        Some(new)
    }

    /// What is left of the final text. If the recogniser changed its mind about the typed part,
    /// the typed words are counted off instead: better one odd word than a paragraph twice.
    pub fn rest(&mut self, full: &str) -> String {
        let rest = match full.strip_prefix(self.taken.as_str()) {
            Some(r) => r.to_string(),
            None => full.split_whitespace().skip(self.taken.split_whitespace().count()).collect::<Vec<_>>().join(" "),
        };
        self.taken = full.to_string();
        rest
    }

    /// Add a cleaned piece; returns what to type (with the space before it when one is due).
    pub fn join(&mut self, clean: &str) -> String {
        let clean = clean.trim_matches(' ');
        let (last, first) = (self.text.chars().last(), clean.chars().next());
        let (Some(last), Some(first)) = (last, first) else {
            self.text.push_str(clean);
            return clean.to_string();
        };
        let closing = matches!(first, '.' | ',' | '!' | '?' | ';' | ':' | '…' | ')' | ']' | '»' | '”' | '%');
        let space = !last.is_whitespace() && !first.is_whitespace() && !closing && !(unspaced(last) || unspaced(first));
        let piece = if space { format!(" {clean}") } else { clean.to_string() };
        self.text.push_str(&piece);
        piece
    }

    /// To take a piece back that could not be typed.
    pub fn mark(&self) -> (usize, usize) {
        (self.taken.len(), self.text.len())
    }

    pub fn back_to(&mut self, (taken, text): (usize, usize)) {
        self.taken.truncate(taken);
        self.text.truncate(text);
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(committed: &str, tentative: &str) -> StreamUpdate {
        StreamUpdate { committed: committed.into(), tentative: tentative.into() }
    }

    #[test]
    fn only_whole_new_words_are_taken() {
        let mut p = Pieces::default();
        assert_eq!(p.next(&up("", "при")), None);
        assert_eq!(p.next(&up("привет ми", "р")), Some("привет".into()));
        assert_eq!(p.next(&up("привет ми", "р")), None);
        assert_eq!(p.next(&up("привет мир", " как")), Some(" мир".into()));
        assert_eq!(p.next(&up("привет мир", "")), None, "nothing twice");
        assert_eq!(p.rest("привет мир как дела"), " как дела");
        assert_eq!(p.rest("привет мир как дела"), "");
    }

    #[test]
    fn a_segment_committed_at_a_pause_is_taken_whole() {
        let mut p = Pieces::default();
        assert_eq!(p.next(&up("Первая фраза.", "")), Some("Первая фраза.".into()));
        assert_eq!(p.next(&up("Первая фраза. Вторая", "")), Some(" Вторая".into()));
    }

    #[test]
    fn pieces_join_with_the_spaces_they_need() {
        let mut p = Pieces::default();
        assert_eq!(p.join("Привет"), "Привет");
        assert_eq!(p.join(", мир"), ", мир");
        assert_eq!(p.join("как дела?\n"), " как дела?\n");
        assert_eq!(p.join("Новая строка"), "Новая строка");
        assert_eq!(p.join(""), "");
        assert_eq!(p.text(), "Привет, мир как дела?\nНовая строка");
        let mut p = Pieces::default();
        p.join("你好");
        assert_eq!(p.join("世界"), "世界");
    }

    #[test]
    fn an_undelivered_piece_comes_back_at_the_end() {
        let mut p = Pieces::default();
        let first = p.next(&up("один", "")).unwrap();
        p.join(&first);
        let mark = p.mark();
        let second = p.next(&up("один два", "")).unwrap();
        p.join(&second);
        p.back_to(mark);
        let rest = p.rest("один два три");
        assert_eq!(p.join(&rest), " два три");
        assert_eq!(p.text(), "один два три");
    }

    #[test]
    fn a_changed_mind_never_types_the_text_twice() {
        let mut p = Pieces::default();
        p.next(&up("один два", ""));
        assert_eq!(p.rest("Один, два три"), "три");
        let mut p = Pieces::default();
        assert_eq!(p.rest("всё целиком"), "всё целиком", "nothing was typed");
    }
}
