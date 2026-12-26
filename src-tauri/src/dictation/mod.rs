//! Local dictation (v1.2, docs/dictation.md): `triggers` → `session` → `audio` + `engine` →
//! `polish` → `insert` (`paste`). Recognition runs on this computer; only the optional polish pass
//! (`polish`) uses the network. With `settings.dictation.enabled = false` nothing here
//! installs a hook, opens a microphone or loads a model.

pub mod audio;
pub mod engine;
mod insert;
pub(crate) mod mute;
pub mod overlay;
pub mod polish;
pub mod session;
mod sounds;
pub mod starter;
pub mod triggers;

use tauri::AppHandle;

/// `setup()`, after the windows exist.
pub fn init(app: &AppHandle) {
    overlay::init(app);
    engine::init(app);
    starter::init(app);
    session::init(app);
    triggers::init(app);
}

/// `RunEvent::Exit`.
pub fn stop(app: &AppHandle) {
    triggers::stop();
    session::stop(app);
    engine::stop(app);
}

/// Run a slow command body on the blocking pool.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("failed: {e}"))?
}
