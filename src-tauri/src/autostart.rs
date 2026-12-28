//! Launch-on-login, driven by `Settings.general.autostart` (ported from Liquid Tools
//! `autostart.rs`; the commands became plain functions — the contract has no autostart
//! commands, the toggle goes through `settings_set`).

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// Whether the app is registered to launch on login.
pub fn is_enabled(app: &AppHandle) -> Result<bool, String> {
    // The plugin only looks whether there is an agent, not what it starts: Liqlip moved to another
    // folder would never come up at login again.
    #[cfg(target_os = "macos")]
    if let (Some(agent), Ok(exe)) = (agent(app), std::env::current_exe()) {
        return Ok(agent.contains(&format!("<string>{}</string>", exe.display())));
    }
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

/// Register / unregister launch on login.
pub fn set(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}

/// Startup reconciliation: make the OS registration match the setting. Release builds
/// only — a debug build would register the dev binary in the Run key on every launch.
pub fn sync_startup(app: &AppHandle, wanted: bool) {
    if cfg!(debug_assertions) {
        crate::logx::warn("autostart", "debug build: startup sync skipped");
        return;
    }
    #[cfg(target_os = "macos")]
    if wanted && !in_place() {
        crate::logx::warn("autostart", "started from the disk image or the quarantine: not registered");
        return;
    }
    match is_enabled(app) {
        Ok(current) if current == wanted => {}
        Ok(_) => {
            if let Err(e) = set(app, wanted) {
                crate::logx::warn("autostart", &format!("sync failed: {e}"));
            }
        }
        Err(e) => crate::logx::warn("autostart", &format!("query failed: {e}")),
    }
}

/// The text of our login agent, where `tauri-plugin-autostart` puts it.
#[cfg(target_os = "macos")]
fn agent(app: &AppHandle) -> Option<String> {
    use tauri::Manager;
    let name = &app.package_info().name;
    std::fs::read_to_string(app.path().home_dir().ok()?.join("Library/LaunchAgents").join(format!("{name}.plist"))).ok()
}

/// An app opened right from the .dmg, or by macOS from a random read-only place ("translocation"),
/// has a path that is gone tomorrow.
#[cfg(target_os = "macos")]
pub(crate) fn in_place() -> bool {
    std::env::current_exe().is_ok_and(|p| !p.starts_with("/Volumes") && !p.to_string_lossy().contains("/AppTranslocation/"))
}
