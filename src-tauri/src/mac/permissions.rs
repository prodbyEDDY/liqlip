//! The three permissions Liqlip lives by, and what an update does to them.
//!
//! macOS remembers a permission together with the signature of the app. Ours is ad hoc, so every
//! new version is another program to it: the switch in System Settings still shows "on" and does
//! nothing. [`after_update`] takes such dead records out, so that the system asks again.

use super::{app, post};
use crate::logx;
use crate::model::{MacPermission, MacPermissions, MicPermission};
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

const ID: &str = "com.liqlip.app";
/// Next to the settings: the version that last had a permission, and which ones.
const SEEN: &str = "mac-permissions";

/// Without a usage text or on a Mac without a sound system the answer is "denied" too.
pub fn microphone() -> MicPermission {
    // SAFETY: a constant of AVFoundation; the call may come from any thread.
    let status = unsafe { AVMediaTypeAudio.map(|kind| AVCaptureDevice::authorizationStatusForMediaType(kind)) };
    match status {
        Some(AVAuthorizationStatus::Authorized) => MicPermission::Granted,
        Some(AVAuthorizationStatus::NotDetermined) => MicPermission::Ask,
        _ => MicPermission::Denied,
    }
}

/// The system's own question; it shows it once.
pub fn ask_microphone() {
    let done = RcBlock::new(|_: Bool| {});
    // SAFETY: a constant of AVFoundation and a block of the documented signature.
    unsafe {
        if let Some(kind) = AVMediaTypeAudio {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &done);
        }
    }
}

pub fn current() -> MacPermissions {
    MacPermissions { accessibility: app::trusted(), screen: CGPreflightScreenCaptureAccess(), microphone: microphone() }
}

fn service(p: MacPermission) -> (&'static str, &'static str) {
    match p {
        MacPermission::Accessibility => ("Accessibility", "Privacy_Accessibility"),
        MacPermission::Screen => ("ScreenCapture", "Privacy_ScreenCapture"),
        MacPermission::Microphone => ("Microphone", "Privacy_Microphone"),
    }
}

/// "Allow": the first press brings the system's own question (it also puts Liqlip on the list),
/// the next ones open the page with the switch.
pub fn request(app: &AppHandle, p: MacPermission) -> Result<(), String> {
    static ASKED: AtomicU8 = AtomicU8::new(0);
    let bit = 1 << p as u8;
    let first = ASKED.fetch_or(bit, Ordering::AcqRel) & bit == 0;
    let asked = first
        && match p {
            MacPermission::Accessibility => {
                app::ask_for_trust_once();
                true
            }
            MacPermission::Screen => {
                post(|_| {
                    CGRequestScreenCaptureAccess();
                });
                true
            }
            MacPermission::Microphone if microphone() == MicPermission::Ask => {
                ask_microphone();
                true
            }
            MacPermission::Microphone => false,
        };
    if asked {
        return Ok(());
    }
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{}", service(p).1);
    app.opener().open_url(url, None::<&str>).map_err(|e| format!("failed: {e}"))
}

/// The permissions that were there under another version and are not now.
fn dead(seen: &str, version: &str, now: &MacPermissions) -> Vec<MacPermission> {
    let mut words = seen.split_whitespace();
    if words.next().is_none_or(|v| v == version) {
        return Vec::new();
    }
    let had: Vec<&str> = words.collect();
    [(MacPermission::Accessibility, now.accessibility), (MacPermission::Screen, now.screen)]
        .into_iter()
        .filter(|(p, granted)| !granted && had.contains(&service(*p).0))
        .map(|(p, _)| p)
        .collect()
}

/// `setup()`, before anything asks for a permission.
pub fn after_update(data_dir: &Path, version: &str) {
    let (path, now) = (data_dir.join(SEEN), current());
    let seen = std::fs::read_to_string(&path).unwrap_or_default();
    for p in dead(&seen, version, &now) {
        // Only the record of Liqlip; no administrator needed (`man tccutil`).
        let done = std::process::Command::new("/usr/bin/tccutil").args(["reset", service(p).0, ID]).output();
        logx::warn("permissions", &format!("{} was given to an older version, asking again: {}", service(p).0, done.is_ok_and(|o| o.status.success())));
    }
    let mut line = version.to_string();
    for (p, granted) in [(MacPermission::Accessibility, now.accessibility), (MacPermission::Screen, now.screen)] {
        // Revoked under this very version: the user's word, forget it was there.
        if granted {
            line.push(' ');
            line.push_str(service(p).0);
        }
    }
    if line != seen {
        let _ = std::fs::create_dir_all(data_dir);
        if let Err(e) = std::fs::write(&path, line) {
            logx::warn("permissions", &format!("{SEEN}: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_update_makes_a_permission_dead() {
        let now = |accessibility, screen| MacPermissions { accessibility, screen, microphone: MicPermission::Ask };
        let none: Vec<MacPermission> = Vec::new();
        assert_eq!(dead("", "1.4.0", &now(false, false)), none, "a first start");
        assert_eq!(dead("1.4.0 Accessibility", "1.4.0", &now(false, false)), none, "the user took it back");
        assert_eq!(dead("1.3.0", "1.4.0", &now(false, false)), none, "it was never there");
        assert_eq!(dead("1.3.0 Accessibility ScreenCapture", "1.4.0", &now(true, true)), none, "it survived");
        assert_eq!(dead("1.3.0 Accessibility ScreenCapture", "1.4.0", &now(false, true)), [MacPermission::Accessibility]);
        assert_eq!(dead("1.3.0 Accessibility ScreenCapture", "1.4.0", &now(false, false)), [MacPermission::Accessibility, MacPermission::Screen]);
    }
}
