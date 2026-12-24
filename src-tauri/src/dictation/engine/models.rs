//! Commands of the model list (catalog + downloads).

use crate::model::SttModel;
use tauri::AppHandle;

/// The catalog with the state on disk.
#[tauri::command]
pub async fn dictation_models(app: AppHandle) -> Result<Vec<SttModel>, String> {
    let _ = app;
    Err("unimplemented: dictation_models".into())
}

/// Start or resume a download.
#[tauri::command]
pub async fn dictation_model_download(app: AppHandle, id: String) -> Result<(), String> {
    let _ = (app, id);
    Err("unimplemented: dictation_model_download".into())
}

/// Pause, keeping partial files.
#[tauri::command]
pub async fn dictation_model_pause(app: AppHandle, id: String) -> Result<(), String> {
    let _ = (app, id);
    Err("unimplemented: dictation_model_pause".into())
}

/// Stop and delete partial files.
#[tauri::command]
pub async fn dictation_model_cancel(app: AppHandle, id: String) -> Result<(), String> {
    let _ = (app, id);
    Err("unimplemented: dictation_model_cancel".into())
}

/// Delete a downloaded model.
#[tauri::command]
pub async fn dictation_model_delete(app: AppHandle, id: String) -> Result<(), String> {
    let _ = (app, id);
    Err("unimplemented: dictation_model_delete".into())
}

/// Open the models folder.
#[tauri::command]
pub async fn dictation_models_folder(app: AppHandle) -> Result<(), String> {
    let _ = app;
    Err("unimplemented: dictation_models_folder".into())
}
