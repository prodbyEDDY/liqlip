// Everything the tray menu can ask for. The ids are those of `src-tauri/src/tray.rs`, where a test
// checks both ways: each one is known there, and nothing of the system menu is missing here.
import type { TranslationKey } from "$lib/i18n/en";

/** `n` fills the {n} of the text. */
export interface Item {
  id: string;
  text: TranslationKey;
  n?: number;
}

export const SHOT: Item = { id: "shot:region", text: "tray.shot" };
export const SCREEN: Item = { id: "shot:screen", text: "tray.screen" };
export const TEXT: Item = { id: "shot:text", text: "tray.text" };
export const HISTORY: Item = { id: "clipboard", text: "tray.history" };
export const SETTINGS: Item = { id: "settings", text: "tray.settings" };
export const QUIT: Item = { id: "quit", text: "tray.quit" };
export const DICTATE: Item = { id: "dictation", text: "tray.dictate" };
export const RESUME: Item = { id: "resume", text: "tray.resume" };
export const SKIP: Item = { id: "ignore_next", text: "tray.skip" };
export const STACK: Item = { id: "stack", text: "tray.stack" };
/** Starts a screen recording, or stops the one that runs. */
export const RECORD: Item = { id: "shot:record", text: "tray.record" };
export const LAST: Item = { id: "dictation_last", text: "tray.last" };

export const SHOTS: readonly Item[] = [
  { id: "shot:window", text: "tray.window" },
  { id: "shot:repeat", text: "tray.repeat" },
];

export const DELAYS: readonly Item[] = [
  { id: "shot:delay:3", text: "tray.sec", n: 3 },
  { id: "shot:delay:5", text: "tray.sec", n: 5 },
  { id: "shot:delay:10", text: "tray.sec", n: 10 },
];

export const PAUSES: readonly Item[] = [
  { id: "pause:5", text: "tray.min", n: 5 },
  { id: "pause:30", text: "tray.min", n: 30 },
  { id: "pause:60", text: "tray.hour" },
  { id: "pause:until", text: "tray.until" },
];

export const DELETES: readonly Item[] = [
  { id: "delete:5", text: "tray.min", n: 5 },
  { id: "delete:15", text: "tray.min", n: 15 },
  { id: "delete:30", text: "tray.min", n: 30 },
  { id: "delete:60", text: "tray.hour" },
  { id: "delete:1440", text: "tray.day" },
];
