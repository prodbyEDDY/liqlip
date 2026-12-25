//! Snippets by keyword (SPEC §3.10, ARCHITECTURE §6.10): type `!sig` in any window and the text of
//! the snippet takes its place.
//!
//! `engine` (what was typed ⇄ keywords) is pure; `native` owns the hook. A hit goes to the worker
//! thread, which looks the snippet up and asks the shelf's webview to fill in the placeholders (the
//! one implementation, `src/lib/snippets/expand.ts`); the answer comes back through
//! [`snippet_expand`], which erases the keyword and inserts the text.
//!
//! Typed characters are never stored, logged or sent anywhere.

pub(crate) mod engine;
#[cfg(windows)]
mod native;
#[cfg(target_os = "macos")]
use crate::mac::expand as native;

use crate::model::{PasteOutcome, SnippetExpand, SnippetExpandRequest};
use crate::paste::direct;
use crate::store::Store;
use crate::{events, logx};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// The webview answers in milliseconds; later the user is somewhere else.
const ANSWER_LIMIT: Duration = Duration::from_millis(1500);

/// Keys pressed so far. One more after the keyword, and its characters are not the last ones.
pub(crate) static STROKES: AtomicU64 = AtomicU64::new(0);
static FOUND: OnceLock<mpsc::Sender<Found>> = OnceLock::new();
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static TOKENS: AtomicU64 = AtomicU64::new(0);
/// One refresh at a time, so the last one wins with the latest list.
static REFRESH: Mutex<()> = Mutex::new(());

/// A keyword typed in `window`.
#[cfg_attr(not(native), allow(dead_code))]
pub(crate) struct Found {
    pub(crate) snippet: i64,
    pub(crate) erase: u32,
    pub(crate) window: isize,
    pub(crate) strokes: u64,
}

struct Pending {
    token: u64,
    found: Found,
    since: Instant,
}

/// `setup()`: after the store and the windows exist.
pub fn init(app: &AppHandle) {
    let (tx, rx) = mpsc::channel::<Found>();
    if FOUND.set(tx).is_err() {
        return;
    }
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("liqlip-expand".into())
        .spawn(move || rx.into_iter().for_each(|f| ask(&worker, f)));
    match spawned {
        Ok(_) => refresh(app),
        Err(e) => logx::warn("expand", &format!("worker: {e}")),
    }
}

/// The snippets changed: watch for their keywords. Returns at once.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _one = REFRESH.lock();
        match app.state::<Store>().snippet_keywords() {
            Ok(list) => watch(list.into_iter().filter(|(_, k)| engine::usable(k)).collect()),
            Err(e) => logx::warn("expand", &e),
        }
    });
}

/// App exit: remove the hook.
pub fn stop() {
    watch(Vec::new());
}

fn watch(keywords: Vec<(i64, String)>) {
    #[cfg(native)]
    if let Some(tx) = FOUND.get() {
        if let Err(e) = native::apply(keywords, tx) {
            logx::warn("expand", &e);
        }
    }
    #[cfg(not(native))]
    let _ = keywords;
}

fn ask(app: &AppHandle, found: Found) {
    if !direct::accepts(app, found.window) {
        crate::logx::warn("trace", &format!("refused {}", found.window));
        return;
    }
    let snippet = match app.state::<Store>().snippet_get(found.snippet) {
        Ok(s) => s,
        Err(e) => return logx::warn("expand", &e),
    };
    let token = TOKENS.fetch_add(1, Ordering::SeqCst) + 1;
    *PENDING.lock() = Some(Pending { token, found, since: Instant::now() });
    events::snippet_expand(app, &SnippetExpand { token, snippet });
}

/// The answer belongs to the latest keyword, came in time, and nothing was typed after it.
fn claim(slot: &mut Option<Pending>, token: u64, strokes: u64, now: Instant) -> Result<Found, String> {
    if slot.as_ref().is_none_or(|p| p.token != token) {
        return Err("not_found: expansion".into());
    }
    match slot.take() {
        Some(p) if now.duration_since(p.since) <= ANSWER_LIMIT && p.found.strokes == strokes => Ok(p.found),
        Some(p) => Err(format!("invalid: the user has moved on ({} ms)", now.duration_since(p.since).as_millis())),
        None => Err("invalid: the user has moved on".into()),
    }
}

/// The expanded text of a keyword (`snippet:expand`): erase the keyword, insert the text.
#[tauri::command]
pub async fn snippet_expand(app: AppHandle, req: SnippetExpandRequest) -> Result<PasteOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let found = claim(&mut PENDING.lock(), req.token, STROKES.load(Ordering::SeqCst), Instant::now()).inspect_err(|e| logx::warn("expand", e))?;
        if req.text.is_empty() {
            return Err("invalid: empty text".into());
        }
        let still = || STROKES.load(Ordering::SeqCst) == found.strokes;
        let out = direct::replace(&app, found.window, found.erase, &req.text, req.caret_back.unwrap_or(0), &still).inspect_err(|e| logx::warn("expand", e))?;
        if let Err(e) = app.state::<Store>().snippet_mark_used(found.snippet) {
            logx::warn("expand", &e);
        }
        Ok(out)
    })
    .await
    .map_err(|e| format!("failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(token: u64, since: Instant) -> Option<Pending> {
        Some(Pending { token, found: Found { snippet: 7, erase: 4, window: 1, strokes: 10 }, since })
    }

    #[test]
    fn an_answer_is_used_once_in_time_and_only_if_nothing_was_typed() {
        let now = Instant::now();
        let mut slot = pending(3, now);
        assert!(claim(&mut slot, 2, 10, now).is_err(), "an older keyword");
        assert_eq!(claim(&mut slot, 3, 10, now).unwrap().snippet, 7);
        assert!(claim(&mut slot, 3, 10, now).is_err(), "once");
        assert!(claim(&mut pending(3, now), 3, 11, now).is_err(), "another key was pressed");
        assert!(claim(&mut pending(3, now), 3, 10, now + ANSWER_LIMIT * 2).is_err(), "too late");
    }
}
