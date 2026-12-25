//! What macOS lets Liqlip do (docs/macos.md §3): the commands behind the "Allow" rows of the
//! settings and the onboarding. Windows asks for nothing: `None`.

use crate::model::{MacPermission, MacPermissions};
use tauri::AppHandle;

#[tauri::command]
pub async fn mac_permissions() -> Option<MacPermissions> {
    #[cfg(target_os = "macos")]
    return Some(crate::mac::permissions::current());
    #[cfg(not(target_os = "macos"))]
    None
}

#[tauri::command]
pub async fn mac_permission_ask(app: AppHandle, permission: MacPermission) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return crate::mac::permissions::request(&app, permission);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, permission);
        Err("invalid: macOS only".into())
    }
}
