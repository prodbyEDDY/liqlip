//! The end of a dictation: into the active window (`paste::dictation`), into the shelf, into the
//! memory of "insert again".

use super::session::{error_text, lock, InsertEnd};
use crate::logx;
use crate::model::{DictationErrorCode, DictationInsert, HudKind, TargetInfo};
use crate::paste::dictation::{self as target, Outcome, Request};
use crate::store::SourceApp;
use parking_lot::Mutex;
use tauri::AppHandle;

/// The last dictated text; memory only, never written to disk or to the log.
static LAST: Mutex<Option<String>> = Mutex::new(None);

pub struct Text<'a> {
    pub text: &'a str,
    pub method: DictationInsert,
    pub restore_clipboard: bool,
    pub started_in: isize,
    /// "Press enter" was said at the end.
    pub submit: bool,
    /// The overlay can show a text that has nowhere to go; without it such a text is copied.
    pub card: bool,
}

pub fn remember(text: &str) {
    if text.trim().is_empty() {
        return;
    }
    *LAST.lock() = Some(text.to_string());
}

/// Blocking.
pub fn insert(app: &AppHandle, t: &Text<'_>, cancelled: &dyn Fn() -> bool) -> InsertEnd {
    if t.text.trim().is_empty() && !t.submit {
        // Only the space after pieces typed live: not worth an error or the clipboard.
        insert_live(app, t, cancelled);
        return InsertEnd::Done;
    }
    let outcome = if let Some(missed) = nowhere(t) {
        missed
    } else {
        target::insert(app, &request(t, false, cancelled))
    };
    end(outcome, t)
}

/// In place of `selected`, the selection of the window the session was started in. Blocking.
pub fn over(app: &AppHandle, t: &Text<'_>, selected: &str, cancelled: &dyn Fn() -> bool) -> InsertEnd {
    let outcome = if let Some(missed) = nowhere(t) {
        missed
    } else {
        crate::paste::selection::replace(app, t.started_in, selected, t.text, t.restore_clipboard, !t.card, cancelled)
    };
    end(outcome, t)
}

/// Not worth trying: the screen is locked, or there is no field under the caret, where a paste
/// would be accepted and lost.
fn nowhere(t: &Text<'_>) -> Option<Outcome> {
    let locked = lock::is_locked();
    if !locked && (t.text.trim().is_empty() || !crate::paste::editable::nowhere()) {
        return None;
    }
    // Nobody sees a card behind the lock screen.
    let copied = (locked || !t.card) && crate::paste::copy_text(t.text).is_ok();
    Some(Outcome::NotInserted { copied })
}

/// Not for the document: onto the clipboard at once.
pub fn copied(t: &Text<'_>) -> InsertEnd {
    end(Outcome::NotInserted { copied: crate::paste::copy_text(t.text).is_ok() }, t)
}

/// How long a card stays for a text of this length when nobody touches it.
pub fn reading_ms(text: &str) -> u64 {
    (12_000 + text.chars().count() as u64 * 50).min(60_000)
}

fn end(outcome: Outcome, t: &Text<'_>) -> InsertEnd {
    use DictationErrorCode::{Elevated, InsertFailed};
    logx::warn("dictation", &format!("insert: {outcome:?}, {} characters", t.text.chars().count()));
    match outcome {
        Outcome::NotInserted { copied: false } | Outcome::Elevated { copied: false } if t.card && !t.text.trim().is_empty() => {
            InsertEnd::Shown { ms: reading_ms(t.text) }
        }
        Outcome::Inserted | Outcome::Cancelled => InsertEnd::Done,
        Outcome::NotInserted { copied: true } => InsertEnd::Copied(InsertFailed),
        Outcome::NotInserted { copied: false } => InsertEnd::Failed(InsertFailed),
        Outcome::Elevated { copied: true } => InsertEnd::Copied(Elevated),
        Outcome::Elevated { copied: false } => InsertEnd::Failed(Elevated),
    }
}

/// A piece of the live text while the user is speaking. `false`: not delivered, nothing copied.
pub fn insert_live(app: &AppHandle, t: &Text<'_>, cancelled: &dyn Fn() -> bool) -> bool {
    !lock::is_locked() && target::insert(app, &request(t, true, cancelled)) == Outcome::Inserted
}

fn request<'a>(t: &'a Text<'a>, live: bool, cancelled: &'a dyn Fn() -> bool) -> Request<'a> {
    Request {
        text: t.text,
        method: t.method,
        restore_clipboard: t.restore_clipboard,
        started_in: t.started_in,
        live,
        submit: t.submit && !live,
        copy_missed: !t.card,
        cancelled,
    }
}

/// The text as a record of the shelf, by the rules of a copy made in the target app (ignored
/// apps, secret patterns, switched-off types); nothing while recording is paused. Blocking.
pub fn keep(app: &AppHandle, text: &str, target: Option<TargetInfo>) {
    if crate::capture::status(app).paused_until.is_some() {
        return;
    }
    let source = target.filter(|t| !t.exe.is_empty()).map(|t| SourceApp { exe: t.exe, name: t.name });
    if let Err(e) = crate::capture::store_text(app, text, source) {
        logx::warn("dictation", &format!("not stored: {e}"));
    }
}

/// "Insert the last dictation again". Blocking.
pub fn repeat(app: &AppHandle) -> Result<(), String> {
    let s = crate::settings::get(app).dictation;
    if !s.enabled {
        return Err("invalid: dictation is off".into());
    }
    let text = LAST.lock().clone().ok_or("not_found: nothing was dictated yet")?;
    let text = with_trailing_space(text, s.trailing_space);
    let t = Text { text: &text, method: s.insert, restore_clipboard: s.restore_clipboard, started_in: 0, submit: false, card: false };
    match insert(app, &t, &|| false) {
        InsertEnd::Done | InsertEnd::Shown { .. } => Ok(()), // no card is asked for here
        InsertEnd::Copied(code) => {
            let kind = if code == DictationErrorCode::Elevated { HudKind::Elevated } else { HudKind::Copied };
            crate::picker::hud::show(app, kind, None);
            Err(error_text(code))
        }
        InsertEnd::Failed(code) => Err(error_text(code)),
    }
}

/// So that the next dictation, or the next typed word, does not stick to this one.
pub fn with_trailing_space(mut text: String, on: bool) -> String {
    if on && !text.is_empty() && !text.ends_with(char::is_whitespace) {
        text.push(' ');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_stays_longer_but_not_forever() {
        assert_eq!(reading_ms(""), 12_000);
        assert_eq!(reading_ms(&"я".repeat(100)), 17_000);
        assert_eq!(reading_ms(&"я".repeat(20_000)), 60_000);
    }

    #[test]
    fn one_trailing_space_and_none_after_a_line_break() {
        assert_eq!(with_trailing_space("Привет.".into(), true), "Привет. ");
        assert_eq!(with_trailing_space("Привет. ".into(), true), "Привет. ");
        assert_eq!(with_trailing_space("Привет\n".into(), true), "Привет\n");
        assert_eq!(with_trailing_space("Привет".into(), false), "Привет");
        assert_eq!(with_trailing_space(String::new(), true), "");
    }
}
