//! Updates (ARCHITECTURE §19): GitHub Releases through tauri-plugin-updater. Checked once a day
//! (`daily.rs`, can be turned off) and by the button in Settings → About; installed only when the
//! user says so, there or in the window that tells about it (`notice.rs`).
//!
//! The endpoint is `latest.json` of the latest release (`scripts/release.mjs` makes it); the
//! installer is accepted only with a signature of our key (`plugins.updater.pubkey`). The plugin
//! starts it as `/P /R /UPDATE` and ends this process; the installer opens the new version.
//! On a Mac there is nothing to install from here: the release page opens instead.
//!
//! Errors: `not_found: …` — no release describes an update yet; `busy: …` — another check or
//! download runs, or something is open that a restart would cut off; `failed: signature` — not our file; `failed: …`.

mod daily;
mod notice;

pub use daily::{dictation_started, start};

use crate::model::{UpdateInfo, UpdateProgress};
use crate::{dictation, events, logx, transcribe};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// Progress goes to the window at most this often.
const TICK: Duration = Duration::from_millis(100);
/// Where a Mac gets the new `.dmg`.
const RELEASES: &str = "https://github.com/prodbyEDDY/liqlip/releases/latest";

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

async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let _busy = Busy::take()?;
    let updater = app.updater_builder().timeout(CHECK_TIMEOUT);
    // `latest.json` describes the Windows installer only, but the version is the same.
    #[cfg(target_os = "macos")]
    let updater = updater.target("windows-x86_64");
    let updater = updater.build().map_err(error)?;
    let found = updater.check().await.map_err(error)?;
    let info = found.as_ref().map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone().unwrap_or_default().trim().to_string() });
    *FOUND.lock() = found;
    daily::remember(app, info.clone());
    Ok(info)
}

/// What an update must not cut off.
fn in_the_way(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(events::EDITOR).is_some() {
        return Err("busy: editor".into());
    }
    if crate::import::commands::busy() {
        return Err("busy: import".into());
    }
    if transcribe::busy() {
        return Err("busy: transcribe".into());
    }
    Ok(())
}

/// Is there a newer release? `null` = this is the latest version.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    check(&app).await
}

/// The newer release found earlier, without asking GitHub.
#[tauri::command]
pub async fn update_found(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(daily::found(&app))
}

/// The page of the update window has its text: show it.
#[tauri::command]
pub async fn update_notice_ready(app: AppHandle) -> Result<(), String> {
    notice::ready(&app)
}

/// Close the update window; the next dictation reminds.
#[tauri::command]
pub async fn update_notice_close(app: AppHandle) -> Result<(), String> {
    notice::close(&app)
}

/// Download what the check found (`update:progress`), then hand over to the installer: on success
/// this process ends and the new version opens by itself. A running dictation is waited for.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        return app.opener().open_url(RELEASES, None::<&str>).map_err(|e| format!("failed: {e}"));
    }
    in_the_way(&app)?;
    // Found before the last restart: only the version is remembered.
    if FOUND.lock().is_none() {
        check(&app).await?;
    }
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
    let wait = || {
        while dictation::session::busy() {
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    tauri::async_runtime::spawn_blocking(wait).await.map_err(|e| format!("failed: {e}"))?;
    // Again: all that took a while, and the installer closes every window.
    in_the_way(&app)?;
    // The recognition process holds our DLLs open; the installer replaces them.
    dictation::engine::release(&app);
    tauri::async_runtime::spawn_blocking(move || update.install(bytes)).await.map_err(|e| format!("failed: {e}"))?.map_err(error)
}
