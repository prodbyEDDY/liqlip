//! The selected text of the window in front, and another text in its place (docs/dictation.md §3.9).
//!
//! No system API gives the selection of every app, so the app is asked to copy it: save the
//! clipboard ([`keep`]), press the copy keys, read, put the clipboard back. The history does not see
//! any of it ([`Quiet`]).

use super::dictation::{self, Delivery, Outcome, Request};
use super::flow::{self, Miss};
use super::{focus, input, keep, writer};
use crate::capture::{self, Quiet};
use crate::model::DictationInsert;
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// How long an app may take to copy; after that it is asked whether it is alive, once.
const COPY_WAIT: Duration = Duration::from_millis(600);
const STEP: Duration = Duration::from_millis(10);
/// Apps empty the clipboard first and fill it format by format.
const FILL: Duration = Duration::from_millis(20);
const MODIFIERS_WAIT: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoSelection {
    /// Nothing is selected, or it is not text.
    Empty,
    /// The window is not in front, or takes no text.
    NoWindow,
    /// An administrator window: Windows blocks synthetic input there.
    Elevated,
}

/// The selected text of `hwnd`, exactly as the app copies it. Blocking (≤ 4 s, usually 50 ms).
pub(crate) fn read(app: &AppHandle, hwnd: isize, restore_clipboard: bool) -> Result<String, NoSelection> {
    let _serial = flow::serial();
    copy(app, hwnd, restore_clipboard)
}

/// Put `text` over `selected`, which must still be selected in `hwnd`: the user may have clicked
/// elsewhere while the model was writing. Otherwise nothing is pasted
/// (`copy_missed`: the text is left on the clipboard). Blocking.
pub(crate) fn replace(
    app: &AppHandle,
    hwnd: isize,
    selected: &str,
    text: &str,
    restore_clipboard: bool,
    copy_missed: bool,
    cancelled: &dyn Fn() -> bool,
) -> Outcome {
    let _serial = flow::serial();
    let copied = || copy_missed && super::copy_text(text).map_err(|e| crate::logx::warn("paste", &e)).is_ok();
    #[cfg(native)]
    input::wait_released(&input::MODIFIERS, MODIFIERS_WAIT);
    #[cfg(not(native))]
    let _ = MODIFIERS_WAIT;
    if cancelled() {
        return Outcome::Cancelled;
    }
    match copy(app, hwnd, restore_clipboard) {
        Ok(now) if now == selected => {}
        Err(NoSelection::Elevated) => return Outcome::Elevated { copied: copied() },
        _ => return Outcome::NotInserted { copied: copied() },
    }
    let Some(target) = focus::dictation_target(app, hwnd) else { return Outcome::NotInserted { copied: copied() } };
    if cancelled() {
        return Outcome::Cancelled;
    }
    // Always a paste: a typed line break is Enter, and in a chat Enter sends.
    let request = Request { text, method: DictationInsert::Paste, restore_clipboard, started_in: hwnd, live: false, submit: false, copy_missed, cancelled };
    match dictation::paste(app, &target, &request, false) {
        Some(Delivery::Ok) => Outcome::Inserted,
        Some(Delivery::Missed(Miss::Blocked)) => Outcome::Elevated { copied: copied() },
        _ => Outcome::NotInserted { copied: copied() },
    }
}

fn copy(app: &AppHandle, hwnd: isize, restore_clipboard: bool) -> Result<String, NoSelection> {
    let target = focus::dictation_target(app, hwnd).ok_or(NoSelection::NoWindow)?;
    if target.info.elevated {
        #[cfg(target_os = "macos")]
        crate::mac::app::ask_for_trust_once();
        return Err(NoSelection::Elevated);
    }
    let kept = if restore_clipboard {
        // Too large or busy: the copy goes on, as if the user had pressed Ctrl+C.
        keep::take_previous().map_err(|e| crate::logx::warn("paste", &format!("selection: the clipboard cannot be saved: {e:?}"))).ok()
    } else {
        None
    };
    let _quiet = Quiet::begin();
    let before = capture::clipboard_sequence();
    let sent = press_copy(hwnd);
    if sent.is_err() || !changed(hwnd, before) {
        // Untouched. But the text of a dictation a second ago may be on it, and its restore was
        // taken over above.
        if let Some(k) = kept.filter(|_| keep::ours()) {
            keep::restore_later(k, hwnd);
        }
        return Err(match sent {
            Err(Miss::Blocked) => NoSelection::Elevated,
            Err(Miss::FocusLost) => NoSelection::NoWindow,
            Ok(()) => NoSelection::Empty,
        });
    }
    std::thread::sleep(FILL);
    let text = capture::clipboard_text().map_err(|e| crate::logx::warn("paste", &format!("selection: {e}"))).ok().flatten();
    // An editor without a selection copies the whole line; it was not selected, so it cannot be
    // replaced.
    let text = text.filter(|t| !t.trim().is_empty() && !(is_line(t) && keep::save().is_ok_and(|e| says_nothing_selected(&e))));
    let after = capture::clipboard_sequence();
    capture::mark_own_write(after);
    if let Some(k) = kept {
        match writer::write_if(&k, &|| capture::clipboard_sequence() == after) {
            Ok(true) => {}
            Ok(false) => crate::logx::warn("paste", "selection: clipboard not restored: something new was copied"),
            Err(e) => crate::logx::warn("paste", &format!("selection: clipboard not restored: {e:?}")),
        }
    }
    text.ok_or(NoSelection::Empty)
}

fn press_copy(hwnd: isize) -> Result<(), Miss> {
    #[cfg(native)]
    {
        if focus::foreground() != hwnd {
            return Err(Miss::FocusLost);
        }
        // The key that started the dictation is usually still down.
        let keys = input::wrapped(&input::held_modifiers(), &input::copy_sequence());
        match input::send(&keys, input::foreground_layout(hwnd)) {
            n if n == keys.len() => Ok(()),
            0 => Err(Miss::Blocked),
            _ => Err(Miss::FocusLost),
        }
    }
    #[cfg(not(native))]
    {
        let _ = (hwnd, input::copy_sequence());
        Err(Miss::FocusLost)
    }
}

/// Did the clipboard change since `before`?
fn changed(hwnd: isize, before: u32) -> bool {
    let end = Instant::now() + COPY_WAIT;
    while Instant::now() < end {
        if capture::clipboard_sequence() != before {
            return true;
        }
        std::thread::sleep(STEP);
    }
    // A busy app may only now get to the keys; a late copy would end up in the history.
    keep::wait_idle(hwnd);
    std::thread::sleep(STEP);
    capture::clipboard_sequence() != before
}

/// One line with its line break.
fn is_line(text: &str) -> bool {
    text.ends_with('\n') && text.lines().count() == 1
}

/// VS Code and the editors made from it say so in their own format, a UTF-16 string inside
/// Chromium's custom data (`vscode-editor-data`, vs/editor/browser/controller/editContext/clipboardUtils.ts).
fn says_nothing_selected(entries: &[writer::Entry]) -> bool {
    let mark: Vec<u8> = r#""isFromEmptySelection":true"#.encode_utf16().flat_map(u16::to_le_bytes).collect();
    entries.iter().any(|e| e.bytes.windows(mark.len()).any(|w| w == mark))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_copied_without_a_selection_is_told_apart() {
        assert!(is_line("let a = 1;\r\n") && is_line("a\n"));
        assert!(!is_line("a") && !is_line("a\nb\n"));
        let custom = |json: &str| {
            let mut bytes = vec![3, 0, 0, 0]; // the pickle header
            bytes.extend(json.encode_utf16().flat_map(u16::to_le_bytes));
            let mut all = writer::encode_text("line\n", None, None);
            all.push(writer::Entry { fmt: writer::Fmt::Id(0xC123), bytes, required: false });
            all
        };
        assert!(says_nothing_selected(&custom(r#"{"version":1,"isFromEmptySelection":true,"mode":"rust"}"#)));
        assert!(!says_nothing_selected(&custom(r#"{"version":1,"isFromEmptySelection":false,"mode":"rust"}"#)));
        assert!(!says_nothing_selected(&writer::encode_text("line\n", None, None)));
    }

    #[test]
    fn the_copy_keys_never_interrupt_a_terminal() {
        let keys = input::copy_sequence();
        assert_eq!(keys.len(), 4);
        #[cfg(not(target_os = "macos"))]
        assert!(keys.iter().all(|k| [input::VK_CONTROL, input::VK_INSERT].contains(&k.vk)));
        // Every key that went down comes up.
        for k in keys.iter().filter(|k| !k.up) {
            assert!(keys.contains(&input::Key { vk: k.vk, up: true }));
        }
    }
}
