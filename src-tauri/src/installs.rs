//! The install counter (ARCHITECTURE §20). There is no server: a new copy downloads one tiny file
//! of the GitHub release `installs` once, and GitHub adds one to the file's number of downloads.
//! The request has no ID, no version and nothing about the user or the computer.
//!
//! `installs.json` in the data folder remembers that this copy is done with it. A copy set up
//! before the counter existed is an update, not an install, and is never counted. Off with
//! `privacy.countInstall`; waits for the end of the onboarding, which tells about it, and never
//! runs in a debug build.

use crate::{fsx, logx, settings};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// `scripts/release.mjs` makes sure that it exists.
const URL: &str = "https://github.com/prodbyEDDY/liqlip/releases/download/installs/installed.txt";
/// Also the time to turn it off in the settings after the onboarding.
const TICK: Duration = Duration::from_secs(60);
/// GitHub did not answer: not before this.
const RETRY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Mark {
    done: bool,
}

/// Before the user can finish the onboarding: whether it is finished now tells a new copy from an update.
pub fn start(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(file) = app.path().app_data_dir().map(|d| d.join("installs.json")) else { return };
    let raw = match std::fs::read(&file) {
        Ok(raw) => Some(raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return logx::warn("installs", &format!("installs.json: {e}")),
    };
    let fresh = raw.is_none();
    let mark = first_mark(raw.as_deref(), settings::get(app).general.onboarding_done);
    // Without the mark the next start could count again.
    if (fresh && !save(&file, mark)) || mark.done {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-installs".into()).spawn(move || run(&app, file));
    if let Err(e) = spawned {
        logx::warn("installs", &format!("thread: {e}"));
    }
}

/// An unreadable mark counts as done: better one install too few than one twice.
fn first_mark(raw: Option<&[u8]>, onboarding_done: bool) -> Mark {
    match raw {
        Some(raw) => serde_json::from_slice(raw).unwrap_or(Mark { done: true }),
        None => Mark { done: onboarding_done },
    }
}

fn run(app: &AppHandle, file: PathBuf) {
    loop {
        std::thread::sleep(TICK);
        let s = settings::get(app);
        if !s.general.onboarding_done || !s.privacy.count_install {
            continue;
        }
        match count() {
            Ok(()) => {
                save(&file, Mark { done: true });
                return;
            }
            Err(e) => {
                logx::warn("installs", &e);
                std::thread::sleep(RETRY);
            }
        }
    }
}

fn count() -> Result<(), String> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(25))
        .user_agent("Liqlip")
        .build()
        .map_err(|e| e.to_string())?;
    let answer = client.get(URL).send().and_then(|r| r.error_for_status()).map_err(|e| e.without_url().to_string())?;
    // GitHub counts a download, so take the file to its end.
    answer.bytes().map(|_| ()).map_err(|e| e.without_url().to_string())
}

fn save(file: &Path, mark: Mark) -> bool {
    let saved = serde_json::to_vec(&mark).map_err(|e| e.to_string()).and_then(|raw| fsx::write_atomic(file, &raw));
    if let Err(e) = &saved {
        logx::warn("installs", &format!("installs.json: {e}"));
    }
    saved.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_copy_is_counted_and_an_update_is_not() {
        assert!(!first_mark(None, false).done, "the onboarding is ahead: a new copy");
        assert!(first_mark(None, true).done, "set up before the counter existed");
    }

    #[test]
    fn the_mark_outlives_a_restart() {
        let raw = |done| serde_json::to_vec(&Mark { done }).unwrap();
        assert!(!first_mark(Some(&raw(false)), true).done, "closed right after the onboarding: still to count");
        assert!(first_mark(Some(&raw(true)), true).done);
        assert!(first_mark(Some(&raw(true)), false).done, "the onboarding shown again is not a new install");
        assert!(first_mark(Some(b"{"), false).done, "a broken file never counts twice");
    }
}
