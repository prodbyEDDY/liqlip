// Typed wrappers — ONE function per §9.6 command (docs/ARCHITECTURE.md §9.6, §15).
// Hub file (coordinator). Inside Tauri every call goes to `invoke`; in a plain browser it
// goes to the in-memory mock (`./mock`), which implements every command.
// Argument objects use the camelCase keys Tauri maps onto the snake_case Rust parameters.
// Rejections are strings "<code>: <detail>" (code: not_found | busy | invalid | failed |
// unimplemented) — see `./errors.ts`.
// Two commands take a RAW body instead of named arguments (`shot_commit`,
// `shot_editor_commit`, ARCHITECTURE §18.4): their wrappers pass `frameBody(header, rgba)`.
import { invoke } from "@tauri-apps/api/core";
import { frameBody, type Pixels } from "./frame";
import { isTauri } from "./runtime";
import type {
  AppInfo,
  AppMeta,
  BackupMode,
  CaptureStatus,
  ClearResult,
  ClearScope,
  Clip,
  ClipDetail,
  CopyRequest,
  Counts,
  DragOutcome,
  EditedClip,
  FeedQuery,
  Folder,
  ImportProbe,
  ImportReport,
  MonitorInfo,
  OcrStatus,
  Page,
  PolishProvider,
  PinPayload,
  PasteOutcome,
  PasteRequest,
  PathKind,
  RunningApp,
  Settings,
  SettingsResult,
  RecordFileAction,
  RecordRequest,
  RecordState,
  ShotAdded,
  ShotCommit,
  ShotCommitResult,
  ShotEditorCommit,
  ShotEditorPayload,
  ShotMode,
  ShotSession,
  ShotStage,
  ShotStatus,
  Snippet,
  SnippetExpandRequest,
  SnippetInput,
  Stack,
  StorageStats,
  TargetInfo,
  TextPasteRequest,
  UndoResult,
  WindowsSettingsPage,
  MacPermission,
  MacPermissions,
  ApiKeyStatus,
  DictationResult,
  DictationState,
  McpAgent,
  McpStatus,
  MicInfo,
  SttEngineStatus,
  SttModel,
  Transcript,
  TrayMenu,
  UpdateInfo,
} from "./types";

export { frameBody, type Pixels } from "./frame";

/** Named arguments, or a raw body (`Uint8Array`, sent as is — Tauri hands the command
 *  `InvokeBody::Raw`; no headers are needed, everything is inside the body). */
export type CommandArgs = Record<string, unknown> | Uint8Array;

/** Invoke a command in Tauri, or the mock in a browser. Command names are kept in sync
 *  with `src-tauri/src/lib.rs` and the mock router by `tests/contract.test.mjs`. */
export async function call<T>(cmd: string, args: CommandArgs = {}): Promise<T> {
  if (__TAURI_BUILD__ || isTauri()) return invoke<T>(cmd, args);
  const { mockInvoke } = await import("./mock");
  return mockInvoke<T>(cmd, args);
}

// ── settings (W0, implemented) ──────────────────────────────────────

/** `settings_get` — Current settings (defaults come from Rust, never from the UI). */
export const settingsGet = (): Promise<Settings> => call<Settings>("settings_get");

/** `settings_set` — Apply a full Settings object; rejected fields are listed in `errors`. */
export const settingsSet = (settings: Settings): Promise<SettingsResult> =>
  call<SettingsResult>("settings_set", { settings });

/** `app_info` — Version and data/log folders. */
export const appInfo = (): Promise<AppMeta> => call<AppMeta>("app_info");

/** `open_path` — Open the data, log or screenshot folder in Explorer. */
export const openPath = (which: PathKind): Promise<void> => call<void>("open_path", { which });

/** `open_channel` — The developer's Telegram channel in the browser. */
export const openChannel = (): Promise<void> => call<void>("open_channel");

/** `pick_exe` — Native "choose an .exe" dialog; `null` = cancelled. */
export const pickExe = (): Promise<string | null> => call<string | null>("pick_exe");

/** `pick_folder` — Native "choose a folder" dialog (the screenshot folder); `null` = cancelled. */
export const pickFolder = (): Promise<string | null> => call<string | null>("pick_folder");

/** `save_text_file` — Native "save as" dialog, then write a UTF-8 text; the path, `null` = cancelled. */
export const saveTextFile = (name: string, text: string): Promise<string | null> => call<string | null>("save_text_file", { name, text });

/** `update_check` — Is there a newer release on GitHub? `null` = this is the latest version. */
export const updateCheck = (): Promise<UpdateInfo | null> => call<UpdateInfo | null>("update_check");

/** `update_found` — The newer release found earlier, without asking GitHub. */
export const updateFound = (): Promise<UpdateInfo | null> => call<UpdateInfo | null>("update_found");

/** `update_notice_ready` — The update window has its text: show it. */
export const updateNoticeReady = (): Promise<void> => call<void>("update_notice_ready");

/** `update_notice_close` — Close the update window. */
export const updateNoticeClose = (): Promise<void> => call<void>("update_notice_close");

/** `update_install` — Download what the check found (`update:progress`) and restart into it. */
export const updateInstall = (): Promise<void> => call<void>("update_install");

// ── store (W1-A) ───────────────────────────────────────────────────

/** `clips_list` — One page of the feed (filters, free text, opaque cursor). */
export const clipsList = (q: FeedQuery): Promise<Page> =>
  call<Page>("clips_list", { q });

/** `clips_counts` — Pill counters. */
export const clipsCounts = (): Promise<Counts> =>
  call<Counts>("clips_counts");

/** `clip_detail` — Full record for Quick Look. */
export const clipDetail = (id: number): Promise<ClipDetail> =>
  call<ClipDetail>("clip_detail", { id });

/** `clip_set_favorite` — Mark / unmark favorites (new favorites go to the end of the manual order). */
export const clipSetFavorite = (ids: number[], value: boolean): Promise<UndoResult> =>
  call<UndoResult>("clip_set_favorite", { ids, value });

/** `clip_move_favorite` — Manual order inside the Favorites pill; `beforeId: null` = move to the end. */
export const clipMoveFavorite = (id: number, beforeId: number | null): Promise<UndoResult> =>
  call<UndoResult>("clip_move_favorite", { id, beforeId });

/** `clip_move_in_folder` — Manual order inside the record's folder; `beforeId: null` = move to the end. */
export const clipMoveInFolder = (id: number, beforeId: number | null): Promise<UndoResult> =>
  call<UndoResult>("clip_move_in_folder", { id, beforeId });

/** `clip_set_folder` — Move to a folder (`null` = remove from folder); new members land at its top. */
export const clipSetFolder = (ids: number[], folderId: number | null): Promise<UndoResult> =>
  call<UndoResult>("clip_set_folder", { ids, folderId });

/** `clip_rename` — User title (`null` = automatic). */
export const clipRename = (id: number, title: string | null): Promise<Clip> =>
  call<Clip>("clip_rename", { id, title });

/** `clip_update_text` — Edit the text in place (re-hash; drops html/rtf — the undo token brings them back). */
export const clipUpdateText = (id: number, text: string): Promise<EditedClip> =>
  call<EditedClip>("clip_update_text", { id, text });

/** `clip_create_text` — New record from text (merge, transform → save); not routed through capture. */
export const clipCreateText = (text: string, folderId: number | null = null): Promise<Clip> =>
  call<Clip>("clip_create_text", { text, folderId });

/** `clips_delete` — Soft delete with an undo token (2 min). */
export const clipsDelete = (ids: number[]): Promise<UndoResult> =>
  call<UndoResult>("clips_delete", { ids });

/** `clips_undo` — Undo a delete / move / clear; `false` if the token expired. */
export const clipsUndo = (token: string): Promise<boolean> =>
  call<boolean>("clips_undo", { token });

/** `clips_delete_recent` — Hard-delete everything copied in the last N minutes (no undo); returns the count. */
export const clipsDeleteRecent = (minutes: number): Promise<number> =>
  call<number>("clips_delete_recent", { minutes });

/** `clips_clear` — 'history' keeps favorites/folders/snippets (undoable); 'all' removes everything but snippets. */
export const clipsClear = (scope: ClearScope): Promise<ClearResult> =>
  call<ClearResult>("clips_clear", { scope });

/** `folders_list` — Folders in manual order, with counts. */
export const foldersList = (): Promise<Folder[]> =>
  call<Folder[]>("folders_list");

/** `folder_create` — Create a folder (`invalid: exists` on a case-insensitive name clash). */
export const folderCreate = (name: string): Promise<Folder> =>
  call<Folder>("folder_create", { name });

/** `folder_rename` — Rename a folder. */
export const folderRename = (id: number, name: string): Promise<Folder> =>
  call<Folder>("folder_rename", { id, name });

/** `folder_move` — Reorder folders; `beforeId: null` = move to the end. */
export const folderMove = (id: number, beforeId: number | null): Promise<void> =>
  call<void>("folder_move", { id, beforeId });

/** `folder_delete` — Delete a folder; its records stay in history unless `withClips`. */
export const folderDelete = (id: number, withClips: boolean): Promise<UndoResult> =>
  call<UndoResult>("folder_delete", { id, withClips });

/** `snippets_list` — Snippets matching `text` ("" = all), manual order. */
export const snippetsList = (text: string): Promise<Snippet[]> =>
  call<Snippet[]>("snippets_list", { text });

/** `snippet_save` — Create (no id) or update a snippet. */
export const snippetSave = (input: SnippetInput): Promise<Snippet> =>
  call<Snippet>("snippet_save", { input });

/** `snippet_delete` — Delete a snippet. */
export const snippetDelete = (id: number): Promise<void> =>
  call<void>("snippet_delete", { id });

/** `snippet_mark_used` — Bump a snippet's use counter. */
export const snippetMarkUsed = (id: number): Promise<void> =>
  call<void>("snippet_mark_used", { id });

/** `snippet_move` — Manual snippet order (W2-B); `beforeId: null` = move to the end. */
export const snippetMove = (id: number, beforeId: number | null): Promise<void> =>
  call<void>("snippet_move", { id, beforeId });

/** `snippet_expand` — Replace the keyword just typed with the snippet's text (answer to `snippet:expand`). */
export const snippetExpand = (req: SnippetExpandRequest): Promise<PasteOutcome> =>
  call<PasteOutcome>("snippet_expand", { req });

/** `apps_list` — Source applications with record counts. */
export const appsList = (): Promise<AppInfo[]> =>
  call<AppInfo[]>("apps_list");

/** `storage_stats` — Database / media sizes. */
export const storageStats = (): Promise<StorageStats> =>
  call<StorageStats>("storage_stats");

// ── paste (W1-C) ───────────────────────────────────────────────────

/** `clip_paste` — Paste records into the target window (or copy when there is none). */
export const clipPaste = (req: PasteRequest): Promise<PasteOutcome> =>
  call<PasteOutcome>("clip_paste", { req });

/** `clip_copy` — Put records on the clipboard only. */
export const clipCopy = (req: CopyRequest): Promise<PasteOutcome> =>
  call<PasteOutcome>("clip_copy", { req });

/** `text_paste` — Paste arbitrary text (snippets, transforms); `caretBack` = ← presses after. */
export const textPaste = (req: TextPasteRequest): Promise<PasteOutcome> =>
  call<PasteOutcome>("text_paste", { req });

/** `text_copy` — Put arbitrary text on the clipboard. */
export const textCopy = (text: string): Promise<void> =>
  call<void>("text_copy", { text });

/** `clipboard_text` — The clipboard's current text (`{clipboard}` in snippets); `null` = no text. */
export const clipboardText = (): Promise<string | null> =>
  call<string | null>("clipboard_text", {});

/** `clip_open` — Open a link in the browser / a file with its default app. */
export const clipOpen = (id: number): Promise<void> =>
  call<void>("clip_open", { id });

/** `clip_open_with` — "Open with…" dialog for a file record. */
export const clipOpenWith = (id: number): Promise<void> =>
  call<void>("clip_open_with", { id });

/** `clip_reveal` — Show the file (or the stored image) in Explorer. */
export const clipReveal = (id: number): Promise<void> =>
  call<void>("clip_reveal", { id });

/** `clip_drag_out` — Native OLE drag of records out of the shelf. */
export const clipDragOut = (ids: number[]): Promise<DragOutcome> =>
  call<DragOutcome>("clip_drag_out", { ids });

/** `stack_get` — Current paste stack (safe read; empty until W1-C). */
export const stackGet = (): Promise<Stack> =>
  call<Stack>("stack_get");

/** `stack_add` — Append records to the paste stack. */
export const stackAdd = (ids: number[]): Promise<Stack> =>
  call<Stack>("stack_add", { ids });

/** `stack_remove` — Remove one stack item. */
export const stackRemove = (key: string): Promise<Stack> =>
  call<Stack>("stack_remove", { key });

/** `stack_move` — Reorder the stack; `beforeKey: null` = move to the end. */
export const stackMove = (key: string, beforeKey: string | null): Promise<Stack> =>
  call<Stack>("stack_move", { key, beforeKey });

/** `stack_reverse` — Reverse the stack order. */
export const stackReverse = (): Promise<Stack> =>
  call<Stack>("stack_reverse");

/** `stack_clear` — Empty the stack. */
export const stackClear = (): Promise<Stack> =>
  call<Stack>("stack_clear");

/** `stack_paste_all` — Paste the whole stack joined by `separator`. */
export const stackPasteAll = (separator: string): Promise<PasteOutcome> =>
  call<PasteOutcome>("stack_paste_all", { separator });

/** `stack_paste_next` — Paste the top item into the active window and pop it. */
export const stackPasteNext = (): Promise<PasteOutcome> =>
  call<PasteOutcome>("stack_paste_next");

// ── capture (W1-B) ─────────────────────────────────────────────────

/** `capture_status` — Recording state (safe read; "recording" until W1-B). */
export const captureStatus = (): Promise<CaptureStatus> =>
  call<CaptureStatus>("capture_status");

/** `capture_pause` — Pause recording for N minutes (`null` = until resumed). */
export const capturePause = (minutes: number | null): Promise<CaptureStatus> =>
  call<CaptureStatus>("capture_pause", { minutes });

/** `capture_resume` — Resume recording. */
export const captureResume = (): Promise<CaptureStatus> =>
  call<CaptureStatus>("capture_resume");

/** `capture_ignore_next` — Skip the next copy (one-shot). */
export const captureIgnoreNext = (): Promise<CaptureStatus> =>
  call<CaptureStatus>("capture_ignore_next");

/** `capture_set_collect` — "Collect copies into the paste stack" mode. */
export const captureSetCollect = (value: boolean): Promise<CaptureStatus> =>
  call<CaptureStatus>("capture_set_collect", { value });

/** `apps_running` — Running applications with windows (ignored-apps picker). */
export const appsRunning = (): Promise<RunningApp[]> =>
  call<RunningApp[]>("apps_running");

// ── picker (W1-D) ──────────────────────────────────────────────────

/** `picker_hide` — Close the shelf (Esc); `restoreFocus` returns focus to the target. */
export const pickerHide = (restoreFocus: boolean): Promise<void> =>
  call<void>("picker_hide", { restoreFocus });

/** `picker_make_interactive` — Hover-opened shelf → focusable + active (click into search). */
export const pickerMakeInteractive = (): Promise<void> =>
  call<void>("picker_make_interactive");

/** `picker_target` — The window the shelf will paste into (safe read; `null` until W1-C). */
export const pickerTarget = (): Promise<TargetInfo | null> =>
  call<TargetInfo | null>("picker_target");

/** `settings_open` — Show the settings window (+ `settings:navigate`). */
export const settingsOpen = (section: string | null = null): Promise<void> =>
  call<void>("settings_open", { section });

/** `monitors_list` — Monitors for the "Monitor" setting. */
export const monitorsList = (): Promise<MonitorInfo[]> =>
  call<MonitorInfo[]>("monitors_list");

// ── hotkeys (W1-D) ─────────────────────────────────────────────────

/** `hotkey_record_start` — Start native chord recording (result via `hotkeys:captured`). */
export const hotkeyRecordStart = (): Promise<void> =>
  call<void>("hotkey_record_start");

/** `hotkey_record_stop` — Stop native chord recording. */
export const hotkeyRecordStop = (): Promise<void> =>
  call<void>("hotkey_record_stop");

// ── ocr (W2-A) ─────────────────────────────────────────────────────

/** `ocr_status` — OCR availability, installed languages, queue length. */
export const ocrStatus = (): Promise<OcrStatus> =>
  call<OcrStatus>("ocr_status");

/** `ocr_reindex` — Re-run OCR on every image in the background (`ocr:progress`). */
export const ocrReindex = (): Promise<void> =>
  call<void>("ocr_reindex");

/** `clip_ocr` — Recognized text of one image record. */
export const clipOcr = (id: number): Promise<string> =>
  call<string>("clip_ocr", { id });

// ── import (W2-B) ──────────────────────────────────────────────────

/** `import_lt_probe` — Look for a Liquid Tools clipboard database. */
export const importLtProbe = (): Promise<ImportProbe> =>
  call<ImportProbe>("import_lt_probe");

/** `import_lt_run` — Import Liquid Tools history (idempotent; `import:progress`). */
export const importLtRun = (): Promise<ImportReport> =>
  call<ImportReport>("import_lt_run");

/** `backup_export` — Export a `.liqlip` backup; returns the path (`null` = cancelled). */
export const backupExport = (): Promise<string | null> =>
  call<string | null>("backup_export");

/** `backup_import` — Restore a backup (replace or merge). */
export const backupImport = (mode: BackupMode): Promise<ImportReport> =>
  call<ImportReport>("backup_import", { mode });

// ── screenshot (W5-A contract §18.10; W6-A capture/commit/files, W6-B windows/status) ──

/** `shot_capture` — Start a capture: `region` / `text` open the overlay, `screen` / `window` /
 *  `repeat` commit at once; `delay` (s) shows a countdown first. */
export const shotCapture = (mode: ShotMode, delay: number | null = null): Promise<void> =>
  call<void>("shot_capture", { mode, delay });

/** `shot_session` — The open capture session (`null` — none); the overlay asks on load. */
export const shotSession = (): Promise<ShotSession | null> =>
  call<ShotSession | null>("shot_session");

/** `shot_stage` — The overlay's stage (`select` lets the session follow the cursor). */
export const shotStage = (sessionId: number, stage: ShotStage): Promise<void> =>
  call<void>("shot_stage", { sessionId, stage });

/** `shot_commit` — Finish a session (raw body §18.4). `rgba` = the flattened crop when there
 *  are annotations (`commit.width/height` = its size); omit it (width = height = 0) and Rust
 *  crops the frozen frame itself. */
export const shotCommit = (commit: ShotCommit, rgba: Pixels | null = null): Promise<ShotCommitResult> =>
  call<ShotCommitResult>("shot_commit", frameBody(commit, rgba));

/** `shot_cancel` — Close the overlay without a shot. */
export const shotCancel = (sessionId: number): Promise<void> =>
  call<void>("shot_cancel", { sessionId });

/** `shot_edit` — Open the editor window on a screenshot / image record. */
export const shotEdit = (id: number): Promise<void> =>
  call<void>("shot_edit", { id });

/** `shot_editor_get` — What the editor window shows (`null` — nothing). */
export const shotEditorGet = (): Promise<ShotEditorPayload | null> =>
  call<ShotEditorPayload | null>("shot_editor_get");

/** `shot_editor_switch` — Answer a pending switch to another record (`accept` = drop the changes). */
export const shotEditorSwitch = (accept: boolean): Promise<void> =>
  call<void>("shot_editor_switch", { accept });

/** `shot_editor_commit` — Copy / pin / save as / Done from the editor (raw body, same framing) →
 *  the record; `null` — "Save as…" was cancelled (W8-A). */
export const shotEditorCommit = (commit: ShotEditorCommit, rgba: Pixels | null = null): Promise<Clip | null> =>
  call<Clip | null>("shot_editor_commit", frameBody(commit, rgba));

/** `shot_pin` — Pin a record on the screen (up to 6). */
export const shotPin = (id: number): Promise<void> =>
  call<void>("shot_pin", { id });

/** `shot_pin_get` — The record of the calling `pin-<n>` window. */
export const shotPinGet = (): Promise<PinPayload | null> =>
  call<PinPayload | null>("shot_pin_get");

/** `shot_pin_resize` — Scale the calling pin window around the cursor. */
export const shotPinResize = (scale: number): Promise<void> =>
  call<void>("shot_pin_resize", { scale });

/** `shot_pin_close` — Close the calling pin window. */
export const shotPinClose = (): Promise<void> =>
  call<void>("shot_pin_close");

/** `shot_save` — Save to the screenshot folder; returns the path. */
export const shotSave = (id: number): Promise<string> =>
  call<string>("shot_save", { id });

/** `shot_save_as` — "Save as…" dialog; returns the path (`null` = cancelled). */
export const shotSaveAs = (id: number): Promise<string | null> =>
  call<string | null>("shot_save_as", { id });

/** `shot_reveal` — Explorer with the saved file selected. */
export const shotReveal = (id: number): Promise<void> =>
  call<void>("shot_reveal", { id });

/** `shot_temp_copy` — Copy a shot kept out of history (QAO card; `name` = its temp file name). */
export const shotTempCopy = (name: string): Promise<void> =>
  call<void>("shot_temp_copy", { name });

/** `shot_temp_save_as` — "Save as…" for a shot kept out of history; the path, `null` = cancelled. */
export const shotTempSaveAs = (name: string): Promise<string | null> =>
  call<string | null>("shot_temp_save_as", { name });

/** `shots_pending` — The QAO page subscribed: the `shot:added` payloads that came before. */
export const shotsPending = (): Promise<ShotAdded[]> =>
  call<ShotAdded[]>("shots_pending");

/** `shots_hud_layout` — The QAO stack's height in logical px (the window follows). */
export const shotsHudLayout = (height: number): Promise<void> =>
  call<void>("shots_hud_layout", { height });

/** `shots_hud_hide` — The QAO stack is empty: hide its window. */
export const shotsHudHide = (): Promise<void> =>
  call<void>("shots_hud_hide");

// ── screen recording (§21) ──

/** `record_start` — Close the overlay and record what it chose, after a countdown. */
export const recordStart = (req: RecordRequest): Promise<void> =>
  call<void>("record_start", { req });

/** `record_state` — The recording that runs (`idle` — none); the bar asks on load. */
export const recordState = (): Promise<RecordState> =>
  call<RecordState>("record_state");

/** `record_pause` — Pause, or go on. */
export const recordPause = (on: boolean): Promise<void> =>
  call<void>("record_pause", { on });

/** `record_stop` — End the recording; in the countdown — call it off. */
export const recordStop = (): Promise<void> =>
  call<void>("record_stop");

/** `record_file` — A button of the card of recording `id`; an outcome for `drag` only. */
export const recordFile = (id: number, action: RecordFileAction): Promise<DragOutcome | null> =>
  call<DragOutcome | null>("record_file", { id, action });

/** `shot_status` — PrtSc vs the Snipping Tool + screenshot hotkey errors. */
export const shotStatus = (): Promise<ShotStatus> =>
  call<ShotStatus>("shot_status");

/** `open_windows_settings` — Open a Windows Settings page (`keyboard` — the PrtSc switch). */
export const openWindowsSettings = (page: WindowsSettingsPage): Promise<void> =>
  call<void>("open_windows_settings", { page });

/** `mac_permissions` — What macOS allows Liqlip; `null` on Windows. */
export const macPermissions = (): Promise<MacPermissions | null> =>
  call<MacPermissions | null>("mac_permissions");

/** `mac_permission_ask` — The system's question, or its settings page once it was asked. */
export const macPermissionAsk = (permission: MacPermission): Promise<void> =>
  call<void>("mac_permission_ask", { permission });

// ── dictation (v1.2, docs/dictation.md) ─────────────────────────────

/** `dictation_state` — Current phase (the overlay and settings ask on load). */
export const dictationState = (): Promise<DictationState> =>
  call<DictationState>("dictation_state");

/** `dictation_toggle` — Start / stop, as a toggle trigger does. */
export const dictationToggle = (): Promise<void> =>
  call<void>("dictation_toggle");

/** `dictation_cancel` — Drop the current dictation. */
export const dictationCancel = (): Promise<void> =>
  call<void>("dictation_cancel");

/** `dictation_repeat_last` — Insert the last dictated text again. */
export const dictationRepeatLast = (): Promise<void> =>
  call<void>("dictation_repeat_last");

/** `dictation_card_copy` — Copy the text of the open card and close it. */
export const dictationCardCopy = () =>
  call<void>("dictation_card_copy");

/** `dictation_card_replace` — Put the text of the open card over the selection it was made from and close it. */
export const dictationCardReplace = () =>
  call<void>("dictation_card_replace");

/** `dictation_card_close` — Close the card without copying. */
export const dictationCardClose = () =>
  call<void>("dictation_card_close");

/** `dictation_card_shown` — The card is laid out, this many logical px high: it takes the mouse. */
export const dictationCardShown = (height: number) =>
  call<void>("dictation_card_shown", { height });

/** `dictation_try_start` — "Try it": record without inserting. */
export const dictationTryStart = (): Promise<void> =>
  call<void>("dictation_try_start");

/** `dictation_try_stop` — Finish "try it" and return the text. */
export const dictationTryStop = (): Promise<DictationResult> =>
  call<DictationResult>("dictation_try_stop");

/** `dictation_mics` — Input devices. */
export const dictationMics = (): Promise<MicInfo[]> =>
  call<MicInfo[]>("dictation_mics");

/** `dictation_mic_test` — Level meter in settings (`dictation:level`, session 0). */
export const dictationMicTest = (on: boolean): Promise<void> =>
  call<void>("dictation_mic_test", { on });

/** `dictation_models` — The catalog with the state on disk. */
export const dictationModels = (): Promise<SttModel[]> =>
  call<SttModel[]>("dictation_models");

/** `dictation_model_download` — Start or resume a download. */
export const dictationModelDownload = (id: string): Promise<void> =>
  call<void>("dictation_model_download", { id });

/** `dictation_model_pause` — Pause, keeping partial files. */
export const dictationModelPause = (id: string): Promise<void> =>
  call<void>("dictation_model_pause", { id });

/** `dictation_model_cancel` — Stop and delete partial files. */
export const dictationModelCancel = (id: string): Promise<void> =>
  call<void>("dictation_model_cancel", { id });

/** `dictation_model_delete` — Delete a downloaded model. */
export const dictationModelDelete = (id: string): Promise<void> =>
  call<void>("dictation_model_delete", { id });

/** `dictation_models_folder` — Open the models folder. */
export const dictationModelsFolder = (): Promise<void> =>
  call<void>("dictation_models_folder");

/** `dictation_engine_status` — What is loaded and where it runs. */
export const dictationEngineStatus = (): Promise<SttEngineStatus> =>
  call<SttEngineStatus>("dictation_engine_status");

/** `dictation_engine_load` — Load the active model now. */
export const dictationEngineLoad = (): Promise<SttEngineStatus> =>
  call<SttEngineStatus>("dictation_engine_load");

/** `dictation_engine_unload` — Free the memory. */
export const dictationEngineUnload = (): Promise<void> =>
  call<void>("dictation_engine_unload");

/** `dictation_trigger_record` — Record a key, chord or mouse button → `dictation:trigger_captured`. */
export const dictationTriggerRecord = (on: boolean): Promise<void> =>
  call<void>("dictation_trigger_record", { on });

/** `dictation_key_status` — Is a key of this service saved. */
export const dictationKeyStatus = (provider: PolishProvider): Promise<ApiKeyStatus> =>
  call<ApiKeyStatus>("dictation_key_status", { provider });

/** `dictation_key_set` — Save the key (DPAPI). */
export const dictationKeySet = (provider: PolishProvider, key: string): Promise<ApiKeyStatus> =>
  call<ApiKeyStatus>("dictation_key_set", { provider, key });

/** `dictation_key_clear` — Delete the key. */
export const dictationKeyClear = (provider: PolishProvider): Promise<void> =>
  call<void>("dictation_key_clear", { provider });

/** `dictation_key_test` — Check the key with its service (`invalid: key`, `failed: network`, …). */
export const dictationKeyTest = (provider: PolishProvider): Promise<void> =>
  call<void>("dictation_key_test", { provider });

/** `dictation_polish_test` — Run the polish step on a sample. */
export const dictationPolishTest = (text: string): Promise<string> =>
  call<string>("dictation_polish_test", { text });

// ── transcribing files ──────────────────────────────────────────────────────

/** `transcribe_pick` — Native dialog for audio and video; the files go into the queue. */
export const transcribePick = (): Promise<void> =>
  call<void>("transcribe_pick");

/** `transcribe_drop` — macOS: files were dropped on the page; the native side knows which. */
export const transcribeDrop = (): Promise<void> =>
  call<void>("transcribe_drop");

/** `transcribe_list` — Every file of this run of the app. */
export const transcribeList = (): Promise<Transcript[]> =>
  call<Transcript[]>("transcribe_list");

/** `transcribe_retry` — Once more from the beginning. */
export const transcribeRetry = (id: number): Promise<void> =>
  call<void>("transcribe_retry", { id });

/** `transcribe_remove` — Forget a file; one at work stops. */
export const transcribeRemove = (id: number): Promise<void> =>
  call<void>("transcribe_remove", { id });

// ── MCP for AI agents ───────────────────────────────────────────────────────

/** `mcp_status` — Look at the agents on this computer, and connect what has to be connected. */
export const mcpStatus = (): Promise<McpStatus> =>
  call<McpStatus>("mcp_status");

/** `mcp_connect` — Put Liqlip back into the settings of an agent it was taken out of. */
export const mcpConnect = (agent: McpAgent): Promise<McpStatus> =>
  call<McpStatus>("mcp_connect", { agent });

// ── the tray menu of Windows ────────────────────────────────────────

/** `tray_state` — What the menu shows now. */
export const trayState = (): Promise<TrayMenu> => call<TrayMenu>("tray_state");

/** `tray_show` — The menu is drawn: show its window. */
export const trayShow = (): Promise<void> => call<void>("tray_show");

/** `tray_action` — One item by its id (`src/windows/tray/items.ts`); the new state. */
export const trayAction = (id: string): Promise<TrayMenu> => call<TrayMenu>("tray_action", { id });

/** `tray_close` — Hide the menu. */
export const trayClose = (): Promise<void> => call<void>("tray_close");
