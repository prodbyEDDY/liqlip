//! IPC CONTRACT — the shared serde types (docs/ARCHITECTURE.md §9), mirrored 1:1 by
//! `src/lib/ipc/types.ts`. Hub file (coordinator): changes are additive only, in BOTH
//! files, and reported. `tests/contract.test.mjs` checks the two files field by field.
//!
//! Conventions: structs are `camelCase` on the wire; `Option<T>` ↔ `T | null`; an
//! optional TS field (`x?:`) ↔ `Option<T>` with `default` + `skip_serializing_if`, so
//! `None` is omitted rather than sent as `null`. Times are Unix milliseconds (`i64`).
//! Pure data only — defaults/validation live in `settings.rs`, behaviour in modules.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ── §9.1 Enumerations ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Link,
    Code,
    Color,
    Contact,
    Image,
    File,
    /// W5 (additive, ARCHITECTURE §18.5): a screen capture. Everywhere a record is pasted,
    /// copied, dragged out, recognised or previewed it behaves like `Image`.
    Screenshot,
}

#[allow(dead_code)] // W1: used by store/capture
impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Text,
        Kind::Link,
        Kind::Code,
        Kind::Color,
        Kind::Contact,
        Kind::Image,
        Kind::File,
        Kind::Screenshot,
    ];

    /// The wire / SQL spelling (`clips.kind`).
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Link => "link",
            Kind::Code => "code",
            Kind::Color => "color",
            Kind::Contact => "contact",
            Kind::Image => "image",
            Kind::File => "file",
            Kind::Screenshot => "screenshot",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// A picture record: `Image` or `Screenshot` (W5). Paste, copy, drag-out, open, OCR and
    /// previews treat both the same (ARCHITECTURE §18.5).
    pub fn is_image(self) -> bool {
        matches!(self, Kind::Image | Kind::Screenshot)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Text,
    Html,
    Rtf,
    Png,
    Files,
}

#[allow(dead_code)] // W1: used by store/capture
impl Format {
    /// The wire / SQL spelling (`clip_formats.format`).
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Html => "html",
            Format::Rtf => "rtf",
            Format::Png => "png",
            Format::Files => "files",
        }
    }
}

/// `'auto' | 'plain' | { format: Format }`. Serde's externally tagged form gives
/// exactly that: unit variants are bare strings, the newtype variant is
/// `{"format": "<format>"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PasteMode {
    Auto,
    Plain,
    Format(Format),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeOrigin {
    Capture,
    User,
    Import,
    Retention,
}

/// `Record<Kind, T>` — one value per kind, always all eight keys on the wire.
///
/// A key added after v1.0 (`screenshot`, W5) is missing from older `settings.json` files:
/// the lenient loader (`settings::parse_lenient`) overlays a nested object key by key onto
/// the defaults, so the old toggles are kept and the new key takes its default (`true`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PerKind<T> {
    pub text: T,
    pub link: T,
    pub code: T,
    pub color: T,
    pub contact: T,
    pub image: T,
    pub file: T,
    pub screenshot: T,
}

#[allow(dead_code)] // W1: used by store/capture
impl<T> PerKind<T> {
    pub fn get(&self, kind: Kind) -> &T {
        match kind {
            Kind::Text => &self.text,
            Kind::Link => &self.link,
            Kind::Code => &self.code,
            Kind::Color => &self.color,
            Kind::Contact => &self.contact,
            Kind::Image => &self.image,
            Kind::File => &self.file,
            Kind::Screenshot => &self.screenshot,
        }
    }

    pub fn get_mut(&mut self, kind: Kind) -> &mut T {
        match kind {
            Kind::Text => &mut self.text,
            Kind::Link => &mut self.link,
            Kind::Code => &mut self.code,
            Kind::Color => &mut self.color,
            Kind::Contact => &mut self.contact,
            Kind::Image => &mut self.image,
            Kind::File => &mut self.file,
            Kind::Screenshot => &mut self.screenshot,
        }
    }
}

impl<T: Clone> PerKind<T> {
    pub fn splat(v: T) -> Self {
        PerKind {
            text: v.clone(),
            link: v.clone(),
            code: v.clone(),
            color: v.clone(),
            contact: v.clone(),
            image: v.clone(),
            file: v.clone(),
            screenshot: v,
        }
    }
}

// ── §9.2 Records ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub id: i64,
    pub exe: String,
    pub name: String,
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipColor {
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContactKind {
    Email,
    Phone,
}

/// Stored as JSON in `clips.meta`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ClipColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    /// file: parent directory of the first file, for the path tail on the card (FIX-08, W3)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// screenshot / edited image (W5, §18.10): the last saved file and whether it is annotated
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shot: Option<ShotMeta>,
}

/// `ClipMeta.shot` (W5, ARCHITECTURE §18.10).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotMeta {
    /// last file written to the screenshot folder (`None` — never saved)
    pub saved_path: Option<String>,
    /// the picture carries annotations (an `AnnotDoc` with objects is stored)
    pub edited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OcrState {
    None,
    Pending,
    Done,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: i64,
    pub kind: Kind,
    pub title: Option<String>,
    pub preview: String,
    pub app_id: Option<i64>,
    pub created_at: i64,
    pub copied_at: i64,
    pub copy_count: i64,
    pub used_at: Option<i64>,
    pub use_count: i64,
    pub favorite: bool,
    pub folder_id: Option<i64>,
    pub size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub char_count: Option<i64>,
    pub file_count: Option<i64>,
    /// `http://liq.localhost/thumb/<id>?v=<n>` for image
    pub thumb_url: Option<String>,
    /// available for "Paste as…"
    pub formats: Vec<Format>,
    pub meta: ClipMeta,
    pub ocr: OcrState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipFile {
    pub path: String,
    pub exists: bool,
    pub size: Option<i64>,
}

/// `ClipDetail extends Clip` — the base fields are flattened into the same object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDetail {
    #[serde(flatten)]
    pub clip: Clip,
    pub text: Option<String>,
    pub word_count: Option<i64>,
    pub line_count: Option<i64>,
    pub files: Option<Vec<ClipFile>>,
    /// `http://liq.localhost/media/<id>`
    pub image_url: Option<String>,
    pub ocr_text: Option<String>,
}

/// `EditedClip extends Clip` — the record after `clip_update_text` (v1.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditedClip {
    #[serde(flatten)]
    pub clip: Clip,
    /// restores the previous text and its rich formats; `null` = the text did not change
    pub undo_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub position: f64,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: i64,
    pub name: String,
    pub body: String,
    pub keyword: Option<String>,
    pub position: f64,
    pub created_at: i64,
    pub updated_at: i64,
    pub use_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}

/// `snippet:expand`: the keyword of `snippet` was typed; the shelf's webview fills in the
/// placeholders and answers with `snippet_expand` and the same `token`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetExpand {
    pub token: u64,
    pub snippet: Snippet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetExpandRequest {
    pub token: u64,
    pub text: String,
    /// ← presses after the insertion (`{cursor}`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caret_back: Option<u32>,
}

// ── §9.3 Feed queries ───────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<Vec<Kind>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorites: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_ids: Option<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// only what is copied and pasted again and again, most used first (v1.2)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequent: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedQuery {
    /// free text WITHOUT tokens (the front parses tokens: picker/query.ts)
    pub text: String,
    /// minus-words
    pub exclude: Vec<String>,
    pub filter: Filter,
    /// opaque
    pub cursor: Option<String>,
    /// 40
    pub limit: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub items: Vec<Clip>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub all: i64,
    pub kinds: PerKind<i64>,
    pub favorites: i64,
    /// records of `filter.frequent` (v1.2)
    pub frequent: i64,
    pub snippets: i64,
    /// folder id → count (JSON object keys are the ids as strings)
    pub folders: BTreeMap<i64, i64>,
}

// ── §9.4 Settings (defaults + validation: settings.rs) ──────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    System,
    En,
    Ru,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickAction {
    Paste,
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RememberSearch {
    #[serde(rename = "never")]
    Never,
    #[serde(rename = "60s")]
    Sec60,
    #[serde(rename = "always")]
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MergeSeparator {
    Newline,
    Space,
    Tab,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PasteChord {
    #[serde(rename = "ctrl+v")]
    CtrlV,
    #[serde(rename = "shift+insert")]
    ShiftInsert,
    #[serde(rename = "ctrl+shift+v")]
    CtrlShiftV,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Retention {
    #[serde(rename = "1d")]
    Day1,
    #[serde(rename = "1w")]
    Week1,
    #[serde(rename = "1m")]
    Month1,
    #[serde(rename = "3m")]
    Month3,
    #[serde(rename = "6m")]
    Month6,
    #[serde(rename = "1y")]
    Year1,
    #[serde(rename = "forever")]
    Forever,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteKey {
    pub exe: String,
    pub chord: PasteChord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettings {
    pub language: Language,
    pub theme: ThemePref,
    pub autostart: bool,
    pub onboarding_done: bool,
    /// Look for a newer version once a day (`update/daily.rs`)
    #[serde(default = "crate::settings::default_update_check")]
    pub update_check: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickerSettings {
    pub position: Position,
    pub center_row: bool,
    /// `"cursor"` | `"primary"` | monitor device name (`MonitorInfo.id`)
    pub monitor: String,
    pub hover_open: bool,
    pub hints: bool,
    pub favorites_first: bool,
    pub click_action: ClickAction,
    pub close_on_copy: bool,
    pub always_plain: bool,
    pub bump_on_paste: bool,
    pub remember_search: RememberSearch,
    pub merge_separator: MergeSeparator,
    pub paste_keys: Vec<PasteKey>,
}

/// `""` = not set. Notation as in Liquid Tools: `"Alt + V"`.
///
/// The five `shot_*` slots are W5 (additive, §18.10/§18.11), registered like the others
/// (W6-A: `hotkeys::combo::SLOTS = 9`). A file without them gets their defaults
/// (`serde(default)` here; the lenient loader does the same).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeySettings {
    pub summon: String,
    pub stack_next: String,
    pub pause_toggle: String,
    pub ignore_next: String,
    /// capture a region — `"PrtSc"`
    #[serde(default = "crate::settings::default_shot_region")]
    pub shot_region: String,
    /// capture the monitor under the cursor — `"Ctrl + PrtSc"`
    #[serde(default = "crate::settings::default_shot_screen")]
    pub shot_screen: String,
    /// capture the active window — `""`
    #[serde(default)]
    pub shot_window: String,
    /// repeat the last region — `""`
    #[serde(default)]
    pub shot_repeat: String,
    /// copy text from the screen (OCR) — `""`
    #[serde(default)]
    pub shot_text: String,
    /// record the screen; pressed again — stop — `"Shift + PrtSc"` (§21)
    #[serde(default = "crate::settings::default_shot_record")]
    pub shot_record: String,
    /// insert the last dictation again, or bring back a cancelled one — `"Alt + Shift + Z"`;
    /// bound only while dictation is on
    #[serde(default = "crate::settings::default_dictation_last")]
    pub dictation_last: String,
    /// paste the clipboard without formatting, in any window — `""`
    #[serde(default)]
    pub paste_plain: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSettings {
    pub retention: Retention,
    /// 0 = unlimited
    pub max_entries: i64,
    /// 0 = unlimited
    pub max_size_mb: i64,
    pub types: PerKind<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacySettings {
    pub respect_markers: bool,
    pub ignored_apps: Vec<String>,
    pub secret_patterns: bool,
    /// Count this copy once among the installs (`installs.rs`)
    #[serde(default = "crate::settings::default_count_install")]
    pub count_install: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackSettings {
    pub newline_after_paste: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrSettings {
    pub enabled: bool,
    /// `"auto"` | BCP-47 tag of an installed OCR language
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSettings {
    pub settings_bounds: Option<Bounds>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShotFormat {
    Png,
    Jpg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShotAfterCapture {
    Overlay,
    Editor,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShotCorner {
    Left,
    Right,
}

/// `settings.screenshot` (W5, §18.10; SPEC §9.7). Defaults — `settings.rs`; a missing section
/// or field takes them (`serde(default)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenshotSettings {
    /// take the shot as soon as the region is released — false
    pub quick: bool,
    /// magnifier at the cursor — true
    pub magnifier: bool,
    /// live W × H while selecting — true
    pub dimensions: bool,
    /// shutter click — true
    pub sound: bool,
    /// "Done" copies to the clipboard — true
    pub copy: bool,
    /// "Done" saves to the folder — true
    pub save: bool,
    /// `""` = `%USERPROFILE%\Pictures\Liqlip` (FOLDERID_Pictures)
    pub folder: String,
    /// file name template: `{date} {time} {app} {n}` — `"Liqlip {date} {time}"`
    pub file_name: String,
    /// file format in the folder (history and clipboard are always PNG) — png
    pub format: ShotFormat,
    /// 60–100 — 90
    pub jpg_quality: u32,
    /// overlay (QAO) | editor | none — overlay
    pub after_capture: ShotAfterCapture,
    /// QAO corner — left
    pub corner: ShotCorner,
    /// QAO auto-hide, seconds; 0 = never — 10
    pub timeout: u32,
    /// screen recording: the microphone (the last choice in the overlay) — false
    pub record_mic: bool,
    /// screen recording: the sound of the computer (the last choice) — true
    pub record_sound: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Always `1` in v1 (TS literal type `1`); migrations key off it.
    pub version: u32,
    pub general: GeneralSettings,
    pub picker: PickerSettings,
    pub hotkeys: HotkeySettings,
    pub storage: StorageSettings,
    pub privacy: PrivacySettings,
    pub stack: StackSettings,
    pub ocr: OcrSettings,
    pub window: WindowSettings,
    /// W5 (additive; a settings.json without it gets the defaults)
    #[serde(default)]
    pub screenshot: ScreenshotSettings,
    /// v1.2 (additive; a settings.json without it gets the defaults)
    #[serde(default)]
    pub dictation: DictationSettings,
    /// MCP for AI agents (additive; a settings.json without it gets the defaults)
    #[serde(default)]
    pub mcp: McpSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsErrorCode {
    Taken,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsError {
    /// dotted path, e.g. `"hotkeys.summon"`
    pub field: String,
    pub code: SettingsErrorCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResult {
    pub settings: Settings,
    pub errors: Vec<SettingsError>,
}

// ── §9.5 Other types ────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    pub exe: String,
    pub name: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub elevated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteRequest {
    pub ids: Vec<i64>,
    pub mode: PasteMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_open: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPasteRequest {
    pub text: String,
    pub plain: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caret_back: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_open: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PasteResult {
    Pasted,
    Copied,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteReason {
    NoTarget,
    Elevated,
    FocusLost,
    ClipboardBusy,
    NotFound,
    StackEmpty,
    /// W1-C (additive): pasted/copied, but some records were left out (images in a joined
    /// text paste, non-files in a file paste).
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteOutcome {
    pub result: PasteResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<PasteReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    /// `None` = recording; `-1` = paused until resumed; otherwise resume time (ms)
    pub paused_until: Option<i64>,
    pub ignore_next: bool,
    pub collect_to_stack: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackItem {
    pub key: String,
    pub clip_id: i64,
    pub kind: Kind,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stack {
    pub items: Vec<StackItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStats {
    pub clips: i64,
    pub db_bytes: i64,
    pub media_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProbe {
    pub found: bool,
    pub path: Option<String>,
    pub clips: i64,
    pub favorites: i64,
    pub folders: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: i64,
    pub skipped: i64,
    pub folders: i64,
    pub errors: i64,
}

// ── Named shapes for the inline types of §9.6 (W0, additive) ────────────────

/// `clip_copy` argument (`{ ids, mode, separator? }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyRequest {
    pub ids: Vec<i64>,
    pub mode: PasteMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
}

/// `{ undoToken }` — clip_set_folder, clips_delete, folder_delete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub undo_token: String,
}

/// `{ undoToken: string | null }` — clips_clear (undo only for `'history'`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearResult {
    pub undo_token: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClearScope {
    History,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DragOutcome {
    Dropped,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathKind {
    Data,
    Logs,
    /// INT-5 (additive): the screenshot folder (setting, else `<Pictures>\Liqlip`)
    Shots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupMode {
    Replace,
    Merge,
}

/// `apps_running` item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningApp {
    pub exe: String,
    pub name: String,
    pub icon_url: Option<String>,
}

/// `monitors_list` item; `id` (device name) is what goes into `settings.picker.monitor`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub primary: bool,
    pub width: i64,
    pub height: i64,
    pub scale: f64,
}

/// `app_info` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMeta {
    pub version: String,
    pub data_dir: String,
    pub log_dir: String,
}

/// `tray_state` / `tray_action` result: what the tray menu of Windows shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayMenu {
    /// the menu stands on its bottom edge (the taskbar is below it)
    pub up: bool,
    /// the icon, logical px from the left edge of the window
    pub origin_x: f64,
    pub status: CaptureStatus,
    /// items in the paste stack
    pub stack: i64,
    /// `None` = dictation is off; else "the microphone is on"
    pub dictation: Option<bool>,
}

/// `update_check` result: a newer release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    /// What is new, plain text; `""` when the release says nothing
    pub notes: String,
}

/// `update:progress` payload, bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub received: i64,
    /// 0 = the server did not say
    pub total: i64,
}

/// `ocr_status` result.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrStatus {
    pub available: bool,
    pub languages: Vec<String>,
    pub pending: i64,
}

// ── §9.7 Event payloads (W0 names for the inline shapes) ────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipsChange {
    Added,
    Updated,
    Deleted,
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsChanged {
    pub origin: ChangeOrigin,
    pub change: ClipsChange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)] // W1-D
pub enum PickerMode {
    Summon,
    Hover,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // W1-D
pub struct PickerOpen {
    pub mode: PickerMode,
    pub target: Option<TargetInfo>,
    pub interactive: bool,
}

/// `{}`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[allow(dead_code)] // W1-D
pub struct PickerClose {}

/// Panel size in logical px (without bleed) + transparent shadow margin `bleed`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // W1-D
pub struct PickerLayout {
    pub position: Position,
    pub center_row: bool,
    pub width: f64,
    pub height: f64,
    pub bleed: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // W1-D
pub struct SettingsNavigate {
    pub section: String,
}

/// `combo` = recorded chord in `"Alt + V"` notation; `""` = recording cancelled (Esc).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // W1-D
pub struct HotkeysCaptured {
    pub combo: String,
}

/// A global shortcut was pressed and reached Liqlip. `field` = "hotkeys.summon".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyFired {
    pub field: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudKind {
    Copied,
    StackEmpty,
    Paused,
    Elevated,
    /// W1-D (additive): pause toggled off by the hotkey.
    Resumed,
    /// W1-D (additive): "skip next copy" armed by the hotkey.
    SkipNext,
    /// W5 (additive): delayed capture, `text` = seconds left ("3").
    Countdown,
    /// W5 (additive): the screen could not be captured (GDI error).
    ShotFailed,
    /// W5 (additive): text recognised from a region is on the clipboard.
    TextCopied,
    /// W5 (additive): no text found in the region.
    TextEmpty,
    /// INT-5 (additive): "Copy text from screen" without any OCR language pack.
    TextUnavailable,
    /// W8-A (additive): "Save as…" from the shelf could not write the file (the shelf is hidden
    /// by then, so the HUD says it).
    SaveFailed,
    /// v1.2 (additive): a shot could not be put on the clipboard (another app holds it).
    CopyFailed,
    /// v1.2 (additive): dictation got its model and is on; `text` = the first trigger. Shown when
    /// the settings window, which says the same, is closed by then.
    DictationReady,
    /// Additive: a cancelled or failed dictation is kept for a while; `text` = the chord that
    /// brings it back.
    DictationKept,
    /// Additive: "insert the last dictation" with nothing dictated yet.
    DictationNone,
    /// a file was transcribed while the settings window was closed
    TranscriptReady,
    /// Additive: a screen recording could not start or broke off with nothing to keep.
    RecordFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // W1-D
pub struct HudShow {
    pub kind: HudKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrProgress {
    pub done: i64,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // W2-B
pub struct ImportProgress {
    pub phase: String,
    pub done: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolvedTheme {
    Light,
    Dark,
}

// ── §9.10 Screenshots (W5, ARCHITECTURE §18.10) ─────────────────────────────
// Geometry is in PHYSICAL pixels. The annotation document (`AnnotDoc`, §18.6) is opaque to
// Rust: it is stored and passed as `serde_json::Value`, never interpreted (its TS shape lives
// in `types.ts` only).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShotMode {
    Region,
    Screen,
    Window,
    Repeat,
    Text,
    Record,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotAction {
    Done,
    Copy,
    Save,
    SaveAs,
    Pin,
    Text,
}

/// The modes that open the capture overlay (`ShotSession.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShotSessionMode {
    Region,
    Text,
    Record,
}

/// What the overlay reports while a session is open (`shot_stage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShotStage {
    Select,
    Frame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotEditorAction {
    Done,
    Copy,
    SaveAs,
    Pin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotAddedError {
    SaveFailed,
}

/// `open_windows_settings` pages (`ms-settings:` URIs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowsSettingsPage {
    Keyboard,
}

/// What macOS has to allow first (`mac_permission_ask`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MacPermission {
    Accessibility,
    Screen,
    Microphone,
}

/// The microphone has a third answer: macOS has not asked yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MicPermission {
    Granted,
    Denied,
    Ask,
}

/// `mac_permissions`; `null` on Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacPermissions {
    pub accessibility: bool,
    pub screen: bool,
    pub microphone: MicPermission,
}

/// Physical px of a monitor frame (`ShotCommit.rect`, `ShotSession.lastRegion`). Numbers, not
/// integers, on the wire: the overlay maps pointer positions and may send fractions — the
/// commit rounds and clamps to the frame (W6-A, `clamp_crop`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One monitor of a session: physical px of the virtual screen + its frozen frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorFrame {
    pub index: u32,
    /// device name (as `MonitorInfo.id`)
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    /// `http://liq.localhost/shot/<sessionId>/<index>.bmp`
    pub frame_url: String,
}

/// A window under the overlay (first = topmost), physical px of the monitor frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WinRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub children: Vec<WinRect>,
    /// the window itself, for a recording that follows it; 0 — a surface inside a window
    #[serde(default)]
    pub id: i64,
}

/// v1.2 (additive): a position in the monitor frame, physical px.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotSession {
    pub id: i64,
    pub mode: ShotSessionMode,
    pub monitor: MonitorFrame,
    pub windows: Vec<WinRect>,
    /// v1.2 (additive): the cursor when the overlay came to this monitor (frame px)
    pub cursor: Option<ShotPoint>,
    /// last region on this monitor (`R` in the overlay)
    pub last_region: Option<Rect>,
    pub quick: bool,
    pub magnifier: bool,
    pub dimensions: bool,
}

/// JSON part of the `shot_commit` body (§18.4): `[u32 LE N][N bytes JSON][RGBA | nothing]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotCommit {
    pub session_id: i64,
    pub rect: Rect,
    pub action: ShotAction,
    /// `AnnotDoc | null`, opaque
    pub doc: Option<serde_json::Value>,
    /// RGBA of the body (0 — no pixels: Rust crops the frame itself)
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotCommitResult {
    pub clip_id: Option<i64>,
    pub saved_path: Option<String>,
    /// `action: 'text'` — the recognised text
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotEditorPayload {
    pub clip_id: i64,
    pub name: String,
    /// `http://liq.localhost/base/<clipId>?v=<n>` — the picture without annotations
    pub base_url: String,
    pub width: i64,
    pub height: i64,
    /// `AnnotDoc | null`, opaque
    pub doc: Option<serde_json::Value>,
    pub dirty_guard: bool,
}

/// JSON part of the `shot_editor_commit` body (same framing as [`ShotCommit`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotEditorCommit {
    pub clip_id: i64,
    pub action: ShotEditorAction,
    /// `AnnotDoc`, opaque
    pub doc: serde_json::Value,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinPayload {
    pub clip_id: i64,
    /// `http://liq.localhost/media/<clipId>?v=<n>`
    pub image_url: String,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotStatus {
    /// Windows sends PrtSc to the Snipping Tool (`PrintScreenKeyForSnippingEnabled`)
    pub snipping_key: bool,
    /// registration errors of the five screenshot hotkeys (`hotkeys.shot*`)
    pub hotkey_errors: Vec<SettingsError>,
}

/// `shot:end`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotEnd {
    pub session_id: i64,
}

/// `shot:added` — `clip: None` when screenshots are not kept in history (`temp_path` then).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotAdded {
    pub clip: Option<Clip>,
    pub saved_path: Option<String>,
    pub temp_path: Option<String>,
    /// device name of the monitor the shot was taken on (QAO corner)
    pub monitor: String,
    pub error: Option<ShotAddedError>,
    /// a finished screen recording: `temp_path` is its first picture then
    #[serde(default)]
    pub video: Option<ShotVideo>,
}

// ── §9.12 Screen recording (ARCHITECTURE §21) ───────────────────────────────

/// A recording on the QAO card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotVideo {
    /// number of the recording in this run of the app (`record_file`)
    pub id: i64,
    pub path: String,
    pub duration_ms: i64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordTarget {
    Screen,
    Window,
    Area,
}

/// `record_start`: what the overlay of session `session_id` chose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRequest {
    pub session_id: i64,
    pub target: RecordTarget,
    /// frame px
    pub rect: Rect,
    /// `WinRect.id` (target `window`)
    pub window_id: i64,
    pub mic: bool,
    pub sound: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordPhase {
    #[default]
    Idle,
    Countdown,
    Recording,
    Paused,
    Saving,
}

/// `record:state` — the recorder bar.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordState {
    pub phase: RecordPhase,
    /// seconds left (phase `countdown`)
    pub countdown: u32,
    /// recorded so far, without the pauses
    pub elapsed_ms: i64,
    pub mic: bool,
    pub sound: bool,
}

/// What a button of a recording's card does (`record_file`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordFileAction {
    Copy,
    Open,
    Reveal,
    Delete,
    Drag,
}

// ── §9.11 Dictation (v1.2, docs/dictation.md) ───────────────────────────────
// Audio, models and recognition are local; only the optional polish step uses the network.

/// `auto`: a short press toggles, a long press is push-to-talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    #[default]
    Auto,
    Hold,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationDevice {
    #[default]
    Auto,
    Gpu,
    Cpu,
}

/// `preview`: words appear in the overlay, inserted at the end; `type`: committed words are typed into the app while speaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationLive {
    Off,
    #[default]
    Preview,
    Type,
}

/// What happens to the new text when the selection is changed by voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationEditResult {
    /// it takes the place of the selection at once
    #[default]
    Replace,
    /// the overlay shows it first, with a button that replaces
    Show,
}

/// How the text reaches the app: clipboard paste or synthesized Unicode input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationInsert {
    #[default]
    Auto,
    Paste,
    Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationOverlayPosition {
    #[default]
    Bottom,
    Top,
    Hidden,
}

/// Whose model cleans the text up; the user brings the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolishProvider {
    #[default]
    Anthropic,
    Openai,
    Gemini,
    Deepseek,
    Openrouter,
}

/// What the model does with the text (`custom` = only `prompt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolishPreset {
    /// Prompts, code talk, AI: terms and product names in their real spelling
    #[default]
    Code,
    Clean,
    Formal,
    Message,
    Notes,
    Translate,
    Custom,
}

/// One way to start dictation; several may be bound at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationTrigger {
    /// `"RAlt"`, `"Ctrl + Alt + LShift"`, `"Mouse4"`, `"MouseMiddle"`, `"F13"`
    pub input: String,
    pub mode: TriggerMode,
}

/// Whole-word, case-insensitive replacement applied last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

/// Optional cloud post-processing through an AI service (the keys live outside settings, DPAPI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PolishSettings {
    pub enabled: bool,
    pub provider: PolishProvider,
    pub preset: PolishPreset,
    /// extra instructions (all presets) — `""`
    pub prompt: String,
    /// target language of `translate`, BCP-47 — `"en"`
    pub translate_to: String,
    /// a model id of the service; `""` = the one Liqlip uses there
    pub model: String,
    /// the raw text is inserted after this — 8
    pub timeout_sec: u32,
    /// shorter dictations skip the cloud — 4
    pub min_words: u32,
    /// apps with a preset of their own
    pub apps: Vec<AppPreset>,
}

/// What the model does with a text dictated into one app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPreset {
    /// file name, `"telegram.exe"`
    pub exe: String,
    /// `null` = without the service
    pub preset: Option<PolishPreset>,
}

/// `settings.dictation` (v1.2, additive).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DictationSettings {
    /// false: no hooks, no microphone, no model in memory
    pub enabled: bool,
    pub triggers: Vec<DictationTrigger>,
    /// keys that change the selected text by voice; they do nothing until a key of the chosen service is saved
    pub edit_triggers: Vec<DictationTrigger>,
    pub edit_result: DictationEditResult,
    /// catalog id of the active model; `""` = not chosen
    pub model: String,
    /// `"auto"` or a language code (only models that accept one)
    pub language: String,
    pub live: DictationLive,
    pub device: DictationDevice,
    /// CPU threads, 0 = auto
    pub threads: u32,
    /// minutes idle before the model leaves memory; 0 = right away, -1 = never
    pub unload_after_min: i32,
    /// load the model at app start
    pub preload: bool,
    /// device id from `dictation_mics`; `""` = system default
    pub mic: String,
    pub punctuation: bool,
    pub capitalization: bool,
    /// drop "um", "э-э" and the like
    pub remove_fillers: bool,
    /// "new line", "новый абзац" become line breaks
    pub voice_commands: bool,
    pub trailing_space: bool,
    pub insert: DictationInsert,
    /// put the previous clipboard back after a paste
    pub restore_clipboard: bool,
    /// keep dictated text in the shelf
    pub history: bool,
    pub sounds: bool,
    /// mute the system output while listening
    pub mute_audio: bool,
    /// toggle mode stops after this much silence; 0 = never
    pub silence_stop_sec: u32,
    /// hard limit of one recording
    pub max_minutes: u32,
    pub overlay: DictationOverlayPosition,
    pub replacements: Vec<Replacement>,
    /// names and terms: recognizer hotwords where supported, and hints for the polish step
    pub vocabulary: Vec<String>,
    pub polish: PolishSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationPhase {
    #[default]
    Idle,
    Starting,
    Listening,
    Transcribing,
    Polishing,
    Inserting,
    Error,
    /// the text had nowhere to go and is shown with a copy button (`DictationState::card`)
    Card,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationErrorCode {
    NoModel,
    ModelLoading,
    ModelFailed,
    NoMic,
    MicDenied,
    MicLost,
    TooShort,
    NoSpeech,
    InsertFailed,
    Elevated,
    Failed,
    /// Changing the selection by voice: nothing is selected
    NoSelection,
    /// more is selected than the model is given
    TooLong,
    /// the service refused the key
    BadKey,
    /// no usable answer from the service; the selection is as it was
    EditFailed,
    /// the service answered that it did not understand the request
    EditUnclear,
}

/// Why a text is shown instead of being inserted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationCardKind {
    /// no text field, or the window did not take it
    Nowhere,
    /// a question about the selection was answered: nothing is replaced
    Answer,
    /// the changed selection, shown before it is replaced (`DictationSettings::edit_result`)
    Edit,
}

/// The text in the opened overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationCard {
    pub kind: DictationCardKind,
    pub text: String,
    /// the selection it was made from can take it: there is a "Replace" button
    #[serde(default)]
    pub can_replace: bool,
}

/// `dictation:state` payload and `dictation_state` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationState {
    pub phase: DictationPhase,
    /// grows by one per dictation
    pub session: u32,
    pub error: Option<DictationErrorCode>,
    /// the app the text goes to
    pub target: Option<TargetInfo>,
    pub trigger_mode: TriggerMode,
    /// ms, set while listening
    pub started_at: Option<i64>,
    /// non-fatal: `"polish_failed"`, `"polish_timeout"`, `"copied"`
    pub notice: Option<String>,
    /// with `idle` only: the text of the last dictation was inserted and there is no remark
    #[serde(default)]
    pub done: bool,
    /// set with `card` only
    #[serde(default)]
    pub card: Option<DictationCard>,
}

/// `dictation:partial` — live text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationPartial {
    pub session: u32,
    /// will not change any more
    pub committed: String,
    pub tentative: String,
}

/// `dictation:level`, about 30 times a second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationLevel {
    pub session: u32,
    /// RMS 0..1
    pub level: f32,
}

/// Result of "try it" in settings (nothing is inserted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationResult {
    pub text: String,
    pub raw_text: String,
    pub audio_ms: i64,
    pub recognition_ms: i64,
    /// 0 = not used
    pub polish_ms: i64,
    pub error: Option<DictationErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SttModelState {
    None,
    Downloading,
    Paused,
    Verifying,
    Ready,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SttFamily {
    Parakeet,
    Gigaam,
    Whisper,
    Nemotron,
    Canary,
    Sensevoice,
    Moonshine,
    Zipformer,
    Fastconformer,
    Qwen,
    Cohere,
    Tinyasr,
    Other,
}

/// One catalog entry with its state on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SttModel {
    pub id: String,
    pub name: String,
    pub family: SttFamily,
    /// ISO 639-1 codes; the main ones first
    pub languages: Vec<String>,
    pub language_count: u32,
    pub size_bytes: i64,
    /// true streaming (words while speaking)
    pub streaming: bool,
    pub punctuation: bool,
    /// can run on the video card
    pub gpu: bool,
    pub recommended: bool,
    /// 1..5
    pub accuracy: u32,
    /// 1..5
    pub speed: u32,
    pub license: String,
    pub source_url: String,
    pub note_en: String,
    pub note_ru: String,
    pub state: SttModelState,
    pub received_bytes: i64,
    pub bytes_per_sec: i64,
    /// `disk_full`, `network`, `checksum`, `http_<n>`, `io`
    pub error: Option<String>,
    /// files come from an installed Liquid Tools
    pub reused: bool,
}

/// `dictation:model` — at most 5 per second per model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SttModelProgress {
    pub id: String,
    pub state: SttModelState,
    pub received_bytes: i64,
    pub size_bytes: i64,
    pub bytes_per_sec: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SttEngineState {
    #[default]
    Unloaded,
    Loading,
    Ready,
    Error,
}

/// `dictation:engine` payload and `dictation_engine_status` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SttEngineStatus {
    pub state: SttEngineState,
    pub model: Option<String>,
    /// where it really runs (`gpu` / `cpu`)
    pub device: Option<DictationDevice>,
    pub gpu_name: Option<String>,
    /// GPU was asked for, CPU is used
    pub gpu_fallback: bool,
    pub load_ms: i64,
    pub error: Option<String>,
}

/// `dictation:trigger_captured`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerCaptured {
    /// `""` = cancelled
    pub input: String,
}

/// The key itself never leaves Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyStatus {
    pub present: bool,
    /// last 4 characters, `""` when absent
    pub hint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptState {
    Queued,
    Running,
    Done,
    Error,
}

/// Why a file has no text, or not all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptError {
    /// the file cannot be opened
    Unreadable,
    /// nothing here decodes it
    Unsupported,
    /// a video without sound
    NoAudio,
    /// the file broke off; with `state = done` the text up to there is kept
    Damaged,
    NoSpeech,
    NoModel,
    ModelFailed,
    /// the agent that asked for it has cancelled
    Stopped,
}

/// Up to 20 seconds of speech.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSegment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// `transcribe:changed` payload: one file of the queue, whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub id: u32,
    pub name: String,
    pub state: TranscriptState,
    /// how much of the file is behind
    pub done_ms: i64,
    /// 0 = not known
    pub duration_ms: i64,
    pub error: Option<TranscriptError>,
    pub segments: Vec<TranscriptSegment>,
    /// an AI agent asked for it (docs/mcp.md)
    pub from_agent: bool,
}

// ── MCP for AI agents (docs/mcp.md) ─────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct McpSettings {
    /// Agents on this computer get Liqlip by themselves and may transcribe files with it
    pub enabled: bool,
}

/// Agents whose settings Liqlip writes itself into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpAgent {
    ClaudeCode,
    /// CLI, IDE extension and desktop app: one file of settings
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpAgentState {
    /// not on this computer
    Missing,
    Connected,
    /// the user took Liqlip out of its settings
    Disconnected,
    /// its settings cannot be read or written
    Failed,
    /// `mcp.enabled` is off
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAgentLink {
    pub agent: McpAgent,
    pub state: McpAgentState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub agents: Vec<McpAgentLink>,
    /// `{"mcpServers": …}` for any other agent
    pub config: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn round_trip<T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug>(
        value: &T,
        expected: serde_json::Value,
    ) {
        let v = serde_json::to_value(value).unwrap();
        assert_eq!(v, expected);
        let back: T = serde_json::from_value(v).unwrap();
        assert_eq!(&back, value);
    }

    #[test]
    fn paste_mode_wire_shape() {
        round_trip(&PasteMode::Auto, json!("auto"));
        round_trip(&PasteMode::Plain, json!("plain"));
        round_trip(&PasteMode::Format(Format::Html), json!({ "format": "html" }));
        assert!(serde_json::from_value::<PasteMode>(json!("html")).is_err());
    }

    #[test]
    fn enums_use_contract_spelling() {
        round_trip(&Kind::Contact, json!("contact"));
        round_trip(&RememberSearch::Sec60, json!("60s"));
        round_trip(&PasteChord::CtrlShiftV, json!("ctrl+shift+v"));
        round_trip(&Retention::Month3, json!("3m"));
        round_trip(&PasteReason::FocusLost, json!("focus_lost"));
        round_trip(&HudKind::StackEmpty, json!("stack_empty"));
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.as_str()), Some(k));
        }
    }

    #[test]
    fn optional_fields_are_omitted_not_null() {
        round_trip(
            &PasteOutcome { result: PasteResult::Copied, reason: None },
            json!({ "result": "copied" }),
        );
        round_trip(
            &AppInfo { id: 1, exe: "c:\\a.exe".into(), name: "A".into(), icon_url: None, clip_count: Some(3) },
            json!({ "id": 1, "exe": "c:\\a.exe", "name": "A", "iconUrl": null, "clipCount": 3 }),
        );
        round_trip(&ClipMeta::default(), json!({}));
        // A request without the optional keys deserializes.
        let req: PasteRequest = serde_json::from_value(json!({ "ids": [1, 2], "mode": "plain" })).unwrap();
        assert_eq!(req.separator, None);
        assert_eq!(req.keep_open, None);
    }

    #[test]
    fn clip_detail_flattens_clip() {
        let clip = Clip {
            id: 7,
            kind: Kind::Link,
            title: None,
            preview: "example.com".into(),
            app_id: Some(2),
            created_at: 1,
            copied_at: 2,
            copy_count: 1,
            used_at: None,
            use_count: 0,
            favorite: false,
            folder_id: None,
            size: 11,
            width: None,
            height: None,
            char_count: Some(11),
            file_count: None,
            thumb_url: None,
            formats: vec![Format::Text],
            meta: ClipMeta { host: Some("example.com".into()), ..Default::default() },
            ocr: OcrState::None,
        };
        let detail = ClipDetail {
            clip,
            text: Some("example.com".into()),
            word_count: Some(1),
            line_count: Some(1),
            files: None,
            image_url: None,
            ocr_text: None,
        };
        let v = serde_json::to_value(&detail).unwrap();
        assert_eq!(v["id"], json!(7));
        assert_eq!(v["kind"], json!("link"));
        assert_eq!(v["meta"], json!({ "host": "example.com" }));
        assert_eq!(v["wordCount"], json!(1));
        assert_eq!(v["files"], json!(null));
        let back: ClipDetail = serde_json::from_value(v).unwrap();
        assert_eq!(back, detail);
    }

    #[test]
    fn counts_folder_keys_are_strings() {
        let mut folders = BTreeMap::new();
        folders.insert(3, 10);
        let counts = Counts { all: 10, kinds: PerKind::splat(1), favorites: 0, frequent: 0, snippets: 2, folders };
        let v = serde_json::to_value(&counts).unwrap();
        assert_eq!(v["folders"], json!({ "3": 10 }));
        assert_eq!(v["kinds"]["image"], json!(1));
        let back: Counts = serde_json::from_value(v).unwrap();
        assert_eq!(back, counts);
    }

    #[test]
    fn picker_close_is_empty_object() {
        round_trip(&PickerClose {}, json!({}));
    }

    /// W5 (§18.10): the screenshot contract on the wire.
    #[test]
    fn screenshot_wire_shapes() {
        round_trip(&Kind::Screenshot, json!("screenshot"));
        assert!(Kind::Screenshot.is_image() && Kind::Image.is_image() && !Kind::File.is_image());
        assert_eq!(serde_json::to_value(PerKind::splat(0)).unwrap().as_object().unwrap().len(), Kind::ALL.len());
        round_trip(&ShotAction::SaveAs, json!("save_as"));
        round_trip(&ShotEditorAction::SaveAs, json!("save_as"));
        round_trip(&ShotAddedError::SaveFailed, json!("save_failed"));
        round_trip(&HudKind::ShotFailed, json!("shot_failed"));
        round_trip(&HudKind::Countdown, json!("countdown"));
        round_trip(&HudKind::TextUnavailable, json!("text_unavailable"));
        round_trip(&HudKind::SaveFailed, json!("save_failed"));
        round_trip(&HudKind::CopyFailed, json!("copy_failed"));
        round_trip(&HudKind::DictationReady, json!("dictation_ready"));
        round_trip(&HudKind::DictationKept, json!("dictation_kept"));
        round_trip(&AppPreset { exe: "putty.exe".into(), preset: None }, json!({ "exe": "putty.exe", "preset": null }));
        round_trip(&HudKind::TranscriptReady, json!("transcript_ready"));
        round_trip(&PathKind::Shots, json!("shots"));
        round_trip(&WindowsSettingsPage::Keyboard, json!("keyboard"));
        round_trip(&MacPermission::Screen, json!("screen"));
        round_trip(
            &MacPermissions { accessibility: true, screen: false, microphone: MicPermission::Ask },
            json!({ "accessibility": true, "screen": false, "microphone": "ask" }),
        );
        round_trip(&ShotAfterCapture::None, json!("none"));
        round_trip(
            &ClipMeta { shot: Some(ShotMeta { saved_path: None, edited: true }), ..Default::default() },
            json!({ "shot": { "savedPath": null, "edited": true } }),
        );
        let session = ShotSession {
            id: 1,
            mode: ShotSessionMode::Text,
            monitor: MonitorFrame {
                index: 0,
                id: "\\\\.\\DISPLAY1".into(),
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
                scale: 1.25,
                frame_url: "http://liq.localhost/shot/1/0.bmp".into(),
            },
            windows: vec![WinRect { x: 0, y: 0, w: 10, h: 10, children: vec![WinRect { x: 1, y: 1, w: 2, h: 2, children: vec![], id: 0 }], id: 7 }],
            cursor: Some(ShotPoint { x: 5, y: 6 }),
            last_region: None,
            quick: false,
            magnifier: true,
            dimensions: true,
        };
        let v = serde_json::to_value(&session).unwrap();
        assert_eq!(v["monitor"]["frameUrl"], json!("http://liq.localhost/shot/1/0.bmp"));
        assert_eq!(v["lastRegion"], json!(null));
        assert_eq!(v["cursor"], json!({ "x": 5, "y": 6 }));
        assert_eq!(v["windows"][0]["children"][0]["w"], json!(2));
        assert_eq!(serde_json::from_value::<ShotSession>(v).unwrap(), session);
        round_trip(
            &ShotAdded { clip: None, saved_path: None, temp_path: Some("C:\\t.png".into()), monitor: "M".into(), error: Some(ShotAddedError::SaveFailed), video: None },
            json!({ "clip": null, "savedPath": null, "tempPath": "C:\\t.png", "monitor": "M", "error": "save_failed", "video": null }),
        );
        round_trip(&ShotEnd { session_id: 4 }, json!({ "sessionId": 4 }));
        // The annotation document stays opaque: whatever the editor wrote comes back as is.
        let doc = json!({ "v": 1, "w": 4, "h": 2, "unit": 2, "crop": null, "objects": [{ "id": "x", "kind": "counter", "n": null, "future": true }] });
        let commit: ShotEditorCommit =
            serde_json::from_value(json!({ "clipId": 5, "action": "done", "doc": doc, "width": 4, "height": 2 })).unwrap();
        assert_eq!(commit.doc, doc);
    }
}
