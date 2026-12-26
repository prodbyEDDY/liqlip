// Typed subscriptions — ONE function per §9.7 event (docs/ARCHITECTURE.md §9.7).
// Hub file (coordinator). Inside Tauri they use `listen`; in a plain browser they
// subscribe to the mock event bus (`./mock/bus.ts`). Each returns a disposer.
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "./runtime";
import type {
  CaptureStatus,
  ClipsChanged,
  HotkeyFired,
  HotkeysCaptured,
  HudShow,
  ImportProgress,
  OcrProgress,
  PickerClose,
  PickerLayout,
  PickerOpen,
  ResolvedTheme,
  Settings,
  SettingsNavigate,
  RecordState,
  ShotAdded,
  ShotEditorPayload,
  ShotEnd,
  ShotSession,
  SnippetExpand,
  Stack,
  DictationLevel,
  DictationPartial,
  DictationState,
  SttEngineStatus,
  SttModelProgress,
  Transcript,
  TriggerCaptured,
  UpdateProgress,
} from "./types";

export type Unlisten = () => void;

/** Event names (mirror `src-tauri/src/events.rs`). */
export const EVENTS = {
  clipsChanged: "clips:changed",
  pickerOpen: "picker:open",
  pickerClose: "picker:close",
  pickerLayout: "picker:layout",
  captureStatus: "capture:status",
  stackChanged: "stack:changed",
  snippetExpand: "snippet:expand",
  settingsChanged: "settings:changed",
  settingsNavigate: "settings:navigate",
  hotkeysCaptured: "hotkeys:captured",
  hotkeysFired: "hotkeys:fired",
  hudShow: "hud:show",
  ocrProgress: "ocr:progress",
  importProgress: "import:progress",
  updateProgress: "update:progress",
  themeChanged: "theme://changed",
  shotSession: "shot:session",
  shotEnd: "shot:end",
  shotAdded: "shot:added",
  shotEditor: "shot:editor",
  recordState: "record:state",
  dictationState: "dictation:state",
  dictationLevel: "dictation:level",
  dictationPartial: "dictation:partial",
  dictationModel: "dictation:model",
  dictationEngine: "dictation:engine",
  dictationTriggerCaptured: "dictation:trigger_captured",
  transcribeChanged: "transcribe:changed",
  trayOpen: "tray:open",
} as const;

export type EventName = (typeof EVENTS)[keyof typeof EVENTS];

export async function on<T>(event: EventName, cb: (payload: T) => void): Promise<Unlisten> {
  if (__TAURI_BUILD__ || isTauri()) return listen<T>(event, (e) => cb(e.payload));
  const { mockListen } = await import("./mock/bus");
  return mockListen<T>(event, cb);
}

/** store/capture → picker, settings. Show "New items" only for `origin: 'capture'`. */
export const onClipsChanged = (cb: (p: ClipsChanged) => void) => on(EVENTS.clipsChanged, cb);
/** picker → picker */
export const onPickerOpen = (cb: (p: PickerOpen) => void) => on(EVENTS.pickerOpen, cb);
/** picker → picker (release rows 260 ms later) */
export const onPickerClose = (cb: (p: PickerClose) => void) => on(EVENTS.pickerClose, cb);
/** picker → picker */
export const onPickerLayout = (cb: (p: PickerLayout) => void) => on(EVENTS.pickerLayout, cb);
/** capture → picker, settings */
export const onCaptureStatus = (cb: (p: CaptureStatus) => void) => on(EVENTS.captureStatus, cb);
/** paste → picker */
export const onStackChanged = (cb: (p: Stack) => void) => on(EVENTS.stackChanged, cb);
/** expand → picker */
export const onSnippetExpand = (cb: (p: SnippetExpand) => void) => on(EVENTS.snippetExpand, cb);
/** settings → all windows */
export const onSettingsChanged = (cb: (p: Settings) => void) => on(EVENTS.settingsChanged, cb);
/** picker (`settings_open`) → settings */
export const onSettingsNavigate = (cb: (p: SettingsNavigate) => void) => on(EVENTS.settingsNavigate, cb);
/** hotkeys → settings; `combo === ""` = recording cancelled */
export const onHotkeysCaptured = (cb: (p: HotkeysCaptured) => void) => on(EVENTS.hotkeysCaptured, cb);
/** hotkeys → settings: a global shortcut reached Liqlip */
export const onHotkeyFired = (cb: (p: HotkeyFired) => void) => on(EVENTS.hotkeysFired, cb);
/** picker/paste/hotkeys/screenshot → hud (W5 kinds: countdown · shot_failed · text_copied · text_empty) */
export const onHudShow = (cb: (p: HudShow) => void) => on(EVENTS.hudShow, cb);
/** ocr → settings */
export const onOcrProgress = (cb: (p: OcrProgress) => void) => on(EVENTS.ocrProgress, cb);
/** import → settings */
export const onImportProgress = (cb: (p: ImportProgress) => void) => on(EVENTS.importProgress, cb);
/** update → settings, the update window */
export const onUpdateProgress = (cb: (p: UpdateProgress) => void) => on(EVENTS.updateProgress, cb);
/** theme → all windows (the resolved theme) */
export const onThemeChanged = (cb: (p: ResolvedTheme) => void) => on(EVENTS.themeChanged, cb);

// Screenshots (W5, ARCHITECTURE §18.10)

/** screenshot → capture: a session started or moved to another monitor */
export const onShotSession = (cb: (p: ShotSession) => void) => on(EVENTS.shotSession, cb);
/** screenshot → capture, shots: the session ended (committed or cancelled) */
export const onShotEnd = (cb: (p: ShotEnd) => void) => on(EVENTS.shotEnd, cb);
/** screenshot → shots: a shot was taken (`clip: null` when screenshots are not kept) */
export const onShotAdded = (cb: (p: ShotAdded) => void) => on(EVENTS.shotAdded, cb);
/** screenshot → editor: show another record in the open editor */
export const onShotEditor = (cb: (p: ShotEditorPayload) => void) => on(EVENTS.shotEditor, cb);
/** record → recorder: the phase changed or a second of the countdown passed (§21) */
export const onRecordState = (cb: (p: RecordState) => void) => on(EVENTS.recordState, cb);

// Dictation (v1.2): state, level and partial go to the overlay and settings, the rest to settings
export const onDictationState = (cb: (p: DictationState) => void) => on(EVENTS.dictationState, cb);
export const onDictationLevel = (cb: (p: DictationLevel) => void) => on(EVENTS.dictationLevel, cb);
export const onDictationPartial = (cb: (p: DictationPartial) => void) => on(EVENTS.dictationPartial, cb);
export const onDictationModel = (cb: (p: SttModelProgress) => void) => on(EVENTS.dictationModel, cb);
export const onDictationEngine = (cb: (p: SttEngineStatus) => void) => on(EVENTS.dictationEngine, cb);
export const onDictationTriggerCaptured = (cb: (p: TriggerCaptured) => void) => on(EVENTS.dictationTriggerCaptured, cb);
/** transcribe → settings: a file was added, went on or ended */
export const onTranscribeChanged = (cb: (p: Transcript) => void) => on(EVENTS.transcribeChanged, cb);
/** tray → its menu: a right click on the icon, draw the state of this moment */
export const onTrayOpen = (cb: () => void) => on(EVENTS.trayOpen, cb);
