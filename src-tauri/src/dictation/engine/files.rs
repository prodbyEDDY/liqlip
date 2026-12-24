//! Model files on disk: `%APPDATA%\com.liqlip.app\models\<id>\`, downloads, deletion, reuse of
//! models installed by Liquid Tools.
#![allow(dead_code)] // foundation stub

use std::path::PathBuf;
use tauri::AppHandle;

/// The directory of a complete, verified model; `None` when it is not downloaded.
pub fn ready_dir(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let _ = (app, id);
    None
}
