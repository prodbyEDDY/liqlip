//! A dictated text into the window the user is in (v1.2, docs/dictation.md §3).
//!
//! The destination is looked up at the last moment: the user may have moved on while the text was
//! recognised, and the text goes where the caret is now. Two ways in:
//! - **paste**: save the clipboard ([`keep`]), write the text, the app's paste chord, restore;
//! - **type**: `KEYEVENTF_UNICODE` in batches, the focus confirmed before each one.
//!
//! `auto` pastes (instant, one undo step) and types when pasting is not possible without losing
//! something: the clipboard is held by another app or cannot be saved. Whatever cannot be
//! delivered is left on the clipboard as a normal copy.

use super::flow::{self, AfterPaste, Miss};
use super::focus::{self, Target};
use super::{input, keep, writer};
use crate::model::DictationInsert;
use std::time::Duration;
use tauri::AppHandle;

/// The keys of the trigger are usually on their way up.
const MODIFIERS_WAIT: Duration = Duration::from_millis(400);
const HOTKEY_WAIT: Duration = Duration::from_millis(1500);
/// Between two typed batches: the target takes them in without dropping any.
const BATCH_PAUSE: Duration = Duration::from_millis(8);

pub(crate) struct Request<'a> {
    pub text: &'a str,
    pub method: DictationInsert,
    pub restore_clipboard: bool,
    /// The window in front when the dictation started; used only if the focus is on one of our
    /// windows without text fields (the overlay) or nowhere at the moment.
    pub started_in: isize,
    /// A piece typed while the user is still speaking: no waiting for keys, no copy on failure.
    pub live: bool,
    /// Press Enter in the same window after the text ("press enter"); the text may be empty.
    pub submit: bool,
    /// Leave a text that could not be delivered on the clipboard.
    pub copy_missed: bool,
    pub cancelled: &'a dyn Fn() -> bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Inserted,
    Cancelled,
    /// No window takes it, or the focus moved away while it was delivered.
    NotInserted { copied: bool },
    /// An administrator window: Windows blocks synthetic input there.
    Elevated { copied: bool },
}

/// The hotkey that asked for the text: its main key must be up before anything is typed, or its
/// autorepeat lands in the text. Blocking.
pub(crate) fn wait_hotkey_up(chord: &str) {
    #[cfg(native)]
    if let Some(vk) = crate::hotkeys::main_vk(chord) {
        input::wait_released(&[vk], HOTKEY_WAIT);
    }
    #[cfg(not(native))]
    let _ = (chord, HOTKEY_WAIT);
}

/// Blocking; call from a worker.
pub(crate) fn insert(app: &AppHandle, r: &Request<'_>) -> Outcome {
    if r.text.is_empty() && !r.submit {
        return Outcome::Inserted;
    }
    let _serial = flow::serial();
    let missed = |copy: bool| copy && r.copy_missed && !r.live && !r.text.is_empty() && super::copy_text(r.text).map_err(|e| crate::logx::warn("paste", &e)).is_ok();
    let mut typed_some = false;
    // The user may switch windows at this very moment: look again instead of giving up.
    for _ in 0..3 {
        let Some(target) = destination(app, r.started_in) else { break };
        if target.info.elevated {
            #[cfg(target_os = "macos")]
            crate::mac::app::ask_for_trust_once();
            return Outcome::Elevated { copied: missed(true) };
        }
        #[cfg(native)]
        if !r.live {
            input::wait_released(&input::MODIFIERS, MODIFIERS_WAIT);
        }
        if (r.cancelled)() {
            return Outcome::Cancelled;
        }
        let by_paste = match r.method {
            _ if r.text.is_empty() => Some(Delivery::Ok),
            DictationInsert::Paste => paste(app, &target, r, false),
            DictationInsert::Auto if !r.live => paste(app, &target, r, true),
            _ => None,
        };
        match by_paste.unwrap_or_else(|| type_text(&target, r, &mut typed_some)) {
            Delivery::Ok => {
                if r.submit {
                    // Checks the focus once more: Enter never goes to another window.
                    flow::after_paste(target.hwnd, AfterPaste::Enter);
                }
                return Outcome::Inserted;
            }
            Delivery::Cancelled => return Outcome::Cancelled,
            Delivery::Missed(Miss::Blocked) => return Outcome::Elevated { copied: missed(true) },
            // Half of it is in the previous window: a second start would duplicate it.
            Delivery::Missed(Miss::FocusLost) if typed_some => break,
            Delivery::Missed(Miss::FocusLost) => std::thread::sleep(Duration::from_millis(60)),
        }
    }
    Outcome::NotInserted { copied: missed(true) }
}

pub(super) enum Delivery {
    Ok,
    Cancelled,
    Missed(Miss),
}

/// The active window if it can take text. While windows change there may be none for a moment.
fn destination(app: &AppHandle, started_in: isize) -> Option<Target> {
    #[cfg(native)]
    {
        let mut fg = focus::foreground();
        for _ in 0..10 {
            if fg != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            fg = focus::foreground();
        }
        if let Some(t) = focus::dictation_target(app, fg) {
            return Some(t);
        }
        // The desktop or the taskbar is the user's choice; our own overlay in front is not.
        if fg != 0 && !focus::is_own(fg) {
            return None;
        }
        let t = focus::dictation_target(app, started_in)?;
        focus::bring_to_front(t.hwnd, flow::FOCUS_TIMEOUT).then_some(t)
    }
    #[cfg(not(native))]
    {
        let _ = (app, started_in);
        None
    }
}

/// `None` = could not even start this way (the clipboard is busy, or would be lost): type.
pub(super) fn paste(app: &AppHandle, target: &Target, r: &Request<'_>, careful: bool) -> Option<Delivery> {
    let kept = if r.restore_clipboard {
        match keep::take_previous() {
            Ok(k) => Some(k),
            Err(e) => {
                crate::logx::warn("paste", &format!("dictation: the clipboard cannot be saved: {e:?}"));
                if careful {
                    return None;
                }
                None
            }
        }
    } else {
        None
    };
    let mut entries = writer::encode_text(r.text, None, None);
    if kept.is_some() {
        entries.extend(keep::transient_marks());
    }
    if let Err(e) = writer::write(&entries) {
        crate::logx::warn("paste", &format!("dictation: clipboard write failed: {e:?}"));
        return None;
    }
    std::thread::sleep(flow::SETTLE);
    let chord = input::resolve_chord(&target.info.exe, &crate::settings::get(app).picker.paste_keys);
    // Something copied in these 30 ms would be pasted instead of the text.
    if kept.is_some() && !keep::ours() {
        return None;
    }
    let sent = flow::inject(target.hwnd, chord);
    if let Some(k) = kept {
        // After a miss too: the next attempt takes the saved clipboard over, a final failure
        // replaces the text by a normal copy (which the restore then leaves alone).
        keep::restore_later(k, target.hwnd);
    }
    Some(match sent {
        Ok(()) => Delivery::Ok,
        Err(m) => Delivery::Missed(m),
    })
}

pub(super) fn type_text(target: &Target, r: &Request<'_>, typed_some: &mut bool) -> Delivery {
    #[cfg(native)]
    {
        let layout = input::foreground_layout(target.hwnd);
        for (n, batch) in input::type_batches(r.text).iter().enumerate() {
            if n > 0 {
                std::thread::sleep(BATCH_PAUSE);
            }
            if (r.cancelled)() {
                return Delivery::Cancelled;
            }
            if focus::foreground() != target.hwnd {
                return Delivery::Missed(Miss::FocusLost);
            }
            let events = input::typed_wrapped(&input::held_modifiers(), batch);
            let sent = input::send_typed(&events, layout);
            *typed_some |= sent > 0;
            if sent < events.len() {
                crate::logx::warn("paste", &format!("dictation: SendInput inserted {sent}/{}", events.len()));
                return Delivery::Missed(if sent == 0 && !*typed_some { Miss::Blocked } else { Miss::FocusLost });
            }
        }
        Delivery::Ok
    }
    #[cfg(not(native))]
    {
        let _ = (target, r, typed_some);
        Delivery::Missed(Miss::FocusLost)
    }
}
