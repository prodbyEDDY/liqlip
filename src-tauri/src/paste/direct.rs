//! Text into the window in front, without the shelf (ARCHITECTURE §6.10): a snippet in place of its
//! keyword, and the clipboard without formatting. The user's clipboard stays as it was (`keep`).

use super::dictation::{self, Delivery, Request};
use super::flow::{self, AfterPaste, Miss};
use super::{focus, input};
use crate::model::{DictationInsert, HudKind, PasteOutcome, PasteReason, PasteResult};
use std::time::Duration;
use tauri::AppHandle;

/// The keys of the shortcut are on their way up.
const KEYS_WAIT: Duration = Duration::from_millis(1000);

fn request(text: &str) -> Request<'_> {
    Request { text, method: DictationInsert::Auto, restore_clipboard: true, started_in: 0, live: false, submit: false, copy_missed: false, cancelled: &|| false }
}

/// May a keyword be replaced in this window? Not in the apps the user told Liqlip to stay out of.
pub(crate) fn accepts(app: &AppHandle, hwnd: isize) -> bool {
    let ignored = crate::settings::get(app).privacy.ignored_apps;
    focus::target_for(app, hwnd).is_some_and(|t| !t.info.elevated && !crate::capture::is_ignored(&t.info.exe, &ignored))
}

/// Paste `text`; when the clipboard is busy or cannot be saved — type it.
fn put(app: &AppHandle, target: &focus::Target, text: &str) -> Delivery {
    let r = request(text);
    dictation::paste(app, target, &r, true).unwrap_or_else(|| dictation::type_text(target, &r, &mut false))
}

/// What could not be delivered is left on the clipboard as a normal copy, and the HUD says so.
fn report(app: &AppHandle, target: &focus::Target, text: &str, d: Delivery) -> Result<PasteOutcome, String> {
    let (reason, hud) = match d {
        Delivery::Ok => return Ok(PasteOutcome { result: PasteResult::Pasted, reason: None }),
        Delivery::Cancelled | Delivery::Missed(Miss::FocusLost) => (PasteReason::FocusLost, HudKind::Copied),
        Delivery::Missed(Miss::Blocked) => (PasteReason::Elevated, HudKind::Elevated),
    };
    super::copy_text(text)?;
    let chord = input::resolve_chord(&target.info.exe, &crate::settings::get(app).picker.paste_keys);
    crate::picker::hud::show(app, hud, Some(input::chord_label(chord).to_string()));
    Ok(PasteOutcome { result: PasteResult::Copied, reason: Some(reason) })
}

/// Erase the `erase` characters before the caret of `hwnd` and put `text` there. Nothing happens
/// unless that window is still in front and `still` holds. Blocking.
pub(crate) fn replace(
    app: &AppHandle,
    hwnd: isize,
    erase: u32,
    text: &str,
    caret_back: u32,
    still: &dyn Fn() -> bool,
) -> Result<PasteOutcome, String> {
    let _serial = flow::serial();
    let target = focus::target_for(app, hwnd).ok_or("invalid: no window")?;
    if !still() || !erase_back(hwnd, erase) {
        return Err("invalid: the user has moved on".into());
    }
    let delivered = put(app, &target, text);
    if caret_back > 0 && matches!(delivered, Delivery::Ok) {
        flow::after_paste(hwnd, AfterPaste::CaretBack(caret_back));
    }
    report(app, &target, text, delivered)
}

fn erase_back(hwnd: isize, n: u32) -> bool {
    #[cfg(native)]
    {
        if focus::foreground() != hwnd {
            return false;
        }
        let keys = input::wrapped(&input::held_modifiers(), &input::taps(input::VK_BACK, n));
        input::send(&keys, input::foreground_layout(hwnd)) == keys.len()
    }
    #[cfg(not(native))]
    {
        let _ = (hwnd, n);
        false
    }
}

/// The hotkey "paste without formatting": the text of the clipboard into the window in front; the
/// clipboard keeps its formatting. Without text (a picture, files) — an ordinary paste. Blocking.
pub(crate) fn paste_plain(app: &AppHandle) -> Result<PasteOutcome, String> {
    let _serial = flow::serial();
    #[cfg(native)]
    let target = focus::target_for(app, focus::foreground());
    #[cfg(not(native))]
    let target = focus::target_for(app, 0);
    let Some(target) = target else {
        return Ok(PasteOutcome { result: PasteResult::Failed, reason: Some(PasteReason::NoTarget) });
    };
    let text = crate::capture::clipboard_text()?;
    if target.info.elevated {
        return match text {
            Some(t) => report(app, &target, &t, Delivery::Missed(Miss::Blocked)),
            None => Ok(PasteOutcome { result: PasteResult::Failed, reason: Some(PasteReason::Elevated) }),
        };
    }
    #[cfg(native)]
    {
        let hotkey = crate::settings::get(app).hotkeys.paste_plain;
        let mut keys: Vec<u16> = crate::hotkeys::main_vk(&hotkey).into_iter().collect();
        keys.extend(input::MODIFIERS);
        // Held on: the main key would repeat into the window. The modifiers alone do no harm.
        if !input::wait_released(&keys, KEYS_WAIT) && !input::wait_released(&keys[..1], Duration::ZERO) {
            return Ok(PasteOutcome { result: PasteResult::Failed, reason: Some(PasteReason::FocusLost) });
        }
    }
    #[cfg(not(native))]
    let _ = KEYS_WAIT;
    match text.filter(|t| !t.is_empty()) {
        Some(t) => {
            let d = put(app, &target, &t);
            report(app, &target, &t, d)
        }
        None => {
            let chord = input::resolve_chord(&target.info.exe, &crate::settings::get(app).picker.paste_keys);
            Ok(match flow::inject(target.hwnd, chord) {
                Ok(()) => PasteOutcome { result: PasteResult::Pasted, reason: None },
                Err(_) => PasteOutcome { result: PasteResult::Failed, reason: Some(PasteReason::FocusLost) },
            })
        }
    }
}
