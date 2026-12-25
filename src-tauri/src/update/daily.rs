//! Once a day Liqlip asks GitHub by itself whether a newer version is out, and says so in a small
//! window (`notice.rs`). Whoever did not update sees it again at the next dictation.
//!
//! The answer is kept in `update.json`: a restart neither asks GitHub again on the same day nor
//! forgets a version that waits. Off with `general.updateCheck`; never runs in a debug build.

use super::notice;
use crate::model::UpdateInfo;
use crate::{dictation, events, fsx, logx, settings};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// A start (at sign-in too) has better things to do in its first minute.
const FIRST: Duration = Duration::from_secs(60);
/// Short, because a sleeping PC stops the clock of `thread::sleep`.
const TICK: Duration = Duration::from_secs(5 * 60);
/// GitHub did not answer: not before this.
const RETRY: Duration = Duration::from_secs(60 * 60);
/// People dictate dozens of times a day: the next dictation reminds, then there is a break.
const REMIND_EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Memory {
    /// Unix ms of the last answer.
    checked_at: i64,
    found: Option<UpdateInfo>,
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory { checked_at: 0, found: None });
/// The last reminder at a dictation.
static REMINDED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn start(app: &AppHandle) {
    let saved = file(app).and_then(|f| std::fs::read(f).ok()).and_then(|raw| serde_json::from_slice(&raw).ok());
    *MEMORY.lock() = saved.unwrap_or_default();
    if cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-update".into()).spawn(move || run(&app));
    if let Err(e) = spawned {
        logx::warn("update", &format!("thread: {e}"));
    }
}

fn run(app: &AppHandle) {
    let mut failed: Option<Instant> = None;
    // Found, but the moment was not right to say so.
    let mut to_show = false;
    std::thread::sleep(FIRST);
    loop {
        let s = settings::get(app).general;
        if s.update_check && s.onboarding_done {
            if due(MEMORY.lock().checked_at, now_ms()) && failed.is_none_or(|t| t.elapsed() >= RETRY) {
                match tauri::async_runtime::block_on(super::check(app)) {
                    Ok(found) => (to_show, failed) = (found.is_some(), None),
                    Err(_) => failed = Some(Instant::now()),
                }
            }
            if to_show && found(app).is_some() && calm(app) {
                to_show = false;
                notice::open(app);
            }
        }
        std::thread::sleep(TICK);
    }
}

/// A dictation begins. Any thread; never blocks.
pub fn dictation_started(app: &AppHandle) {
    if !settings::get(app).general.update_check || found(app).is_none() || !remind(*REMINDED.lock(), Instant::now()) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if !notice::quiet() && notice::open(&app) {
            *REMINDED.lock() = Some(Instant::now());
        }
    });
}

/// GitHub answered.
pub fn remember(app: &AppHandle, found: Option<UpdateInfo>) {
    let memory = Memory { checked_at: now_ms(), found };
    *MEMORY.lock() = memory.clone();
    let saved = file(app).ok_or_else(|| "no data folder".to_string()).and_then(|f| {
        let raw = serde_json::to_vec(&memory).map_err(|e| e.to_string())?;
        fsx::write_atomic(&f, &raw)
    });
    if let Err(e) = saved {
        logx::warn("update", &format!("update.json: {e}"));
    }
}

/// The version that waits; `None` once it is installed.
pub fn found(app: &AppHandle) -> Option<UpdateInfo> {
    let current = app.package_info().version.to_string();
    MEMORY.lock().found.clone().filter(|f| newer(&f.version, &current))
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("update.json"))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// A clock set back must not silence the check for years.
fn due(checked_at: i64, now: i64) -> bool {
    now < checked_at || now - checked_at >= DAY_MS
}

fn remind(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.duration_since(t) >= REMIND_EVERY)
}

fn newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> Option<Vec<u64>> {
        v.split('.').map(|p| p.parse().ok()).collect()
    }
    matches!((parts(a), parts(b)), (Some(a), Some(b)) if a > b)
}

/// Nobody dictates, picks an area for a screenshot, plays or presents.
fn calm(app: &AppHandle) -> bool {
    let capturing = app.get_webview_window(events::CAPTURE).is_some_and(|w| w.is_visible().unwrap_or(false));
    !capturing && !dictation::session::busy() && !notice::quiet()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_is_asked_once_a_day() {
        let t = 1_800_000_000_000;
        assert!(due(0, t), "never asked");
        assert!(!due(t, t + DAY_MS - 1));
        assert!(due(t, t + DAY_MS));
        assert!(due(t, t - 1), "the clock was set back");
    }

    #[test]
    fn the_next_dictation_reminds_and_then_there_is_a_break() {
        let t = Instant::now();
        assert!(remind(None, t));
        assert!(!remind(Some(t), t + REMIND_EVERY - Duration::from_secs(1)));
        assert!(remind(Some(t), t + REMIND_EVERY));
    }

    #[test]
    fn only_a_newer_version_waits() {
        assert!(newer("1.4.0", "1.3.0"));
        assert!(newer("1.10.0", "1.9.9"));
        assert!(!newer("1.3.0", "1.3.0"), "installed");
        assert!(!newer("1.3.0", "1.4.0"), "a later one was installed by hand");
        assert!(!newer("", "1.3.0"));
    }

    #[test]
    fn a_broken_or_older_file_is_a_fresh_start() {
        assert_eq!(serde_json::from_str::<Memory>("{}").unwrap(), Memory::default());
        let m = Memory { checked_at: 5, found: Some(UpdateInfo { version: "1.4.0".into(), notes: String::new() }) };
        assert_eq!(serde_json::from_slice::<Memory>(&serde_json::to_vec(&m).unwrap()).unwrap(), m);
    }
}
