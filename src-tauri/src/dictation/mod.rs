//! Local dictation (v1.2, docs/dictation.md): `triggers` → `session` → `audio` + `engine` →
//! `polish` → `paste`. Recognition runs on this computer; only the optional Claude pass
//! (`polish`) uses the network. With `settings.dictation.enabled = false` nothing here
//! installs a hook, opens a microphone or loads a model.

pub mod audio;
pub mod engine;
pub mod overlay;
pub mod polish;
pub mod session;
pub mod triggers;

use tauri::AppHandle;

/// `setup()`, after the windows exist.
pub fn init(app: &AppHandle) {
    engine::init(app);
    triggers::init(app);
}

/// `RunEvent::Exit`.
pub fn stop(app: &AppHandle) {
    triggers::stop();
    session::cancel(app);
    engine::stop(app);
}
