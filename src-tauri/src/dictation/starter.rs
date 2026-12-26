//! Dictation that works by itself (docs/dictation.md §4.4). A new copy starts with dictation on and
//! a small TinyASR model chosen; the model downloads in the background from the first second, and
//! whether the person walks through the onboarding, closes it or is offline does not matter.
//!
//! There is nothing to remember between launches: dictation is on, its model is a TinyASR one and
//! the files are not here, so they are on their way.

use super::engine::{self, catalog, models};
use crate::model::{Settings, SttModelState};
use crate::settings;
use std::time::Duration;
use tauri::AppHandle;

/// English, Russian and Ukrainian.
const DEFAULT: &str = "tinyasr-en-ru-uk";
const LOOK: Duration = Duration::from_secs(1);
/// After a failed download (each one has its own quick retries inside).
const RETRY_FIRST: Duration = Duration::from_secs(10);
const RETRY_MAX: Duration = Duration::from_secs(120);

/// `setup()`, before anything reads the dictation settings.
pub fn choose(app: &AppHandle) {
    if settings::get(app).general.onboarding_done {
        return;
    }
    let languages = engine::likely();
    settings::prepare(app, |s| first_choice(s, &languages));
}

/// A copy that has never been set up and never touched dictation.
fn first_choice(s: &mut Settings, languages: &[String]) {
    let d = &mut s.dictation;
    if s.general.onboarding_done || d.enabled || !d.model.is_empty() {
        return;
    }
    d.model = model_for(languages).into();
    d.enabled = true;
}

/// English is on nearly every computer and says little: another language decides. Russian or
/// Ukrainian next to it wins: a Kazakh or Belarusian model alone would not understand Russian.
fn model_for(languages: &[String]) -> &'static str {
    if languages.iter().any(|l| l == "ru" || l == "uk") {
        return DEFAULT;
    }
    languages
        .iter()
        .filter(|l| *l != "en")
        .find_map(|l| catalog::CATALOG.iter().find(|e| is_starter(e) && e.languages.contains(&l.as_str())))
        .map_or(DEFAULT, |e| e.id)
}

fn is_starter(e: &catalog::Entry) -> bool {
    e.arch == catalog::Arch::TinyAsr
}

/// The model dictation waits for, if it is one that comes by itself.
fn wanted(app: &AppHandle) -> Option<&'static catalog::Entry> {
    let d = settings::get(app).dictation;
    catalog::find(&d.model).filter(|e| d.enabled && is_starter(e))
}

/// `setup()`, after the engine: bring the model if it is not here.
pub fn init(app: &AppHandle) {
    if wanted(app).is_none() || engine::is_ready(app) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-starter-model".into()).spawn(move || fetch(&app));
    if let Err(e) = spawned {
        crate::logx::warn("models", &format!("starter thread: {e}"));
    }
}

fn fetch(app: &AppHandle) {
    let mut retry = RETRY_FIRST;
    let mut asked = false;
    while let Some(entry) = wanted(app) {
        match (models::state(app, entry), asked) {
            (SttModelState::Ready, _) => return,
            (SttModelState::Downloading | SttModelState::Verifying, _) => {}
            // Paused or cancelled by the person: theirs to continue.
            (SttModelState::Paused | SttModelState::None, true) => return,
            (state, _) => {
                if state == SttModelState::Error {
                    std::thread::sleep(retry);
                    retry = (retry * 2).min(RETRY_MAX);
                    // "Try again" was pressed, or the model is no longer wanted.
                    if models::state(app, entry) != SttModelState::Error || wanted(app).is_none_or(|e| e.id != entry.id) {
                        continue;
                    }
                }
                if let Err(e) = models::start(app, entry) {
                    return crate::logx::warn("models", &format!("starter: {e}"));
                }
                asked = true;
            }
        }
        std::thread::sleep(LOOK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_model_speaks_the_language_of_the_computer() {
        for (l, id) in [
            (&["en"][..], DEFAULT),
            (&[], DEFAULT),
            (&["en", "ru", "ru"], DEFAULT),
            (&["en", "de", "en"], "tinyasr-fr-de"),
            (&["es", "en"], "tinyasr-en-es-it-pt"),
            (&["pl"], "tinyasr-pl-cs-sk"),
            (&["ja", "en"], "tinyasr-ja"),
            (&["kk", "ru", "en"], DEFAULT),
            (&["kk", "en"], "tinyasr-kk-ky"),
            (&["xx", "en"], DEFAULT),
        ] {
            assert_eq!(model_for(&langs(l)), id, "{l:?}");
        }
    }

    #[test]
    fn only_a_new_copy_is_set_up() {
        let mut fresh = Settings::default();
        first_choice(&mut fresh, &langs(&["ru"]));
        assert!(fresh.dictation.enabled);
        assert_eq!(fresh.dictation.model, DEFAULT);

        let mut done = Settings::default();
        done.general.onboarding_done = true;
        let mut chosen = Settings::default();
        chosen.dictation.model = "parakeet-tdt-0.6b-v3".into();
        for mut s in [done, chosen] {
            let before = s.clone();
            first_choice(&mut s, &langs(&["ru"]));
            assert_eq!(s, before);
        }
    }
}
