//! Settings: defaults (§9.4), atomic load/save of `settings.json`, version migration,
//! validation, `settings_get` / `settings_set`, broadcast of `settings:changed`, module
//! subscriptions, and the small "about" commands (`app_info`, `open_path`, `pick_exe`).
//! Coordinator file (W0). Modules react to changes through [`subscribe`]; hotkeys get a
//! synchronous hook ([`crate::hotkeys::apply_settings`]) because a taken chord must be
//! reported back in the same `SettingsResult`.

use crate::model::{
    DictationDevice, DictationEditResult, DictationInsert, DictationLive, DictationOverlayPosition, DictationSettings,
    DictationTrigger, PolishPreset, PolishProvider, PolishSettings, TriggerMode,
    AppMeta, Bounds, ClickAction, GeneralSettings, HotkeySettings, Language, McpSettings, MergeSeparator,
    OcrSettings, PathKind, PerKind, PickerSettings, Position, PrivacySettings, RememberSearch,
    Retention, ScreenshotSettings, Settings, SettingsError, SettingsErrorCode, SettingsResult,
    ShotAfterCapture, ShotCorner, ShotFormat, StackSettings, StorageSettings, ThemePref,
    WindowSettings,
};
use crate::{autostart, events, i18n_native, logx, theme};
use parking_lot::{Mutex, RwLock};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Manager};

pub const CURRENT_VERSION: u32 = 2;
const FILE: &str = "settings.json";

impl Default for Settings {
    /// ARCHITECTURE §9.4 defaults. `tests/fixtures/settings.default.json` pins them and the
    /// browser mock (`src/lib/ipc/mock/settings.ts`) is tested against the same fixture.
    fn default() -> Self {
        Settings {
            version: CURRENT_VERSION,
            general: GeneralSettings {
                language: Language::System,
                theme: ThemePref::System,
                autostart: true,
                onboarding_done: false,
                update_check: default_update_check(),
            },
            picker: PickerSettings {
                position: Position::Center,
                center_row: false,
                monitor: "cursor".into(),
                hover_open: false,
                hints: false,
                favorites_first: false,
                click_action: ClickAction::Copy,
                close_on_copy: true,
                always_plain: false,
                bump_on_paste: false,
                remember_search: RememberSearch::Sec60,
                merge_separator: MergeSeparator::Newline,
                paste_keys: Vec::new(),
            },
            hotkeys: HotkeySettings {
                summon: "Alt + V".into(),
                stack_next: "Alt + Shift + V".into(),
                pause_toggle: String::new(),
                ignore_next: String::new(),
                shot_region: default_shot_region(),
                shot_screen: default_shot_screen(),
                shot_window: String::new(),
                shot_repeat: String::new(),
                shot_text: String::new(),
                dictation_last: default_dictation_last(),
                paste_plain: String::new(),
                shot_record: default_shot_record(),
            },
            storage: StorageSettings {
                retention: Retention::Month1,
                max_entries: 5000,
                max_size_mb: 1024,
                types: PerKind::splat(true),
            },
            privacy: PrivacySettings {
                respect_markers: true,
                ignored_apps: DEFAULT_IGNORED.iter().map(|s| s.to_string()).collect(),
                secret_patterns: true,
                count_install: default_count_install(),
            },
            stack: StackSettings { newline_after_paste: false },
            ocr: OcrSettings { enabled: true, language: "auto".into() },
            window: WindowSettings { settings_bounds: None },
            screenshot: ScreenshotSettings::default(),
            dictation: DictationSettings::default(),
            mcp: McpSettings::default(),
        }
    }
}

impl Default for ScreenshotSettings {
    /// ARCHITECTURE §18.10 defaults (W5).
    fn default() -> Self {
        ScreenshotSettings {
            quick: false,
            magnifier: true,
            dimensions: true,
            sound: true,
            copy: true,
            save: true,
            folder: String::new(),
            file_name: "Liqlip {date} {time}".into(),
            format: ShotFormat::Png,
            jpg_quality: 90,
            after_capture: ShotAfterCapture::Overlay,
            corner: ShotCorner::Left,
            timeout: 10,
            record_mic: false,
            record_sound: true,
        }
    }
}

impl Default for PolishSettings {
    fn default() -> Self {
        PolishSettings {
            // Nothing happens until the user saves a key of their own.
            enabled: true,
            provider: PolishProvider::Anthropic,
            preset: PolishPreset::Code,
            prompt: String::new(),
            translate_to: "en".into(),
            model: String::new(),
            timeout_sec: 8,
            min_words: 4,
            apps: Vec::new(),
        }
    }
}

impl Default for McpSettings {
    fn default() -> Self {
        McpSettings { enabled: true }
    }
}

impl Default for DictationSettings {
    /// v1.2 defaults (docs/dictation.md).
    fn default() -> Self {
        DictationSettings {
            enabled: false,
            // The second is for a mouse button that sends it; laptops have no number pad.
            triggers: ["RAlt", "Ctrl + Num0"].map(|k| DictationTrigger { input: k.into(), mode: TriggerMode::Auto }).into(),
            edit_triggers: vec![DictationTrigger { input: DEFAULT_EDIT_KEY.into(), mode: TriggerMode::Hold }],
            edit_result: DictationEditResult::Replace,
            model: String::new(),
            language: "auto".into(),
            live: DictationLive::Preview,
            device: DictationDevice::Auto,
            threads: 0,
            unload_after_min: 10,
            preload: false,
            mic: String::new(),
            punctuation: true,
            capitalization: true,
            remove_fillers: true,
            voice_commands: false,
            trailing_space: true,
            insert: DictationInsert::Auto,
            restore_clipboard: true,
            history: true,
            sounds: true,
            mute_audio: false,
            silence_stop_sec: 0,
            max_minutes: 10,
            overlay: DictationOverlayPosition::Bottom,
            replacements: Vec::new(),
            vocabulary: Vec::new(),
            polish: PolishSettings::default(),
        }
    }
}

/// Held on its own this key does nothing in other apps. A Mac laptop has no right Control.
const DEFAULT_EDIT_KEY: &str = if cfg!(target_os = "macos") { "RWin" } else { "RCtrl" };

/// Password managers: they usually mark their copies, this catches the rest.
#[cfg(not(target_os = "macos"))]
const DEFAULT_IGNORED: [&str; 4] = ["keepass.exe", "keepassxc.exe", "1password.exe", "bitwarden.exe"];
#[cfg(target_os = "macos")]
const DEFAULT_IGNORED: [&str; 5] = ["Passwords.app", "Keychain Access.app", "KeePassXC.app", "1Password.app", "Bitwarden.app"];

/// `hotkeys.shotRegion` default (W5) — also the `serde(default)` of the field in `model.rs`.
pub(crate) fn default_shot_region() -> String {
    // A Mac keyboard has no PrtSc; ⌘⇧3 and ⌘⇧4 are the system's own screenshots.
    if cfg!(target_os = "macos") { "Alt + Shift + 4" } else { "PrtSc" }.into()
}

/// `hotkeys.shotScreen` default (W5) — also the `serde(default)` of the field in `model.rs`.
pub(crate) fn default_shot_screen() -> String {
    if cfg!(target_os = "macos") { "Alt + Shift + 3" } else { "Ctrl + PrtSc" }.into()
}

/// `hotkeys.shotRecord` default (§21) — also the `serde(default)` of the field in `model.rs`.
/// Nothing on a Mac: there is no recording there yet.
pub(crate) fn default_shot_record() -> String {
    if cfg!(target_os = "macos") { "" } else { "Shift + PrtSc" }.into()
}

/// `hotkeys.dictationLast` default — also the `serde(default)` of the field in `model.rs`.
pub(crate) fn default_dictation_last() -> String {
    "Alt + Shift + Z".into()
}

/// `general.updateCheck` default — also the `serde(default)` of the field in `model.rs`.
pub(crate) fn default_update_check() -> bool {
    true
}

/// `privacy.countInstall` default — also the `serde(default)` of the field in `model.rs`.
pub(crate) fn default_count_install() -> bool {
    true
}

// ── State ───────────────────────────────────────────────────────────────────

type Subscriber = Arc<dyn Fn(&Settings, &Settings) + Send + Sync>;

/// Managed state (`app.manage`), created in `setup()` step 3 before any window exists.
///
/// Locks (W3): `write` serializes read-modify-write + save (`settings_set`, bounds patches)
/// and is never held while anyone is notified; `announced` serializes the notifications
/// (subscribers, `settings:changed`, the theme) AFTER `write` is released, in commit order.
/// Nothing ever takes `write` while holding `announced`.
pub struct SettingsStore {
    path: PathBuf,
    current: RwLock<Settings>,
    /// Serializes whole read-modify-write operations (`settings_set`, bounds patches).
    write: Mutex<()>,
    /// Commit counter (incremented under `write`): the order notifications must follow.
    seq: AtomicU64,
    /// The last announced change and the settings it announced.
    announced: Mutex<(u64, Settings)>,
    subscribers: Mutex<Vec<Subscriber>>,
}

/// A saved change not announced yet (see [`SettingsStore::announce`]).
struct Pending {
    seq: u64,
    next: Settings,
}

impl SettingsStore {
    /// Load `settings.json` from `data_dir` (missing → defaults). Never fails: unreadable
    /// or partially invalid files degrade field by field to the defaults (logged). The
    /// file itself is only rewritten on the next change.
    pub fn load(data_dir: &Path) -> SettingsStore {
        let path = data_dir.join(FILE);
        let settings = match read_retrying(&path) {
            Ok(raw) => {
                let (s, clean) = parse_lenient(&raw);
                if !clean {
                    logx::warn("settings", "settings.json had invalid fields; defaults used for them");
                    // The next change rewrites the file from what was understood: keep the
                    // original for the user (one copy, overwritten next time).
                    if let Err(e) = std::fs::write(data_dir.join(INVALID_COPY), &raw) {
                        logx::warn("settings", &format!("keeping a copy of settings.json failed: {e}"));
                    }
                }
                s
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                logx::warn("settings", &format!("read failed ({e}); using defaults"));
                Settings::default()
            }
        };
        SettingsStore {
            path,
            current: RwLock::new(settings.clone()),
            write: Mutex::new(()),
            seq: AtomicU64::new(0),
            announced: Mutex::new((0, settings)),
            subscribers: Mutex::new(Vec::new()),
        }
    }

    /// Step 1 of `settings_set`, under the write lock: validate, run the synchronous side
    /// effects (`side(prev, next, errors)` — hotkeys, autostart), save, publish. Returns the
    /// result and, if anything changed, the change to [`Self::announce`] once the lock is gone.
    fn commit(
        &self,
        settings: Settings,
        side: impl FnOnce(&Settings, &mut Settings, &mut Vec<SettingsError>),
    ) -> (SettingsResult, Option<Pending>) {
        let _guard = self.write.lock();
        let prev = self.current.read().clone();
        let (mut next, mut errors) = validate(&prev, settings);
        side(&prev, &mut next, &mut errors);
        let pending = (next != prev).then(|| {
            // A failed write keeps the change for this session (logged) — the side effects
            // already happened, so refusing now would leave a half-applied state.
            if let Err(e) = self.save(&next) {
                logx::warn("settings", &format!("save failed: {e}"));
            }
            *self.current.write() = next.clone();
            Pending { seq: self.seq.fetch_add(1, Ordering::SeqCst) + 1, next: next.clone() }
        });
        (SettingsResult { settings: next, errors }, pending)
    }

    /// Step 2, with the write lock released: `notify(prev, next)` under the announcement lock,
    /// where `prev` is what was last announced. Two concurrent changes can reach here in either
    /// order; a change older than the last announced one is not announced again — the later
    /// announcement went from the state before both to the state after both, so subscribers
    /// never see settings go backwards and miss no field.
    fn announce(&self, p: Pending, notify: impl FnOnce(&Settings, &Settings)) {
        let mut last = self.announced.lock();
        if p.seq <= last.0 {
            return;
        }
        let prev = std::mem::replace(&mut last.1, p.next.clone());
        last.0 = p.seq;
        notify(&prev, &p.next);
    }

    fn subscribers(&self) -> Vec<Subscriber> {
        self.subscribers.lock().clone()
    }

    fn save(&self, s: &Settings) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
        write_durable(&self.path, &json)
    }
}

/// A copy of a `settings.json` that did not fully parse, kept before it is rewritten.
const INVALID_COPY: &str = "settings.json.invalid";

/// Read the file, retrying a transient failure (an antivirus or a sync tool holding it) a
/// few times: giving up too early would start on the defaults and the next change would
/// overwrite the user's real file with them. `NotFound` is final at once.
fn read_retrying(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut last = None;
    for delay in [0u64, 50, 150, 300] {
        std::thread::sleep(std::time::Duration::from_millis(delay));
        match std::fs::read(path) {
            Ok(raw) => return Ok(raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("read failed")))
}

/// Atomic AND durable replace (W3): `<file>.tmp` is written and flushed to the disk
/// (`sync_all` → FlushFileBuffers) before it is renamed over the target. Without the flush, a
/// power loss right after the rename can leave an empty `settings.json` — every setting,
/// the user's ignored apps included, would silently fall back to the defaults.
fn write_durable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Current settings (a clone; cheap — read lock only).
pub fn get(app: &AppHandle) -> Settings {
    app.state::<SettingsStore>().current.read().clone()
}

/// Register `f(old, new)`, called after every applied change (from the thread that ran
/// `settings_set`, after the file is saved, before `settings:changed` is emitted). The
/// settings write lock is NOT held (W3): a subscriber may read [`get`], wait for the main
/// thread or patch the window bounds. It runs under the announcement lock, so it must stay
/// quick and must NOT call `settings_set` (that would wait for itself). `old` is the
/// previously announced state. Call from a module's `init`/`start` in `setup()`.
pub fn subscribe(app: &AppHandle, f: impl Fn(&Settings, &Settings) + Send + Sync + 'static) {
    app.state::<SettingsStore>().subscribers.lock().push(Arc::new(f));
}

/// Persist the settings window geometry without broadcasting (not UI-observable).
pub fn patch_window_bounds(app: &AppHandle, bounds: Bounds) {
    let store = app.state::<SettingsStore>();
    let _guard = store.write.lock();
    let mut next = store.current.read().clone();
    if next.window.settings_bounds == Some(bounds) {
        return;
    }
    next.window.settings_bounds = Some(bounds);
    let (next, errors) = validate(&store.current.read().clone(), next);
    if !errors.is_empty() {
        return;
    }
    if let Err(e) = store.save(&next) {
        logx::warn("settings", &format!("save bounds failed: {e}"));
    }
    *store.current.write() = next;
}

/// `setup()` step 3, before any window or subscriber exists: change the settings and save them.
pub fn prepare(app: &AppHandle, change: impl FnOnce(&mut Settings)) {
    let store = app.state::<SettingsStore>();
    let mut next = get(app);
    change(&mut next);
    if let (_, Some(p)) = store.commit(next, |_, _, _| {}) {
        store.announce(p, |_, _| {});
    }
}

/// `setup()` step 3, right after `manage`: reconcile launch-on-login with the setting.
/// (The theme is applied in step 9, once the windows exist.)
pub fn apply_startup(app: &AppHandle) {
    autostart::sync_startup(app, get(app).general.autostart);
}

// ── Load: migration + field-level leniency ──────────────────────────────────

/// Bring a parsed file up to [`CURRENT_VERSION`]. v1 is the first version: a missing
/// `version` means v1; a NEWER file (downgrade) is read leniently and logged. v2 (1.2.1): the
/// `code` preset became the default of the polish step; `clean`, the default before it, moves on.
fn migrate(mut file: Value) -> Value {
    let version = file.get("version").and_then(Value::as_u64).unwrap_or(1);
    // One step per version.
    if version < 2 {
        if let Some(preset) = file.pointer_mut("/dictation/polish/preset").filter(|p| **p == "clean") {
            *preset = Value::from("code");
        }
    }
    // Settings from before `provider` name the only model there was; now that is "", so that a
    // later default reaches everyone.
    if let Some(p) = file.pointer_mut("/dictation/polish").and_then(Value::as_object_mut).filter(|p| !p.contains_key("provider")) {
        if p.get("model").is_some_and(|m| m == "claude-haiku-5-5") {
            p.insert("model".into(), Value::from(""));
        }
    }
    // Settings from before `editTriggers`: its default key may be a dictation key already.
    if let Some(d) = file.get_mut("dictation").and_then(Value::as_object_mut).filter(|d| !d.contains_key("editTriggers")) {
        let taken = d.get("triggers").and_then(Value::as_array).is_some_and(|t| {
            t.iter().filter_map(|t| t.get("input")?.as_str()).any(|i| i.trim().eq_ignore_ascii_case(DEFAULT_EDIT_KEY))
        });
        if taken {
            d.insert("editTriggers".into(), Value::Array(Vec::new()));
        }
    }
    if version > u64::from(CURRENT_VERSION) {
        logx::warn("settings", &format!("settings.json v{version} is newer than this build; reading as v{CURRENT_VERSION}"));
    }
    if let Value::Object(map) = &mut file {
        map.insert("version".into(), Value::from(CURRENT_VERSION));
    }
    file
}

/// A `settings.json` read field by field exactly like at start-up ([`parse_lenient`]:
/// migration, a field that does not fit keeps its default, semantic validation). Used to
/// restore the settings of a backup (`import::commands`, FIX-03), so one broken field no
/// longer throws away the whole file.
pub(crate) fn parse_file(raw: &[u8]) -> Settings {
    parse_lenient(raw).0
}

/// Overlay the file onto the defaults one field at a time; a field whose value does not
/// deserialize (wrong type, unknown enum value) keeps its default. Returns the settings
/// and whether the file was fully valid.
fn parse_lenient(raw: &[u8]) -> (Settings, bool) {
    let defaults = Settings::default();
    let Ok(file) = serde_json::from_slice::<Value>(raw) else {
        return (defaults, false);
    };
    let file = migrate(file);
    let Ok(mut acc) = serde_json::to_value(&defaults) else {
        return (defaults, false);
    };
    let sections: Vec<(String, Value)> = match &acc {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => Vec::new(),
    };
    let fits = |v: &Value| serde_json::from_value::<Settings>(v.clone()).is_ok();
    let mut clean = file.is_object();
    for (section, def) in sections {
        let Some(file_sec) = file.get(&section) else { continue };
        match (&def, file_sec) {
            (Value::Object(fields), Value::Object(_)) => {
                for field in fields.keys() {
                    let Some(fv) = file_sec.get(field) else { continue };
                    let mut cand = acc.clone();
                    cand[&section][field] = overlay_nested(&cand[&section][field], fv);
                    if fits(&cand) {
                        acc = cand;
                    } else {
                        clean = false;
                    }
                }
            }
            _ => {
                let mut cand = acc.clone();
                cand[&section] = file_sec.clone();
                if fits(&cand) {
                    acc = cand;
                } else {
                    clean = false;
                }
            }
        }
    }
    let mut parsed: Settings = serde_json::from_value(acc).unwrap_or_else(|_| defaults.clone());
    // A hand-edited duplicate must not send the whole list back to the defaults (`validate`
    // refuses lists with duplicates): keep the first entry (W4, FIX-17). The file was not taken
    // as is, so it counts as not clean — the original is kept as `settings.json.invalid`.
    let apps_dup = dedup_case_insensitive(&mut parsed.privacy.ignored_apps, |a| a.as_str());
    let keys_dup = dedup_case_insensitive(&mut parsed.picker.paste_keys, |k| k.exe.as_str());
    let (s, errors) = validate(&defaults, parsed);
    (s, clean && !apps_dup && !keys_dup && errors.is_empty())
}

/// A nested object (`storage.types`) is overlaid key by key onto its default, so a key added
/// in a later version (`screenshot`, W5) keeps its default while the user's other values stay;
/// keys the default does not know are dropped. Anything else is taken as is.
fn overlay_nested(default: &Value, file: &Value) -> Value {
    match (default, file) {
        (Value::Object(def), Value::Object(f)) => {
            let mut merged = def.clone();
            for (k, v) in f {
                if merged.contains_key(k) {
                    merged.insert(k.clone(), v.clone());
                }
            }
            Value::Object(merged)
        }
        _ => file.clone(),
    }
}

/// Drop every entry whose key equals an earlier one, ignoring case and surrounding spaces
/// (the same comparison as `validate`'s duplicate check). `true` if anything was dropped.
fn dedup_case_insensitive<T>(items: &mut Vec<T>, key: impl Fn(&T) -> &str) -> bool {
    let before = items.len();
    let mut seen = std::collections::HashSet::new();
    items.retain(|it| seen.insert(key(it).trim().to_lowercase()));
    items.len() != before
}

// ── Validation ──────────────────────────────────────────────────────────────

const MAX_PATH_CHARS: usize = 260;

fn invalid(errors: &mut Vec<SettingsError>, field: &str) {
    errors.push(SettingsError { field: field.into(), code: SettingsErrorCode::Invalid });
}

fn bad_name(s: &str, max: usize) -> bool {
    s.is_empty() || s.chars().count() > max || s.chars().any(char::is_control)
}

/// Semantic checks the type system can't express. Every invalid field keeps its `prev`
/// value and yields `{ field, code: "invalid" }`; valid fields are applied. Strings are
/// trimmed. (Type-level garbage — wrong JSON types, unknown enum values — is rejected by
/// Tauri's argument deserialization before `settings_set` runs.)
pub(crate) fn validate(prev: &Settings, mut next: Settings) -> (Settings, Vec<SettingsError>) {
    let mut errors = Vec::new();

    if next.version != CURRENT_VERSION {
        next.version = CURRENT_VERSION;
        invalid(&mut errors, "version");
    }

    next.picker.monitor = next.picker.monitor.trim().to_string();
    if bad_name(&next.picker.monitor, 256) {
        next.picker.monitor = prev.picker.monitor.clone();
        invalid(&mut errors, "picker.monitor");
    }

    for pk in &mut next.picker.paste_keys {
        pk.exe = pk.exe.trim().to_string();
    }
    let keys_ok = next.picker.paste_keys.len() <= 500
        && next.picker.paste_keys.iter().all(|k| !bad_name(&k.exe, MAX_PATH_CHARS))
        && !has_case_insensitive_dupes(next.picker.paste_keys.iter().map(|k| k.exe.as_str()));
    if !keys_ok {
        next.picker.paste_keys = prev.picker.paste_keys.clone();
        invalid(&mut errors, "picker.pasteKeys");
    }

    for (field, value, old) in [
        ("hotkeys.summon", &mut next.hotkeys.summon, &prev.hotkeys.summon),
        ("hotkeys.stackNext", &mut next.hotkeys.stack_next, &prev.hotkeys.stack_next),
        ("hotkeys.pauseToggle", &mut next.hotkeys.pause_toggle, &prev.hotkeys.pause_toggle),
        ("hotkeys.ignoreNext", &mut next.hotkeys.ignore_next, &prev.hotkeys.ignore_next),
        ("hotkeys.shotRegion", &mut next.hotkeys.shot_region, &prev.hotkeys.shot_region),
        ("hotkeys.shotScreen", &mut next.hotkeys.shot_screen, &prev.hotkeys.shot_screen),
        ("hotkeys.shotWindow", &mut next.hotkeys.shot_window, &prev.hotkeys.shot_window),
        ("hotkeys.shotRepeat", &mut next.hotkeys.shot_repeat, &prev.hotkeys.shot_repeat),
        ("hotkeys.shotText", &mut next.hotkeys.shot_text, &prev.hotkeys.shot_text),
        ("hotkeys.dictationLast", &mut next.hotkeys.dictation_last, &prev.hotkeys.dictation_last),
        ("hotkeys.pastePlain", &mut next.hotkeys.paste_plain, &prev.hotkeys.paste_plain),
        ("hotkeys.shotRecord", &mut next.hotkeys.shot_record, &prev.hotkeys.shot_record),
    ] {
        *value = value.trim().to_string();
        // "" = not set. Parsing the chord itself is the hotkey engine's job (W1-D).
        if value.chars().count() > 64 || value.chars().any(char::is_control) {
            *value = old.clone();
            invalid(&mut errors, field);
        }
    }

    if !(0..=10_000_000).contains(&next.storage.max_entries) {
        next.storage.max_entries = prev.storage.max_entries;
        invalid(&mut errors, "storage.maxEntries");
    }
    if !(0..=1_048_576).contains(&next.storage.max_size_mb) {
        next.storage.max_size_mb = prev.storage.max_size_mb;
        invalid(&mut errors, "storage.maxSizeMb");
    }

    for app in &mut next.privacy.ignored_apps {
        *app = app.trim().to_string();
    }
    let apps_ok = next.privacy.ignored_apps.len() <= 1000
        && next.privacy.ignored_apps.iter().all(|a| !bad_name(a, MAX_PATH_CHARS))
        && !has_case_insensitive_dupes(next.privacy.ignored_apps.iter().map(String::as_str));
    if !apps_ok {
        next.privacy.ignored_apps = prev.privacy.ignored_apps.clone();
        invalid(&mut errors, "privacy.ignoredApps");
    }

    next.ocr.language = next.ocr.language.trim().to_string();
    let lang = &next.ocr.language;
    let lang_ok = !lang.is_empty()
        && lang.len() <= 35
        && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !lang_ok {
        next.ocr.language = prev.ocr.language.clone();
        invalid(&mut errors, "ocr.language");
    }

    validate_screenshot(&prev.screenshot, &mut next.screenshot, &mut errors);
    validate_dictation(&prev.dictation, &mut next.dictation, &mut errors);

    if let Some(b) = next.window.settings_bounds {
        let ok = (100..=100_000).contains(&b.w)
            && (100..=100_000).contains(&b.h)
            && b.x.abs() <= 100_000
            && b.y.abs() <= 100_000;
        if !ok {
            next.window.settings_bounds = prev.window.settings_bounds;
            invalid(&mut errors, "window.settingsBounds");
        }
    }

    (next, errors)
}

/// Characters Windows does not allow in a file name (learn.microsoft.com, "Naming Files, Paths,
/// and Namespaces"); the `{date} {time} {app} {n}` placeholders are expanded by W6-A.
const FILE_NAME_FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// `screenshot.*` (W5, §18.10): folder = "" or a path; a file-name template without reserved
/// characters; JPG quality 60–100; QAO timeout 0–3600 s (the UI offers 0/5/10/30/60).
fn validate_screenshot(prev: &ScreenshotSettings, next: &mut ScreenshotSettings, errors: &mut Vec<SettingsError>) {
    next.folder = next.folder.trim().to_string();
    if next.folder.chars().count() > MAX_PATH_CHARS || next.folder.chars().any(char::is_control) {
        next.folder = prev.folder.clone();
        invalid(errors, "screenshot.folder");
    }
    next.file_name = next.file_name.trim().to_string();
    if bad_name(&next.file_name, 120) || next.file_name.contains(FILE_NAME_FORBIDDEN) {
        next.file_name = prev.file_name.clone();
        invalid(errors, "screenshot.fileName");
    }
    if !(60..=100).contains(&next.jpg_quality) {
        next.jpg_quality = prev.jpg_quality;
        invalid(errors, "screenshot.jpgQuality");
    }
    if next.timeout > 3600 {
        next.timeout = prev.timeout;
        invalid(errors, "screenshot.timeout");
    }
}

/// `dictation.*` (v1.2). The trigger grammar itself belongs to `dictation::triggers`.
fn validate_dictation(prev: &DictationSettings, next: &mut DictationSettings, errors: &mut Vec<SettingsError>) {
    for (field, list, old) in [
        ("dictation.triggers", &mut next.triggers, &prev.triggers),
        ("dictation.editTriggers", &mut next.edit_triggers, &prev.edit_triggers),
    ] {
        for t in list.iter_mut() {
            t.input = t.input.trim().to_string();
        }
        if list.len() > 8 || list.iter().any(|t| bad_name(&t.input, 64)) || has_case_insensitive_dupes(list.iter().map(|t| t.input.as_str())) {
            *list = old.clone();
            invalid(errors, field);
        }
    }
    let lang_ok = |s: &str| (2..=35).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !lang_ok(&next.language) {
        next.language = prev.language.clone();
        invalid(errors, "dictation.language");
    }
    if next.threads > 64 {
        next.threads = prev.threads;
        invalid(errors, "dictation.threads");
    }
    if !(-1..=1440).contains(&next.unload_after_min) {
        next.unload_after_min = prev.unload_after_min;
        invalid(errors, "dictation.unloadAfterMin");
    }
    if next.silence_stop_sec > 60 {
        next.silence_stop_sec = prev.silence_stop_sec;
        invalid(errors, "dictation.silenceStopSec");
    }
    if !(1..=60).contains(&next.max_minutes) {
        next.max_minutes = prev.max_minutes;
        invalid(errors, "dictation.maxMinutes");
    }
    if next.replacements.len() > 1000
        || next.replacements.iter().any(|r| bad_name(r.from.trim(), 200) || r.to.chars().count() > 2000)
    {
        next.replacements = prev.replacements.clone();
        invalid(errors, "dictation.replacements");
    }
    if next.vocabulary.len() > 1000 || next.vocabulary.iter().any(|w| bad_name(w.trim(), 100)) {
        next.vocabulary = prev.vocabulary.clone();
        invalid(errors, "dictation.vocabulary");
    }
    let p = &mut next.polish;
    if !(2..=60).contains(&p.timeout_sec) {
        p.timeout_sec = prev.polish.timeout_sec;
        invalid(errors, "dictation.polish.timeoutSec");
    }
    if p.prompt.chars().count() > 4000 {
        p.prompt = prev.polish.prompt.clone();
        invalid(errors, "dictation.polish.prompt");
    }
    if !lang_ok(&p.translate_to) {
        p.translate_to = prev.polish.translate_to.clone();
        invalid(errors, "dictation.polish.translateTo");
    }
    // A model belongs to its service.
    if p.provider != prev.polish.provider && p.model == prev.polish.model {
        p.model.clear();
    }
    if !p.model.is_empty() && bad_name(&p.model, 100) {
        p.model = prev.polish.model.clone();
        invalid(errors, "dictation.polish.model");
    }
    for a in &mut p.apps {
        a.exe = a.exe.trim().to_string();
    }
    if p.apps.len() > 500
        || p.apps.iter().any(|a| bad_name(&a.exe, MAX_PATH_CHARS))
        || has_case_insensitive_dupes(p.apps.iter().map(|a| a.exe.as_str()))
    {
        p.apps = prev.polish.apps.clone();
        invalid(errors, "dictation.polish.apps");
    }
}

fn has_case_insensitive_dupes<'a>(items: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = std::collections::HashSet::new();
    items.into_iter().any(|s| !seen.insert(s.to_lowercase()))
}

pub(crate) fn revert_hotkey(next: &mut HotkeySettings, prev: &HotkeySettings, field: &str) {
    match field {
        "hotkeys.summon" => next.summon = prev.summon.clone(),
        "hotkeys.stackNext" => next.stack_next = prev.stack_next.clone(),
        "hotkeys.pauseToggle" => next.pause_toggle = prev.pause_toggle.clone(),
        "hotkeys.ignoreNext" => next.ignore_next = prev.ignore_next.clone(),
        "hotkeys.shotRegion" => next.shot_region = prev.shot_region.clone(),
        "hotkeys.shotScreen" => next.shot_screen = prev.shot_screen.clone(),
        "hotkeys.shotWindow" => next.shot_window = prev.shot_window.clone(),
        "hotkeys.shotRepeat" => next.shot_repeat = prev.shot_repeat.clone(),
        "hotkeys.shotText" => next.shot_text = prev.shot_text.clone(),
        "hotkeys.dictationLast" => next.dictation_last = prev.dictation_last.clone(),
        "hotkeys.pastePlain" => next.paste_plain = prev.paste_plain.clone(),
        "hotkeys.shotRecord" => next.shot_record = prev.shot_record.clone(),
        _ => {}
    }
}

// ── Commands ────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn settings_get(app: AppHandle) -> Settings {
    get(&app)
}

/// Apply a full `Settings` object. Invalid / rejected fields keep their previous value and
/// are listed in `errors`; everything else is applied, saved atomically, broadcast
/// (`settings:changed` ⚑) and passed to subscribers. Never returns `Err` for field-level
/// problems — only for a broken state.
#[tauri::command]
pub async fn settings_set(app: AppHandle, settings: Settings) -> Result<SettingsResult, String> {
    let store = app.state::<SettingsStore>();
    // Under the write lock: validate, side effects that must report back in this result, save.
    let (result, pending) = store.commit(settings, |prev, next, errors| {
        // Dictation triggers first: a hotkey that clashes with one must not be registered.
        crate::dictation::triggers::check_settings(prev, next, errors);
        // Hotkeys (W1-D): always consult the engine — it rebinds changed chords and also
        // reports a chord that is still not active (taken at startup), after one retry. A
        // rejected chord keeps its previous binding.
        let hk_errors = crate::hotkeys::apply_settings(&app, &crate::hotkeys::active(prev), &crate::hotkeys::active(next));
        for e in &hk_errors {
            revert_hotkey(&mut next.hotkeys, &prev.hotkeys, &e.field);
        }
        errors.extend(hk_errors);
        // Launch on login — an explicit user action is applied in every build.
        if next.general.autostart != prev.general.autostart {
            if let Err(e) = autostart::set(&app, next.general.autostart) {
                logx::warn("settings", &format!("autostart: {e}"));
                next.general.autostart = prev.general.autostart;
                invalid(errors, "general.autostart");
            }
        }
    });
    // Lock released (W3): subscribers and the theme may wait for the main thread, which may
    // itself be waiting for the settings write lock — never both at once.
    if let Some(p) = pending {
        publish(&app, &store, p);
    }
    Ok(result)
}

fn publish(app: &AppHandle, store: &SettingsStore, p: Pending) {
    store.announce(p, |prev, next| {
        for s in store.subscribers() {
            s(prev, next);
        }
        events::settings_changed(app, next);
        if next.general.theme != prev.general.theme {
            theme::apply(app, next.general.theme);
            theme::emit_changed(app, next.general.theme);
        }
    });
}

/// The two switches of the recording panel keep their last position (§21.2).
pub(crate) fn remember_record(app: &AppHandle, mic: bool, sound: bool) {
    let store = app.state::<SettingsStore>();
    let mut next = get(app);
    next.screenshot.record_mic = mic;
    next.screenshot.record_sound = sound;
    if let Some(p) = store.commit(next, |_, _, _| {}).1 {
        publish(app, &store, p);
    }
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| format!("failed: {e}"))
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> Result<AppMeta, String> {
    let data = data_dir(&app)?;
    Ok(AppMeta {
        version: app.package_info().version.to_string(),
        data_dir: data.to_string_lossy().into_owned(),
        log_dir: data.join("logs").to_string_lossy().into_owned(),
    })
}

/// Open the data or log folder in Explorer (created first if missing).
#[tauri::command]
pub async fn open_path(app: AppHandle, which: PathKind) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = match which {
        PathKind::Data => data_dir(&app)?,
        PathKind::Logs => data_dir(&app)?.join("logs"),
        // The screenshot folder (INT-5): the setting, else `<Pictures>\Liqlip` — the same
        // resolver the commit writes into.
        PathKind::Shots => crate::screenshot::shot_folder(&get(&app).screenshot)?,
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("failed: {e}"))?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("failed: {e}"))
}

/// The developer's channel on Telegram, in the browser. A fixed address: pages never pass one.
#[tauri::command]
pub async fn open_channel(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url("https://t.me/slopsterz", None::<&str>).map_err(|e| format!("failed: {e}"))
}

/// Native "choose an .exe" dialog (ignored apps, paste chords). `null` = cancelled.
#[tauri::command]
pub async fn pick_exe(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let lang = i18n_native::resolve(get(&app).general.language);
    let (tx, rx) = tokio::sync::oneshot::channel();
    #[cfg_attr(target_os = "macos", allow(unused_mut))]
    let mut dialog = app
        .dialog()
        .file()
        .set_title(i18n_native::tr(lang, i18n_native::Key::PickExeTitle))
        .add_filter(i18n_native::tr(lang, i18n_native::Key::PickExeFilter), &[if cfg!(target_os = "macos") { "app" } else { "exe" }]);
    #[cfg(target_os = "macos")]
    let mut dialog = dialog.set_directory("/Applications");
    if let Some(win) = app.get_webview_window(events::SETTINGS) {
        dialog = dialog.set_parent(&win);
    }
    dialog.pick_file(move |picked| {
        let _ = tx.send(picked);
    });
    match rx.await.map_err(|_| "failed: dialog closed".to_string())? {
        None => Ok(None),
        Some(file) => file
            .into_path()
            .map(|p| Some(p.to_string_lossy().into_owned()))
            .map_err(|e| format!("invalid: {e}")),
    }
}

/// Native "save as" dialog for a text (sample lists, transcripts), written as UTF-8. The extension
/// of `name` is the type of the file.
/// The path; `null` = cancelled.
#[tauri::command]
pub async fn save_text_file(app: AppHandle, name: String, text: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let lang = i18n_native::resolve(get(&app).general.language);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let ext = if name.ends_with(".srt") { "srt" } else { "txt" };
    let mut dialog = app
        .dialog()
        .file()
        .set_title(i18n_native::tr(lang, i18n_native::Key::SaveTextTitle))
        .add_filter(i18n_native::tr(lang, i18n_native::Key::SaveTextFilter), &[ext])
        .set_file_name(name);
    if let Some(win) = app.get_webview_window(events::SETTINGS) {
        dialog = dialog.set_parent(&win);
    }
    dialog.save_file(move |picked| {
        let _ = tx.send(picked);
    });
    let Some(file) = rx.await.map_err(|_| "failed: dialog closed".to_string())? else { return Ok(None) };
    let path = file.into_path().map_err(|e| format!("invalid: {e}"))?;
    let shown = path.to_string_lossy().into_owned();
    tauri::async_runtime::spawn_blocking(move || std::fs::write(path, text))
        .await
        .map_err(|e| format!("failed: {e}"))?
        .map_err(|e| format!("failed: {e}"))?;
    Ok(Some(shown))
}

/// Native "choose a folder" dialog — the screenshot folder (INT-5, W6-F's snippet). Starts in
/// the current folder when it exists; parented to the settings window. `null` = cancelled.
/// tauri-plugin-dialog 2.7.1: `FileDialogBuilder::{set_title, set_directory, set_parent,
/// pick_folder}` (callback form, as `pick_exe`).
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let s = get(&app);
    let lang = i18n_native::resolve(s.general.language);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_title(i18n_native::tr(lang, i18n_native::Key::PickFolderTitle));
    if let Ok(dir) = crate::screenshot::shot_folder(&s.screenshot) {
        if dir.is_dir() {
            dialog = dialog.set_directory(dir);
        }
    }
    if let Some(win) = app.get_webview_window(events::SETTINGS) {
        dialog = dialog.set_parent(&win);
    }
    dialog.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });
    match rx.await.map_err(|_| "failed: dialog closed".to_string())? {
        None => Ok(None),
        Some(dir) => dir
            .into_path()
            .map(|p| Some(p.to_string_lossy().into_owned()))
            .map_err(|e| format!("invalid: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PasteChord, PasteKey};

    /// The cross-language defaults fixture: the browser mock is tested against the same
    /// file (`tests/settingsDefaults.test.mjs`), so TS and Rust defaults cannot drift.
    #[test]
    fn defaults_match_fixture() {
        let fixture = include_str!("../../tests/fixtures/settings.default.json");
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut expected: Value = serde_json::from_str(fixture).unwrap();
        // The fixture pins Windows; these are all a Mac changes.
        #[cfg(target_os = "macos")]
        {
            expected["hotkeys"]["shotRegion"] = "Alt + Shift + 4".into();
            expected["hotkeys"]["shotScreen"] = "Alt + Shift + 3".into();
            expected["hotkeys"]["shotRecord"] = "".into();
            expected["privacy"]["ignoredApps"] = serde_json::json!(DEFAULT_IGNORED);
            expected["dictation"]["editTriggers"][0]["input"] = DEFAULT_EDIT_KEY.into();
        }
        assert_eq!(serde_json::to_value(Settings::default()).unwrap(), expected);
    }

    #[test]
    fn the_edit_key_comes_to_old_settings_unless_it_is_taken() {
        let edit_keys = |triggers: &str| {
            let (s, clean) = parse_lenient(format!(r#"{{"version":2,"dictation":{{"triggers":{triggers}}}}}"#).as_bytes());
            assert!(clean);
            s.dictation.edit_triggers.into_iter().map(|t| (t.input, t.mode)).collect::<Vec<_>>()
        };
        assert_eq!(edit_keys(r#"[{"input":"RAlt","mode":"auto"}]"#), [(DEFAULT_EDIT_KEY.to_string(), TriggerMode::Hold)]);
        assert!(edit_keys(&format!(r#"[{{"input":"{DEFAULT_EDIT_KEY}","mode":"auto"}}]"#)).is_empty());
        // An emptied list stays empty.
        let (s, _) = parse_lenient(br#"{"version":2,"dictation":{"editTriggers":[]}}"#);
        assert!(s.dictation.edit_triggers.is_empty());
    }

    /// W5: a `settings.json` written by Liqlip 1.0 (no screenshot hotkeys, no `screenshot`
    /// section, `storage.types` without `screenshot`) loads without losing anything — every
    /// user value stays, the new fields take their defaults, and the file counts as clean
    /// (no `.invalid` copy). Strict deserialization (`serde(default)`) agrees, except the
    /// nested `types` key, which only the lenient loader fills (its default is `true`).
    #[test]
    fn a_v1_0_file_upgrades_without_loss() {
        let raw = include_str!("../../tests/fixtures/settings.v1.0.json");
        let (s, clean) = parse_lenient(raw.as_bytes());
        assert!(clean, "nothing in a 1.0 file is invalid");
        let d = Settings::default();
        assert_eq!(s.general.language, Language::Ru);
        assert_eq!(s.picker.position, Position::Left);
        assert_eq!(s.picker.paste_keys.len(), 1);
        assert_eq!(s.hotkeys.summon, "Ctrl + Shift + Space");
        assert_eq!(s.hotkeys.stack_next, "");
        assert_eq!(s.hotkeys.pause_toggle, "Alt + Shift + P");
        assert_eq!((s.hotkeys.shot_region.clone(), s.hotkeys.shot_screen.clone()), (default_shot_region(), default_shot_screen()));
        assert_eq!((s.hotkeys.shot_window.as_str(), s.hotkeys.shot_repeat.as_str(), s.hotkeys.shot_text.as_str()), ("", "", ""));
        assert_eq!(s.hotkeys.shot_record, default_shot_record());
        assert_eq!(s.storage.retention, Retention::Year1);
        assert!(!s.storage.types.code && !s.storage.types.image, "the user's type toggles stay");
        assert!(s.storage.types.text && s.storage.types.file);
        assert!(s.storage.types.screenshot, "the new type is saved by default");
        assert_eq!(s.privacy.ignored_apps, vec!["keepass.exe", "vault.exe"]);
        assert!(!s.ocr.enabled);
        assert_eq!(s.window.settings_bounds, Some(Bounds { x: 120, y: 80, w: 1100, h: 760 }));
        assert_eq!(s.screenshot, d.screenshot);

        let strict: Value = serde_json::from_str(raw).unwrap();
        let mut with_type = strict.clone();
        with_type["storage"]["types"]["screenshot"] = Value::Bool(true);
        let parsed: Settings = serde_json::from_value(with_type).expect("serde(default) fills the new fields");
        assert_eq!(parsed.hotkeys, s.hotkeys);
        assert!(s.general.update_check && parsed.general.update_check, "an upgraded app looks for updates");
        assert!(s.privacy.count_install && parsed.privacy.count_install);
        assert_eq!(parsed.screenshot, d.screenshot);
        assert!(s.mcp.enabled && parsed.mcp.enabled, "an upgraded app is there for the agents");
        // A partial `screenshot` section keeps what it has (container-level default).
        let partial: ScreenshotSettings = serde_json::from_value(serde_json::json!({ "format": "jpg", "timeout": 0 })).unwrap();
        assert_eq!((partial.format, partial.timeout, partial.jpg_quality), (ShotFormat::Jpg, 0, 90));
    }

    #[test]
    fn screenshot_fields_are_validated() {
        let prev = Settings::default();
        let mut next = prev.clone();
        next.screenshot.folder = "  D:\\Shots  ".into();
        next.screenshot.file_name = "Shot {date}: {time}".into(); // ':' is reserved
        next.screenshot.jpg_quality = 59;
        next.screenshot.timeout = 30;
        next.hotkeys.shot_window = "Alt + PrtSc".into();
        next.hotkeys.shot_text = "x".repeat(65);
        let (out, errors) = validate(&prev, next);
        assert_eq!(out.screenshot.folder, "D:\\Shots");
        assert_eq!(out.screenshot.file_name, "Liqlip {date} {time}");
        assert_eq!(out.screenshot.jpg_quality, 90);
        assert_eq!(out.screenshot.timeout, 30);
        assert_eq!(out.hotkeys.shot_window, "Alt + PrtSc");
        assert_eq!(out.hotkeys.shot_text, "");
        let fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        assert_eq!(fields, vec!["hotkeys.shotText", "screenshot.fileName", "screenshot.jpgQuality"]);
        let mut next = prev.clone();
        next.screenshot.file_name = "  ".into();
        next.screenshot.timeout = 3601;
        let (out, errors) = validate(&prev, next);
        assert_eq!((out.screenshot.file_name.as_str(), out.screenshot.timeout), ("Liqlip {date} {time}", 10));
        assert_eq!(errors.len(), 2);
    }

    #[test]
    fn lenient_load_keeps_valid_fields() {
        let raw = br#"{
            "general": { "language": "ru", "theme": "neon", "autostart": false },
            "picker": { "position": "left", "monitor": "", "pasteKeys": "nope" },
            "storage": { "maxEntries": -5, "retention": "1y" },
            "unknownSection": { "x": 1 }
        }"#;
        let (s, clean) = parse_lenient(raw);
        assert!(!clean);
        assert_eq!(s.general.language, Language::Ru);
        assert_eq!(s.general.theme, ThemePref::System); // invalid enum → default
        assert!(!s.general.autostart);
        assert_eq!(s.picker.position, Position::Left);
        assert_eq!(s.picker.monitor, "cursor"); // empty → default
        assert!(s.picker.paste_keys.is_empty());
        assert_eq!(s.storage.max_entries, 5000); // negative → default
        assert_eq!(s.storage.retention, Retention::Year1);
        assert_eq!(s.version, CURRENT_VERSION);
    }

    #[test]
    fn a_model_belongs_to_its_service() {
        let polish = |raw: &str| parse_file(raw.as_bytes()).dictation.polish;
        // Before there was a choice: the default moves on, a model of one's own stays.
        let old = polish(r#"{"version":2,"dictation":{"polish":{"model":"claude-haiku-5-5"}}}"#);
        assert_eq!((old.provider, old.model.as_str()), (PolishProvider::Anthropic, ""));
        assert_eq!(polish(r#"{"version":2,"dictation":{"polish":{"model":"claude-opus-5-6"}}}"#).model, "claude-opus-5-6");
        let chosen = polish(r#"{"version":2,"dictation":{"polish":{"provider":"openai","model":"gpt-6.2-sol"}}}"#);
        assert_eq!((chosen.provider, chosen.model.as_str()), (PolishProvider::Openai, "gpt-6.2-sol"));

        let mut prev = DictationSettings::default();
        prev.polish.model = "claude-opus-5-6".into();
        let mut next = prev.clone();
        next.polish.provider = PolishProvider::Gemini;
        let mut errors = Vec::new();
        validate_dictation(&prev, &mut next, &mut errors);
        assert_eq!((next.polish.model.as_str(), errors.len()), ("", 0));
    }

    #[test]
    fn v2_moves_the_old_default_preset_to_code() {
        let preset = |raw: &str| parse_file(raw.as_bytes()).dictation.polish.preset;
        assert_eq!(preset(r#"{"version":1,"dictation":{"polish":{"preset":"clean"}}}"#), PolishPreset::Code);
        assert_eq!(preset(r#"{"version":1,"dictation":{"polish":{"preset":"notes"}}}"#), PolishPreset::Notes);
        assert_eq!(preset(r#"{"version":2,"dictation":{"polish":{"preset":"clean"}}}"#), PolishPreset::Clean, "chosen since");
        assert_eq!(preset(r#"{"version":1}"#), PolishPreset::Code);
    }

    #[test]
    fn parse_file_is_the_lenient_load() {
        let raw = br#"{ "picker": { "hints": "yes", "favoritesFirst": true }, "storage": { "maxEntries": 20000 } }"#;
        let s = parse_file(raw);
        assert_eq!(s.picker.hints, Settings::default().picker.hints, "a broken field keeps its default");
        assert!(s.picker.favorites_first);
        assert_eq!(s.storage.max_entries, 20_000);
        assert_eq!(s, parse_lenient(raw).0);
    }

    /// W4, FIX-17: a duplicate in a hand-edited list keeps the list — the first entry stays
    /// (case and surrounding spaces ignored); the user's own entries are not lost to the defaults.
    #[test]
    fn lenient_load_collapses_duplicates_instead_of_dropping_the_list() {
        let raw = br#"{
            "privacy": { "ignoredApps": ["KeePass.exe", "C:\\Tools\\Vault.exe", "keepass.exe", " c:\\tools\\VAULT.exe ", "mine.exe"] },
            "picker": { "pasteKeys": [
                { "exe": "WT.exe", "chord": "ctrl+shift+v" },
                { "exe": "putty.exe", "chord": "shift+insert" },
                { "exe": " wt.exe", "chord": "ctrl+v" }
            ] }
        }"#;
        let (s, clean) = parse_lenient(raw);
        assert_eq!(s.privacy.ignored_apps, vec!["KeePass.exe", "C:\\Tools\\Vault.exe", "mine.exe"]);
        let keys: Vec<(&str, PasteChord)> = s.picker.paste_keys.iter().map(|k| (k.exe.as_str(), k.chord)).collect();
        assert_eq!(keys, vec![("WT.exe", PasteChord::CtrlShiftV), ("putty.exe", PasteChord::ShiftInsert)], "the first entry wins");
        assert!(!clean, "the file was not taken as is: the original is kept");
        // Without duplicates the lists load untouched and the file is clean.
        let raw = br#"{ "privacy": { "ignoredApps": ["a.exe", "b.exe"] } }"#;
        let (s, clean) = parse_lenient(raw);
        assert_eq!(s.privacy.ignored_apps, vec!["a.exe", "b.exe"]);
        assert!(clean);
        // settings_set still refuses a list with duplicates (the UI never sends one).
        let mut next = Settings::default();
        next.privacy.ignored_apps = vec!["x.exe".into(), "X.EXE".into()];
        let (out, errors) = validate(&Settings::default(), next);
        assert_eq!(out.privacy.ignored_apps, Settings::default().privacy.ignored_apps);
        assert_eq!(errors[0].field, "privacy.ignoredApps");
    }

    #[test]
    fn garbage_file_falls_back_to_defaults() {
        assert_eq!(parse_lenient(b"not json").0, Settings::default());
        assert_eq!(parse_lenient(b"[1,2]").0, Settings::default());
        let (s, clean) = parse_lenient(serde_json::to_vec(&Settings::default()).unwrap().as_slice());
        assert!(clean);
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn validate_reverts_only_bad_fields() {
        let prev = Settings::default();
        let mut next = prev.clone();
        next.picker.center_row = true;
        next.storage.max_size_mb = -1;
        next.privacy.ignored_apps = vec!["KeePass.exe".into(), "keepass.exe".into()];
        next.picker.paste_keys = vec![PasteKey { exe: "  wt.exe ".into(), chord: PasteChord::CtrlShiftV }];
        next.ocr.language = "en-US".into();
        let (out, errors) = validate(&prev, next);
        assert!(out.picker.center_row);
        assert_eq!(out.storage.max_size_mb, 1024);
        assert_eq!(out.privacy.ignored_apps, prev.privacy.ignored_apps);
        assert_eq!(out.picker.paste_keys[0].exe, "wt.exe");
        assert_eq!(out.ocr.language, "en-US");
        let fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        assert_eq!(fields, vec!["storage.maxSizeMb", "privacy.ignoredApps"]);
        assert!(errors.iter().all(|e| e.code == SettingsErrorCode::Invalid));
    }

    /// W3: the save is atomic and durable (no temp file left), and a file that did not fully
    /// parse is kept as `settings.json.invalid` before the next change rewrites it.
    #[test]
    fn save_is_durable_and_a_broken_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("liqlip-settings-test-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::load(&dir);
        assert_eq!(*store.current.read(), Settings::default(), "no file → defaults");
        assert!(!dir.join(INVALID_COPY).exists());
        let mut s = Settings::default();
        s.privacy.ignored_apps.push("vault.exe".into());
        store.save(&s).unwrap();
        assert!(!dir.join("settings.json.tmp").exists(), "no temp file left");
        assert_eq!(SettingsStore::load(&dir).current.read().privacy.ignored_apps, s.privacy.ignored_apps);
        assert!(!dir.join(INVALID_COPY).exists(), "a clean file is not copied");
        std::fs::write(dir.join(FILE), br#"{"privacy": {"ignoredApps": "oops"}, "picker": {"hints": false}}"#).unwrap();
        let loaded = SettingsStore::load(&dir);
        assert!(!loaded.current.read().picker.hints, "valid fields are kept");
        assert_eq!(std::fs::read(dir.join(INVALID_COPY)).unwrap(), std::fs::read(dir.join(FILE)).unwrap());
        assert!(read_retrying(&dir.join("missing.json")).unwrap_err().kind() == std::io::ErrorKind::NotFound);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_store(tag: &str) -> (PathBuf, Arc<SettingsStore>) {
        let dir = std::env::temp_dir().join(format!("liqlip-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Arc::new(SettingsStore::load(&dir));
        (dir, store)
    }

    /// The `settings_set` path without an `AppHandle`: commit, then announce to subscribers.
    fn set(store: &SettingsStore, s: Settings) -> SettingsResult {
        let (result, pending) = store.commit(s, |_, _, _| {});
        if let Some(p) = pending {
            store.announce(p, |prev, next| {
                for sub in store.subscribers() {
                    sub(prev, next);
                }
            });
        }
        result
    }

    /// W3 (W3-A finding): subscribers run with the settings write lock RELEASED. A subscriber
    /// that waits for another thread which needs that lock (as the theme / tray wait for the
    /// main thread while the main thread wants the settings) must not hang.
    #[test]
    fn subscribers_run_without_the_write_lock() {
        let (dir, store) = temp_store("unlocked");
        let s2 = store.clone();
        store.subscribers.lock().push(Arc::new(move |_old: &Settings, new: &Settings| {
            let s3 = s2.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _w = s3.write.lock(); // what patch_window_bounds / another settings_set takes
                let seen = s3.current.read().clone(); // what settings::get reads
                let _ = tx.send(seen);
            });
            let seen = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("subscriber ran under the write lock");
            assert_eq!(&seen, new, "the new settings are already published");
        }));
        let mut s = Settings::default();
        s.picker.hints = false;
        assert!(set(&store, s).errors.is_empty());
        assert!(!store.current.read().picker.hints);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// W3: notifications follow the commit order. If a later change is announced first, the
    /// earlier one is not announced after it (settings would go backwards), and the single
    /// announcement covers both changes (no field is missed by an `old != new` subscriber).
    #[test]
    fn announcements_never_go_backwards() {
        let (dir, store) = temp_store("order");
        let seen: Arc<Mutex<Vec<(Settings, Settings)>>> = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        store.subscribers.lock().push(Arc::new(move |old: &Settings, new: &Settings| log.lock().push((old.clone(), new.clone()))));
        let initial = store.current.read().clone();
        let mut a = initial.clone();
        a.ocr.enabled = false; // change A
        let (_, pa) = store.commit(a.clone(), |_, _, _| {});
        let mut b = a.clone();
        b.picker.hints = !a.picker.hints; // change B, committed after A
        let (_, pb) = store.commit(b.clone(), |_, _, _| {});
        let notify = |prev: &Settings, next: &Settings| {
            for sub in store.subscribers() {
                sub(prev, next);
            }
        };
        store.announce(pb.unwrap(), notify); // B's thread wins the race to announce
        store.announce(pa.unwrap(), notify); // A's arrives late: dropped
        {
            let got = seen.lock();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].0, initial, "from the state before both");
            assert_eq!(got[0].1, b, "to the state after both");
            assert_ne!(got[0].0.ocr, got[0].1.ocr, "A's change is part of the announcement");
        }
        // In order, each change is announced once, from the previous one; no change → nothing.
        let mut c = b.clone();
        c.stack.newline_after_paste = true;
        set(&store, c.clone());
        set(&store, c.clone());
        let got = seen.lock();
        assert_eq!(got.len(), 2);
        assert_eq!((&got[1].0, &got[1].1), (&b, &c));
        drop(got);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn revert_hotkey_by_field() {
        let prev = Settings::default().hotkeys;
        let mut next = prev.clone();
        next.summon = "Ctrl + Space".into();
        next.stack_next = "Ctrl + B".into();
        revert_hotkey(&mut next, &prev, "hotkeys.summon");
        assert_eq!(next.summon, "Alt + V");
        assert_eq!(next.stack_next, "Ctrl + B");
        next.shot_region = "Ctrl + Shift + 4".into();
        next.shot_text = "Ctrl + Shift + T".into();
        revert_hotkey(&mut next, &prev, "hotkeys.shotRegion");
        assert_eq!(next.shot_region, default_shot_region());
        assert_eq!(next.shot_text, "Ctrl + Shift + T");
    }
}
