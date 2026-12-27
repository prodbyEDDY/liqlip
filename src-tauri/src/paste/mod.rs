//! Paste — target/focus, UIPI, clipboard writers, SendInput, paste stack, open/reveal,
//! drag-out (ARCHITECTURE §6). Owner: **W1-C**.
//!
//! Layout: `focus` (target), `uipi` (integrity levels), `writer` (clipboard transaction +
//! byte formats), `input` (SendInput), `compose` (records → clipboard content), `flow`
//! (ordered paste steps), `stack` (paste stack), `open` (open / open with / reveal),
//! `dragout` (OLE drag), `commands` (§9.6); `dictation` (a dictated text into the active window)
//! and `keep` (the clipboard saved around it) — v1.2, docs/dictation.md §3; `direct` (a snippet in
//! place of its keyword, the clipboard without formatting) — §6.10.

pub mod commands;
mod compose;
pub(crate) mod dictation;
pub(crate) mod direct;
pub mod dragout;
pub(crate) mod editable;
mod flow;
pub mod focus;
pub(crate) mod input;
pub(crate) mod keep;
mod open;
pub(crate) mod selection;
pub mod stack;
pub(crate) mod uipi;
pub(crate) mod writer;

use crate::model::{ChangeOrigin, ClipsChange, ClipsChanged, PasteChord, PasteMode, PasteOutcome, PasteReason, PasteResult};
use crate::store::{PastePayload, Store};
use flow::{AfterPaste, Job, Origin, RunResult};
use tauri::{AppHandle, Manager};
use writer::{Content, WriteError};

/// `dwExtraInfo` of our own `SendInput`: the dictation hook skips these keys.
pub(crate) const INPUT_TAG: usize = input::EXTRA_INFO_TAG;

/// `setup()` step 5: start the hidden clipboard-owner window (its own message thread).
pub fn init(app: &AppHandle) {
    let _ = app;
    writer::start_owner();
}

/// Tap the unassigned "menu mask" key (VK `0xE8`) so a held Alt / Win is not released bare
/// (menu mode / Start) — the hotkey engine calls it after its hook swallowed a chord's main
/// key (W3-A, `hotkeys::combo::masks_release`). Tagged like every Liqlip keystroke, so the
/// hook passes it on unseen.
pub(crate) fn mask_modifier_release() {
    #[cfg(native)]
    if !input::mask_tap() {
        crate::logx::warn("paste", "mask key not inserted");
    }
}

/// Records for a paste/copy, in request order. Missing / deleted ids are skipped
/// (`not_found`); any other store error aborts.
pub(crate) fn load_payloads(app: &AppHandle, ids: &[i64]) -> Result<Vec<PastePayload>, String> {
    let store = app.state::<Store>();
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        match store.get_for_paste(id) {
            Ok(p) => out.push(p),
            Err(e) if e.starts_with("not_found") => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// `used_at`/`use_count` (+ `copied_at` with `picker.bumpOnPaste`) and `clips:changed {origin:'user'}`.
/// `copied`: the user copied from the shelf instead of pasting. One record copied is the last thing
/// copied, wherever the copy was made — it goes to the top like any copy, so that the hotkey and
/// Enter paste it. Several joined are no record of the history: they stay where they are.
fn mark_used(app: &AppHandle, ids: &[i64], copied: bool) {
    if ids.is_empty() {
        return;
    }
    let bump = raises(ids.len(), copied, crate::settings::get(app).picker.bump_on_paste);
    match app.state::<Store>().mark_used(ids, bump) {
        Ok(()) => crate::events::clips_changed(
            app,
            &ClipsChanged { origin: ChangeOrigin::User, change: ClipsChange::Updated, ids: Some(ids.to_vec()) },
        ),
        Err(e) => crate::logx::warn("paste", &format!("mark_used: {e}")),
    }
}

fn raises(records: usize, copied: bool, bump_on_paste: bool) -> bool {
    bump_on_paste || (copied && records == 1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_copy_from_the_shelf_goes_to_the_top_a_paste_only_when_asked() {
        assert!(super::raises(1, true, false));
        assert!(!super::raises(3, true, false), "joined records are no record of the history");
        assert!(!super::raises(1, false, false));
        assert!(super::raises(1, false, true) && super::raises(3, false, true));
    }
}

fn failed(reason: PasteReason) -> PasteOutcome {
    PasteOutcome { result: PasteResult::Failed, reason: Some(reason) }
}

/// Resolve a stored image path against the data directory; `true` if the PNG vanished from
/// `media\` (→ `not_found` instead of an OS error).
fn resolve_image(app: &AppHandle, content: &mut Content) -> bool {
    if let Content::Image { png_path } = content {
        *png_path = open::resolve_media(app, png_path);
        return !png_path.exists();
    }
    false
}

/// The separator between joined records: the request's (front sends `"\n"` etc.), else
/// `picker.mergeSeparator`.
fn separator(app: &AppHandle, requested: Option<&str>) -> String {
    match requested {
        Some(s) => compose::normalize_separator(s),
        None => compose::merge_separator(crate::settings::get(app).picker.merge_separator).to_string(),
    }
}

/// How a set of records is delivered.
pub(crate) struct Delivery<'a> {
    pub mode: PasteMode,
    pub separator: Option<&'a str>,
    pub origin: Origin,
    pub target: Option<focus::Target>,
    pub after: AfterPaste,
    pub wait_keys: Vec<u16>,
}

/// Compose → encode → run the paste flow → mark used. Blocking.
pub(crate) fn deliver(app: &AppHandle, payloads: &[PastePayload], d: Delivery<'_>) -> Result<PasteOutcome, String> {
    let settings = crate::settings::get(app);
    let sep = separator(app, d.separator);
    let mut composed = compose::compose(payloads, d.mode, &sep, settings.picker.always_plain).map_err(|e| e.to_command_error())?;
    if resolve_image(app, &mut composed.content) {
        return Ok(failed(PasteReason::NotFound));
    }
    let entries = writer::encode(&composed.content).map_err(|e| e.to_command_error())?;
    let chord = d
        .target
        .as_ref()
        .map(|t| input::resolve_chord(&t.info.exe, &settings.picker.paste_keys))
        .unwrap_or(PasteChord::CtrlV);
    let from_shelf = matches!(d.origin, Origin::Shelf { .. });
    let job = Job {
        origin: d.origin,
        target: d.target,
        entries: &entries,
        chord,
        after: d.after,
        wait_keys: d.wait_keys,
        close_on_copy: settings.picker.close_on_copy,
    };
    match flow::run(app, job) {
        RunResult::WriteFailed(WriteError::Busy) => Ok(failed(PasteReason::ClipboardBusy)),
        RunResult::WriteFailed(e) => Err(e.to_command_error()),
        RunResult::Done(mut out) => {
            // "Enter Copy": the shelf had nowhere to paste and said so.
            let copied = from_shelf
                && out.result == PasteResult::Copied
                && matches!(out.reason, Some(PasteReason::NoTarget | PasteReason::Elevated));
            mark_used(app, &composed.used, copied);
            if composed.partial && out.reason.is_none() {
                out.reason = Some(PasteReason::Partial);
            }
            Ok(out)
        }
    }
}

/// `clip_paste`: records into the target remembered at summon (or copy when there is none).
pub(crate) fn paste_clips(
    app: &AppHandle,
    ids: &[i64],
    mode: PasteMode,
    sep: Option<&str>,
    keep_open: bool,
) -> Result<PasteOutcome, String> {
    if ids.is_empty() {
        return Err("invalid: no records".into());
    }
    let payloads = load_payloads(app, ids)?;
    if payloads.is_empty() {
        return Ok(failed(PasteReason::NotFound));
    }
    deliver(
        app,
        &payloads,
        Delivery {
            mode,
            separator: sep,
            origin: Origin::Shelf { keep_open },
            target: focus::current(),
            after: AfterPaste::Nothing,
            wait_keys: Vec::new(),
        },
    )
}

/// `clip_copy`: records onto the clipboard only.
pub(crate) fn copy_clips(app: &AppHandle, ids: &[i64], mode: PasteMode, sep: Option<&str>) -> Result<PasteOutcome, String> {
    if ids.is_empty() {
        return Err("invalid: no records".into());
    }
    let payloads = load_payloads(app, ids)?;
    if payloads.is_empty() {
        return Ok(failed(PasteReason::NotFound));
    }
    let sep = separator(app, sep);
    let always_plain = crate::settings::get(app).picker.always_plain;
    let mut composed = compose::compose(&payloads, mode, &sep, always_plain).map_err(|e| e.to_command_error())?;
    if resolve_image(app, &mut composed.content) {
        return Ok(failed(PasteReason::NotFound));
    }
    let entries = writer::encode(&composed.content).map_err(|e| e.to_command_error())?;
    match writer::write(&entries) {
        Ok(()) => {
            mark_used(app, &composed.used, true);
            Ok(PasteOutcome { result: PasteResult::Copied, reason: composed.partial.then_some(PasteReason::Partial) })
        }
        Err(WriteError::Busy) => Ok(failed(PasteReason::ClipboardBusy)),
        Err(e) => Err(e.to_command_error()),
    }
}

/// `text_paste`: arbitrary text (snippets, transforms) into the remembered target;
/// `caret_back` ← presses afterwards for `{cursor}`.
pub(crate) fn paste_text(app: &AppHandle, text: &str, caret_back: u32, keep_open: bool) -> Result<PasteOutcome, String> {
    let entries = writer::encode_text(text, None, None);
    let settings = crate::settings::get(app);
    let target = focus::current();
    let chord = target
        .as_ref()
        .map(|t| input::resolve_chord(&t.info.exe, &settings.picker.paste_keys))
        .unwrap_or(PasteChord::CtrlV);
    let job = Job {
        origin: Origin::Shelf { keep_open },
        target,
        entries: &entries,
        chord,
        after: if caret_back > 0 { AfterPaste::CaretBack(caret_back) } else { AfterPaste::Nothing },
        wait_keys: Vec::new(),
        close_on_copy: settings.picker.close_on_copy,
    };
    match flow::run(app, job) {
        RunResult::Done(out) => Ok(out),
        RunResult::WriteFailed(WriteError::Busy) => Ok(failed(PasteReason::ClipboardBusy)),
        RunResult::WriteFailed(e) => Err(e.to_command_error()),
    }
}

/// `text_copy`: arbitrary text onto the clipboard (`CF_UNICODETEXT` only).
pub(crate) fn copy_text(text: &str) -> Result<(), String> {
    writer::write(&writer::encode_text(text, None, None)).map_err(|e| e.to_command_error())
}

/// A picture onto the clipboard (W6-A, screenshots §18.4): the PNG and a `CF_DIB` in ONE
/// transaction, marked as our own write (the capture listener does not record it again — the
/// screenshot module stores the record itself). `pixels` = the same picture as RGBA8 when the
/// caller has it (the DIB is then built without decoding the PNG); `None` decodes it once.
/// Blocking (≤ ≈ 0.5 s of `OpenClipboard` retries): call from a worker.
pub(crate) fn copy_png(png: Vec<u8>, pixels: Option<(u32, u32, &[u8])>) -> Result<(), String> {
    let entries = match pixels {
        Some((w, h, rgba)) if w > 0 && h > 0 && rgba.len() as u64 == u64::from(w) * u64::from(h) * 4 => vec![
            writer::Entry { fmt: writer::Fmt::Registered(writer::FMT_PNG), bytes: png, required: false },
            writer::Entry { fmt: writer::Fmt::Dib, bytes: writer::dib_from_rgba(w, h, rgba), required: true },
        ],
        Some(_) => return Err("invalid: picture size".into()),
        None => writer::encode_png(png).map_err(|e| format!("invalid: {e}"))?,
    };
    writer::write(&entries).map_err(|e| e.to_command_error())
}
