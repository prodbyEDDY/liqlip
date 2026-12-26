//! Text after recognition: local clean-up rules, replacements, optional pass through an AI service, API keys.
//! See docs/dictation.md §7. Dictated text is never logged, only codes and durations.

mod api;
pub mod edit;
mod guard;
mod key;
mod prompts;
mod provider;
mod rules;

use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::model::*;
use crate::{logx, settings};
use api::{Api, CloudError, Part, Request};

/// About an hour of speech. More does not go to the cloud.
const MAX_CLOUD_CHARS: usize = 60_000;

/// What the text goes through after recognition.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PolishOutcome {
    pub text: String,
    /// 0 = the cloud was not used.
    pub ms: i64,
    /// `"polish_failed"` / `"polish_timeout"` — the locally cleaned text is in `text`.
    pub notice: Option<String>,
}

/// Local rules only (fillers, voice commands, punctuation/capitals switches, replacements).
/// Pure; also applied to live segments. Line breaks at the edges are kept (a segment may be
/// just "new line"), spaces at the edges are not.
pub fn local(text: &str, settings: &DictationSettings) -> String {
    rules::finish(&rules::prepare(text, settings), settings, true)
}

/// "Press enter" at the end of a dictation: the text without it, and whether to press the key.
pub fn split_submit<'a>(text: &'a str, settings: &DictationSettings) -> (&'a str, bool) {
    if settings.voice_commands {
        rules::split_submit(text)
    } else {
        (text, false)
    }
}

/// The settings for a text that goes into `exe`: the app may have a preset of its own, or do
/// without the service.
pub fn for_app(settings: &DictationSettings, exe: &str) -> DictationSettings {
    let name = |e: &str| e.rsplit(['\\', '/']).next().unwrap_or(e).trim().to_lowercase();
    let mut s = settings.clone();
    let exe = name(exe);
    if let Some(app) = settings.polish.apps.iter().find(|a| !exe.is_empty() && name(&a.exe) == exe) {
        match app.preset {
            Some(preset) => s.polish.preset = preset,
            None => s.polish.enabled = false,
        }
    }
    s
}

/// Will [`run`] call the cloud for this text? (drives the `polishing` phase)
pub fn uses_cloud(app: &AppHandle, text: &str, settings: &DictationSettings) -> bool {
    settings.polish.enabled
        && text.chars().count() <= MAX_CLOUD_CHARS
        && worth_cloud(&rules::prepare(text, settings), settings)
        && has_key(app, settings.polish.provider)
}

/// Blocking: local rules, then the chosen service when enabled. Never fails: falls back to the local text.
/// `cancelled` is polled so Escape does not wait for the network. `previous` — the dictations this
/// one goes on with; the model sees them, the text of this one is all that comes back.
pub fn run(
    app: &AppHandle,
    text: &str,
    previous: &[String],
    settings: &DictationSettings,
    cancelled: &dyn Fn() -> bool,
) -> PolishOutcome {
    let provider = settings.polish.provider;
    run_with(|| api::api(provider), || key::get(app, provider), text, previous, settings, cancelled)
}

/// Open the connection to the service while the user is still speaking. Returns at once; does
/// nothing when polish is off (unless `edit`, which needs it anyway) or no key is saved, or when
/// it ran within the last minute.
pub fn prewarm(app: &AppHandle, edit: bool) {
    let polish = settings::get(app).dictation.polish;
    if !edit && !polish.enabled {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("liqlip-polish-warm".into()).spawn(move || {
        if has_key(&app, polish.provider) {
            if let Some(api) = api::api(polish.provider) {
                api.prewarm();
            }
        }
    });
}

/// Is a key of this service saved?
pub fn has_key(app: &AppHandle, provider: PolishProvider) -> bool {
    key::get(app, provider).is_some()
}

fn worth_cloud(prepared: &str, s: &DictationSettings) -> bool {
    prompts::has_task(s) && guard::words(prepared).len() >= s.polish.min_words.max(1) as usize
}

fn run_with(
    api: impl FnOnce() -> Option<Api>,
    key: impl FnOnce() -> Option<String>,
    text: &str,
    previous: &[String],
    s: &DictationSettings,
    cancelled: &dyn Fn() -> bool,
) -> PolishOutcome {
    let prepared = rules::prepare(text, s);
    let local = rules::finish(&prepared, s, true);
    if !s.polish.enabled || !worth_cloud(&prepared, s) || cancelled() {
        return PolishOutcome { text: local, ms: 0, notice: None };
    }
    let started = Instant::now();
    let result = key().ok_or(CloudError::Key).and_then(|key| {
        let api = api().ok_or(CloudError::Network)?;
        cloud(&api, key, &prepared, previous, s, cancelled)
    });
    let ms = started.elapsed().as_millis().max(1) as i64;
    match result {
        Ok(text) => PolishOutcome { text, ms, notice: None },
        Err(CloudError::Cancelled) => PolishOutcome { text: local, ms, notice: None },
        Err(e) => {
            logx::warn("dictation", &format!("polish: {}, {ms} ms", e.code()));
            let notice = if e == CloudError::Timeout { "polish_timeout" } else { "polish_failed" };
            PolishOutcome { text: local, ms, notice: Some(notice.into()) }
        }
    }
}

/// The pass of the model over [`rules::prepare`]d text, then the switches and replacements.
fn cloud(
    api: &Api,
    key: String,
    prepared: &str,
    previous: &[String],
    s: &DictationSettings,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, CloudError> {
    let input = rules::resolve(prepared);
    if input.chars().count() > MAX_CLOUD_CHARS {
        return Err(CloudError::Request);
    }
    // Dictated line breaks at the edges are put back as they were.
    let core = input.trim();
    let at = input.len() - input.trim_start().len();
    let (before, after) = (&input[..at], &input[at + core.len()..]);

    let preset = s.polish.preset;
    let parts = if guard::splits(preset) { guard::split(core) } else { vec![(core.to_string(), String::new())] };
    let request = Request { key, model: provider::model(&s.polish), system: prompts::system(s) };
    let messages =
        // Only the first part goes on with what was said before.
        parts
            .iter()
            .enumerate()
            .map(|(i, (t, _))| Part { user: prompts::user(t, if i == 0 { previous } else { &[] }), max_tokens: max_tokens(t, preset) })
            .collect();
    let answers = api.ask(request, messages, Duration::from_secs(s.polish.timeout_sec.into()), cancelled)?;

    let mut out = String::from(before);
    for ((part, gap), answer) in parts.iter().zip(answers) {
        out.push_str(&guard::accept(part, &answer, preset, &s.vocabulary, previous).ok_or(CloudError::Answer)?);
        out.push_str(gap);
    }
    out.push_str(after);
    // "- " of a list and a format the user asked for are not the switches' business.
    let switches = !matches!(preset, PolishPreset::Notes | PolishPreset::Custom);
    Ok(rules::finish(&out, s, switches))
}

/// Room for the answer (a token per character is more than any language needs) and for a
/// little thinking, which counts as output.
fn max_tokens(text: &str, preset: PolishPreset) -> u32 {
    let n = text.chars().count() as u32;
    let answer = if guard::splits(preset) || preset == PolishPreset::Message { n * 3 / 2 } else { n * 2 };
    (answer + 2048).min(64_000)
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|_| "failed: worker".to_string())?
}

/// Is a key of this service saved.
#[tauri::command]
pub async fn dictation_key_status(app: AppHandle, provider: PolishProvider) -> Result<ApiKeyStatus, String> {
    blocking(move || Ok(key::status(&app, provider))).await
}

/// Save the key (DPAPI).
#[tauri::command]
pub async fn dictation_key_set(app: AppHandle, provider: PolishProvider, key: String) -> Result<ApiKeyStatus, String> {
    let status = blocking(move || key::set(&app, provider, &key)).await?;
    super::triggers::key_changed();
    Ok(status)
}

/// Delete the key.
#[tauri::command]
pub async fn dictation_key_clear(app: AppHandle, provider: PolishProvider) -> Result<(), String> {
    blocking(move || key::clear(&app, provider)).await?;
    super::triggers::key_changed();
    Ok(())
}

/// Check the key with its service (`invalid: key`, `failed: network`, …).
#[tauri::command]
pub async fn dictation_key_test(app: AppHandle, provider: PolishProvider) -> Result<(), String> {
    blocking(move || {
        let key = key::get(&app, provider).ok_or(CloudError::Key.code())?;
        let api = api::api(provider).ok_or(CloudError::Network.code())?;
        let polish = settings::get(&app).dictation.polish;
        // The service on the page may be ahead of the saved settings.
        let model = if polish.provider == provider { provider::model(&polish) } else { provider::default_model(provider).into() };
        api.check(&key, &model, Duration::from_secs(15)).map_err(|e| e.code().to_string())
    })
    .await
}

/// Run the polish step on a sample. Unlike a dictation it ignores `enabled` and `minWords`,
/// and an error is an error.
#[tauri::command]
pub async fn dictation_polish_test(app: AppHandle, text: String) -> Result<String, String> {
    blocking(move || {
        let s = settings::get(&app).dictation;
        let prepared = rules::prepare(&text, &s);
        if prepared.trim().is_empty() {
            return Err("invalid: text".into());
        }
        if !prompts::has_task(&s) {
            return Err("invalid: prompt".into());
        }
        let key = key::get(&app, s.polish.provider).ok_or(CloudError::Key.code())?;
        let api = api::api(s.polish.provider).ok_or(CloudError::Network.code())?;
        cloud(&api, key, &prepared, &[], &s, &|| false).map_err(|e| e.code().to_string())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::api::mock::{error, message, serve, Reply, Server};
    use super::*;

    fn settings() -> DictationSettings {
        let mut s = DictationSettings::default();
        s.polish.enabled = true;
        s.polish.timeout_sec = 3;
        s
    }

    fn go(server: &Server, text: &str, s: &DictationSettings) -> PolishOutcome {
        run_with(|| Some(server.api.clone()), || Some("test-key".into()), text, &[], s, &|| false)
    }

    fn sent(server: &Server, n: usize) -> serde_json::Value {
        serde_json::from_str(server.requests.lock()[n].split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    #[test]
    fn cloud_text_replaces_the_local_one() {
        let server = serve(|_, _| message("Напиши письмо Васе, что встреча на гитхабе в четверг.", "end_turn"));
        let mut s = settings();
        s.replacements = vec![Replacement { from: "гитхабе".into(), to: "GitHub".into() }];
        let r = go(&server, "напиши письмо васе что встреча на гитхабе в четверг", &s);
        assert_eq!(r.text, "Напиши письмо Васе, что встреча на GitHub в четверг.");
        assert_eq!(r.notice, None);
        assert!(r.ms > 0);
        let body = sent(&server, 0);
        assert_eq!(
            body["messages"][0]["content"],
            "<dictation>напиши письмо васе что встреча на гитхабе в четверг</dictation>"
        );
    }

    #[test]
    fn failures_fall_back_to_local_text() {
        let text = "раз ,  два , три , четыре";
        let want = "раз, два, три, четыре";
        for (reply, notice) in [
            (|| error(401, "", "authentication_error", None), "polish_failed"),
            (|| error(429, "retry-after: 60\r\n", "rate_limit_error", None), "polish_failed"),
            (|| message("I'm sorry, but I can't help with that request.", "end_turn"), "polish_failed"),
            (|| message("Раз, два", "max_tokens"), "polish_failed"),
            (|| message("", "end_turn"), "polish_failed"),
            (|| Reply::Hang, "polish_timeout"),
        ] as [(fn() -> Reply, &str); 6]
        {
            let server = serve(move |_, _| reply());
            let r = go(&server, text, &settings());
            assert_eq!((r.text.as_str(), r.notice.as_deref()), (want, Some(notice)));
        }
        let server = serve(|_, _| Reply::Drop);
        let r = run_with(|| Some(server.api.clone()), || None, text, &[], &settings(), &|| false);
        assert_eq!((r.text.as_str(), r.notice.as_deref()), (want, Some("polish_failed")));
        assert!(server.requests.lock().is_empty(), "no key, no request");
    }

    #[test]
    fn cancel_returns_local_text_without_a_notice() {
        let server = serve(|_, _| Reply::Hang);
        let t = Instant::now();
        let cancelled = || t.elapsed() > Duration::from_millis(100);
        let r = run_with(|| Some(server.api.clone()), || Some("k".into()), "раз два три четыре", &[], &settings(), &cancelled);
        assert_eq!((r.text.as_str(), r.notice), ("раз два три четыре", None));
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn no_request_when_not_needed() {
        let server = serve(|_, _| message("нет", "end_turn"));
        let mut off = settings();
        off.polish.enabled = false;
        let mut custom = settings();
        custom.polish.preset = PolishPreset::Custom;
        for (text, s) in [("раз два три четыре", &off), ("раз два три", &settings()), ("раз два три четыре", &custom), ("", &settings())] {
            assert_eq!(go(&server, text, s), PolishOutcome { text: text.into(), ms: 0, notice: None });
        }
        assert!(server.requests.lock().is_empty());
        let r = go(&server, &"слово ".repeat(11_000), &settings());
        assert_eq!(r.notice.as_deref(), Some("polish_failed"));
        assert!(server.requests.lock().is_empty(), "too long");
    }

    #[test]
    fn the_thread_goes_along_but_does_not_come_back() {
        let previous = ["Открой в Cursor файл package.json.".to_string()];
        let ask = |answer: &'static str| {
            let server = serve(move |_, _| message(answer, "end_turn"));
            let r = run_with(|| Some(server.api.clone()), || Some("k".into()), "и обнови там реакт до последней", &previous, &settings(), &|| false);
            (r, sent(&server, 0)["messages"][0]["content"].as_str().unwrap().to_string())
        };
        let (r, body) = ask("И обнови там React до последней.");
        assert_eq!(r.text, "И обнови там React до последней.");
        assert_eq!(body, "<previous>\nОткрой в Cursor файл package.json.\n</previous>\n<dictation>и обнови там реакт до последней</dictation>");
        // Said again in front: taken off. In another way: the local text.
        assert_eq!(ask("Открой в Cursor файл package.json. И обнови там React до последней.").0.text, "И обнови там React до последней.");
        let mixed = ask("И обнови там React. Открой в Cursor файл package.json.").0;
        assert_eq!((mixed.text.as_str(), mixed.notice.as_deref()), ("и обнови там реакт до последней", Some("polish_failed")));
    }

    #[test]
    fn line_breaks_at_the_edges_survive() {
        let server = serve(|_, _| message("Раз, два, три, четыре.", "end_turn"));
        let mut s = settings();
        s.voice_commands = true;
        assert_eq!(go(&server, "раз два три четыре новая строка", &s).text, "Раз, два, три, четыре.\n");
        assert_eq!(sent(&server, 0)["messages"][0]["content"], "<dictation>раз два три четыре</dictation>");
    }

    #[test]
    fn switches_apply_to_the_answer_but_not_to_lists() {
        let server = serve(|_, _| message("- Раз, два.\n- Три, четыре.", "end_turn"));
        let mut s = settings();
        s.punctuation = false;
        s.polish.preset = PolishPreset::Notes;
        assert_eq!(go(&server, "раз два три четыре", &s).text, "- Раз, два.\n- Три, четыре.");
        s.polish.preset = PolishPreset::Formal;
        assert_eq!(go(&server, "раз два три четыре", &s).text, "Раз два\nТри четыре");
    }

    #[test]
    fn long_text_goes_in_parts() {
        let server = serve(|_, r| {
            let v: serde_json::Value = serde_json::from_str(r.split_once("\r\n\r\n").unwrap().1).unwrap();
            let user = v["messages"][0]["content"].as_str().unwrap();
            message(user.trim_start_matches(prompts::OPEN).trim_end_matches(prompts::CLOSE), "end_turn")
        });
        let text = "Это обычное предложение.\nЗа ним второе. ".repeat(250);
        let r = go(&server, &text, &settings());
        assert_eq!((r.text.as_str(), r.notice), (text.trim_end(), None));
        assert!(server.requests.lock().len() >= 5);
        let mut notes = settings();
        notes.polish.preset = PolishPreset::Notes;
        let before = server.requests.lock().len();
        go(&server, &text, &notes);
        assert_eq!(server.requests.lock().len(), before + 1);
    }

    #[test]
    fn an_app_has_a_preset_of_its_own_or_none() {
        let mut s = settings();
        s.polish.apps = vec![
            AppPreset { exe: "Telegram.exe".into(), preset: Some(PolishPreset::Message) },
            AppPreset { exe: "putty.exe".into(), preset: None },
        ];
        let of = |exe: &str| {
            let p = for_app(&s, exe).polish;
            (p.enabled, p.preset)
        };
        assert_eq!(of("C:\\Users\\x\\Telegram\\telegram.exe"), (true, PolishPreset::Message));
        assert_eq!(of("PUTTY.EXE"), (false, PolishPreset::Code));
        assert_eq!(of("code.exe"), (true, PolishPreset::Code));
        assert_eq!(of(""), (true, PolishPreset::Code));
    }

    #[test]
    fn room_for_the_answer() {
        assert_eq!(max_tokens("", PolishPreset::Clean), 2048);
        assert_eq!(max_tokens(&"я".repeat(2000), PolishPreset::Clean), 5048);
        assert_eq!(max_tokens(&"я".repeat(60_000), PolishPreset::Notes), 64_000);
    }
}
