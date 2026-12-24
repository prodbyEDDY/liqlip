//! "Check for updates" in Settings → About (ARCHITECTURE §19): GitHub Releases through
//! tauri-plugin-updater. Nothing is checked on its own — only when the button is pressed.
//!
//! The endpoint is `latest.json` of the latest release (`scripts/release.mjs` makes it); the
//! installer is accepted only with a signature of our key (`plugins.updater.pubkey`). The plugin
//! starts it as `/P /R /UPDATE` and ends this process; the installer opens the new version.
//!
//! Errors: `not_found: …` — no release describes an update yet; `busy: …` — another check or
//! download runs, or an editor window is open; `failed: signature` — not our file; `failed: …`.

use crate::model::{UpdateInfo, UpdateProgress};
use crate::{dictation, events, logx};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// Progress goes to the window at most this often.
const TICK: Duration = Duration::from_millis(100);

static BUSY: AtomicBool = AtomicBool::new(false);
/// What the last check found: `update_install` installs exactly what the user was shown.
static FOUND: Mutex<Option<Update>> = Mutex::new(None);

struct Busy;

impl Busy {
    fn take() -> Result<Busy, String> {
        if BUSY.swap(true, Ordering::AcqRel) {
            return Err("busy: an update is already being checked or downloaded".into());
        }
        Ok(Busy)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

fn error(e: Error) -> String {
    logx::warn("update", &e.to_string());
    match e {
        Error::ReleaseNotFound | Error::TargetNotFound(_) | Error::TargetsNotFound(_) => "not_found: no update information".into(),
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => "failed: signature".into(),
        e => format!("failed: {e}"),
    }
}

/// Is there a newer release? `null` = this is the latest version.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let _busy = Busy::take()?;
    let updater = app.updater_builder().timeout(CHECK_TIMEOUT).build().map_err(error)?;
    let found = updater.check().await.map_err(error)?;
    let info = found.as_ref().map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone().unwrap_or_default().trim().to_string() });
    *FOUND.lock() = found;
    Ok(info)
}

/// Download what `update_check` found (`update:progress`), then hand over to the installer: on
/// success this process ends and the new version opens by itself.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let _busy = Busy::take()?;
    let update = FOUND.lock().clone().ok_or("not_found: check for updates first")?;
    let mut progress = UpdateProgress { received: 0, total: 0 };
    let mut told: Option<Instant> = None;
    let bytes = update
        .download(
            |chunk, total| {
                progress.received += chunk as i64;
                progress.total = total.unwrap_or(0) as i64;
                if told.is_none_or(|t| t.elapsed() >= TICK) || progress.received == progress.total {
                    told = Some(Instant::now());
                    events::update_progress(&app, &progress);
                }
            },
            || {},
        )
        .await
        .map_err(error)?;
    // Checked last: the download takes a while, and the installer closes every window.
    if app.get_webview_window(events::EDITOR).is_some() {
        return Err("busy: editor".into());
    }
    if crate::import::commands::busy() {
        return Err("busy: import".into());
    }
    // The recognition process holds our DLLs open; the installer replaces them.
    dictation::engine::release(&app);
    tauri::async_runtime::spawn_blocking(move || update.install(bytes)).await.map_err(|e| format!("failed: {e}"))?.map_err(error)
}
