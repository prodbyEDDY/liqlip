// Pure logic of Settings → Dictation (no Svelte, no IPC) — covered by
// tests/dictationSettings.test.mjs. Components turn the returned i18n keys into text.
import type { TranslationKey } from "$lib/i18n/en";
import type { DictationErrorCode, DictationTrigger, HotkeySettings, PolishPreset, PolishProvider, Replacement, SttModel, SttModelState } from "$lib/ipc/types";
import { ALL_HOTKEY_ACTIONS, type HotkeyAction } from "../logic";
import { globalKeycap, isMac } from "$lib/platform";

// ── errors ───────────────────────────────────────────────────────────────────

/** `"failed: no_mic"` → `{ code: "failed", detail: "no_mic" }` (ARCHITECTURE §9.6). */
export function splitError(e: unknown): { code: string; detail: string } {
  const raw = typeof e === "string" ? e : e instanceof Error ? e.message : String(e ?? "");
  const m = raw.match(/^\s*([a-z_]+)\s*(?::\s*(.*))?$/s);
  return m ? { code: m[1], detail: (m[2] ?? "").trim() } : { code: "", detail: raw.trim() };
}

const DICT_ERRORS: readonly DictationErrorCode[] = [
  "no_model", "model_loading", "model_failed", "no_mic", "mic_denied", "mic_lost", "too_short", "no_speech", "insert_failed", "elevated", "failed",
  "no_selection", "too_long", "bad_key", "edit_failed",
];

/** The dictation error inside a rejected command: the code or its detail, else `failed`. */
export function dictErrorCode(e: unknown): DictationErrorCode {
  const { code, detail } = splitError(e);
  const word = detail.split(/[\s:]/, 1)[0];
  return DICT_ERRORS.find((c) => c === word) ?? DICT_ERRORS.find((c) => c === code) ?? "failed";
}

export function modelErrorKey(error: string | null): TranslationKey {
  switch (error) {
    case "disk_full":
    case "network":
    case "checksum":
    case "io":
      return `settings.dict.model.error.${error}`;
    default:
      return error?.startsWith("http_") ? "settings.dict.model.error.http" : "settings.dict.model.error.other";
  }
}

/** Why the key check or a test of the clean-up failed (codes: `polish/api.rs`). */
export function polishErrorKey(e: unknown): TranslationKey {
  const { code, detail } = splitError(e);
  if (/time_?out/.test(detail)) return "settings.dict.claude.error.timeout";
  if (/network|offline/.test(detail)) return "settings.dict.claude.error.network";
  if (code === "invalid" && /key/.test(detail)) return "settings.dict.claude.error.key";
  if (/forbidden/.test(detail)) return "settings.dict.claude.error.forbidden";
  if (/credits/.test(detail)) return "settings.dict.claude.error.credits";
  return "settings.dict.claude.error.other";
}

// ── models ───────────────────────────────────────────────────────────────────

export type ModelSort = "recommended" | "accuracy" | "speed" | "size" | "name";
export const MODEL_SORTS: readonly ModelSort[] = ["recommended", "accuracy", "speed", "size", "name"];

export interface ModelFilter {
  text: string;
  /** ISO 639-1 or `""` (any) */
  language: string;
  /** Only models that write while the person speaks. */
  streaming: boolean;
}

/** Anything on disk or on its way there (a paused download must be findable). */
export const onDisk = (s: SttModelState): boolean => s !== "none";

/** Every word of the search has to be in the name, family, notes, or a language (code or name). */
export function filterModels(models: readonly SttModel[], f: ModelFilter, langName: (code: string) => string): SttModel[] {
  const words = f.text.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  return models.filter((m) => {
    if (f.language && !m.languages.includes(f.language)) return false;
    if (f.streaming && !m.streaming) return false;
    if (words.length === 0) return true;
    const hay = [m.name, m.family, m.noteEn, m.noteRu, ...m.languages, ...m.languages.map(langName)].join(" ").toLocaleLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** Ties keep a fixed order, so cards never jump while something downloads. `language`: the
 *  user's own; "recommended" puts the models that know it before the other ones. */
export function sortModels(models: readonly SttModel[], sort: ModelSort, language = ""): SttModel[] {
  const own = (m: SttModel) => Number(m.languages.includes(language));
  const byName = (a: SttModel, b: SttModel) => a.name.localeCompare(b.name, "en", { numeric: true });
  const order: Record<ModelSort, (a: SttModel, b: SttModel) => number> = {
    recommended: (a, b) => Number(b.recommended) - Number(a.recommended) || own(b) - own(a) || b.accuracy + b.speed - (a.accuracy + a.speed),
    accuracy: (a, b) => b.accuracy - a.accuracy || b.speed - a.speed,
    speed: (a, b) => b.speed - a.speed || b.accuracy - a.accuracy,
    size: (a, b) => a.sizeBytes - b.sizeBytes,
    name: () => 0,
  };
  return [...models].sort((a, b) => order[sort](a, b) || byName(a, b));
}

/** What is known about this computer without asking anybody. */
export interface Machine {
  /** A video card the engine can use (`SttEngineStatus.gpuName`). */
  gpu: boolean;
  /** `navigator.hardwareConcurrency` */
  cores: number;
}

/** An old or small computer: nothing but a few processor threads to work with. */
export const isWeak = (pc: Machine): boolean => !pc.gpu && pc.cores <= 4;

export type AdviceRole = "best" | "light" | "wide";
export interface Advice {
  role: AdviceRole;
  model: SttModel;
}

/**
 * Up to three models to choose from, each for its own reason, instead of a list of 84:
 * `best` — for this language on this computer (a model already on disk wins: nothing to
 * download), `light` — the smallest that still writes properly, `wide` — for many languages.
 */
export function adviseModels(models: readonly SttModel[], language: string, pc: Machine, stateOf: (id: string) => SttModelState): Advice[] {
  const knows = models.filter((m) => m.languages.includes(language));
  const known = knows.length > 0 ? knows : [...models];
  const chosen = (list: SttModel[]) => (list.some((m) => m.recommended) ? list.filter((m) => m.recommended) : list);
  const weak = isWeak(pc);
  const score = (m: SttModel) =>
    (stateOf(m.id) === "ready" ? 100 : 0) +
    (m.languages[0] === language ? 3 : 0) +
    (m.punctuation ? 2 : 0) +
    m.accuracy * 2 +
    m.speed * (weak ? 2 : 1) -
    (weak ? m.sizeBytes / 2 ** 28 : 0);
  const first = (list: SttModel[], order: (a: SttModel, b: SttModel) => number): SttModel | undefined =>
    [...list].sort((a, b) => order(a, b) || a.name.localeCompare(b.name, "en", { numeric: true }))[0];

  const ready = known.filter((m) => stateOf(m.id) === "ready");
  const best = first([...new Set([...chosen(known), ...ready])], (a, b) => score(b) - score(a));
  if (!best) return [];
  const out: Advice[] = [{ role: "best", model: best }];
  const light = first(
    chosen(known.filter((m) => m !== best && m.punctuation && m.accuracy >= 3 && m.sizeBytes < best.sizeBytes / 2)),
    (a, b) => a.sizeBytes - b.sizeBytes,
  );
  if (light) out.push({ role: "light", model: light });
  const wide = first(
    chosen(models.filter((m) => m !== best && m !== light && m.languageCount >= 20)),
    (a, b) => b.accuracy - a.accuracy || b.speed - a.speed || b.languageCount - a.languageCount,
  );
  if (wide && best.languageCount < 20) out.push({ role: "wide", model: wide });
  return out;
}

/** The one model of the first run: the light one that shows words at once, if it knows the
 *  language; a model that is here already needs no download, and other languages get the best. */
export function starterModel(models: readonly SttModel[], language: string, pc: Machine, stateOf: (id: string) => SttModelState): Advice[] {
  const best = adviseModels(models, language, pc, stateOf).slice(0, 1);
  const light = models.find((m) => m.id === "tinyasr-en-ru-uk" && m.languages.includes(language));
  return light && best[0] && stateOf(best[0].model.id) !== "ready" ? [{ role: "light", model: light }] : best;
}

/** Languages of the filter: the interface ones first, then by how many models know them. */
export function catalogLanguages(models: readonly SttModel[]): string[] {
  const count = new Map<string, number>();
  for (const m of models) for (const l of m.languages) count.set(l, (count.get(l) ?? 0) + 1);
  const first = (l: string) => (l === "ru" ? 2 : l === "en" ? 1 : 0);
  return [...count.keys()].sort((a, b) => first(b) - first(a) || count.get(b)! - count.get(a)! || a.localeCompare(b));
}

/** `{ names: ["русский", "английский"], more: 23 }`; the user's language leads the list. */
export function languageSummary(m: Pick<SttModel, "languages" | "languageCount">, own: string, max = 2): { codes: string[]; more: number } {
  const codes = m.languages.includes(own) ? [own, ...m.languages.filter((l) => l !== own)] : [...m.languages];
  const shown = codes.slice(0, max);
  return { codes: shown, more: Math.max(0, Math.max(m.languageCount, codes.length) - shown.length) };
}

/** Disk use of what Liqlip itself downloaded (models of Liquid Tools are not ours). */
export function diskUse(models: readonly SttModel[], stateOf: (id: string) => SttModelState, receivedOf: (id: string) => number): { bytes: number; count: number } {
  let bytes = 0;
  let count = 0;
  for (const m of models) {
    if (m.reused) continue;
    const s = stateOf(m.id);
    if (s === "ready") {
      bytes += m.sizeBytes;
      count++;
    } else if (s !== "none") bytes += receivedOf(m.id);
  }
  return { bytes, count };
}

export type TimeLeft = { key: "settings.dict.eta.seconds" | "settings.dict.eta.minutes" | "settings.dict.eta.hours"; n: number };

/** Rounded so it does not flicker: 5 s steps, then minutes, then hours. */
export function timeLeft(receivedBytes: number, sizeBytes: number, bytesPerSec: number): TimeLeft | null {
  if (!(bytesPerSec > 0) || receivedBytes >= sizeBytes) return null;
  const sec = (sizeBytes - receivedBytes) / bytesPerSec;
  if (sec <= 57) return { key: "settings.dict.eta.seconds", n: Math.max(5, Math.ceil(sec / 5) * 5) };
  if (sec < 3570) return { key: "settings.dict.eta.minutes", n: Math.max(1, Math.round(sec / 60)) };
  return { key: "settings.dict.eta.hours", n: Math.max(1, Math.round(sec / 3600)) };
}

export function percent(received: number, size: number): number {
  return size > 0 ? Math.min(100, Math.max(0, Math.floor((received / size) * 100))) : 0;
}

// ── triggers ─────────────────────────────────────────────────────────────────

export const TRIGGERS_MAX = 8;
/** One-click triggers; the mouse and F13 ones cannot be typed on most keyboards. */
export const QUICK_TRIGGERS: readonly string[] = ["RAlt", isMac ? "RWin" : "RCtrl", "Mouse4", "Mouse5", "F13"];

const NAMED = new Set(["LCtrl", "RCtrl", "LAlt", "RAlt", "LShift", "RShift", "LWin", "RWin", "Mouse4", "Mouse5", "MouseMiddle"]);

export type TriggerPart = { key: TranslationKey } | { text: string };

/** "Ctrl + RAlt" → what to print on the keycaps (sided keys and mouse buttons have names). */
export function triggerParts(input: string): TriggerPart[] {
  return input
    .split(" + ")
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => (NAMED.has(p) ? { key: `settings.dict.key.${p}` as TranslationKey } : { text: globalKeycap(p) }));
}

export type TriggerIssue = { kind: "duplicate" } | { kind: "other" } | { kind: "hotkey"; action: HotkeyAction } | { kind: "typing" } | { kind: "limit" };

const MODIFIER = /^([LR]?(Ctrl|Alt|Shift|Win)|Super)$/;
const STANDALONE = /^(F([1-9]|1[0-9]|2[0-4])|Pause|ScrollLock|PrtSc|Insert|CapsLock|NumLock|Mouse(4|5|Middle))$/;

/** Checks before `settings_set`: already here · in the other list of keys · a Liqlip shortcut · a plain typing key. */
export function triggerIssue(input: string, current: readonly DictationTrigger[], hotkeys: HotkeySettings, other: readonly DictationTrigger[] = []): TriggerIssue | null {
  const v = input.trim();
  if (current.some((x) => x.input.toLowerCase() === v.toLowerCase())) return { kind: "duplicate" };
  if (other.some((x) => x.input.toLowerCase() === v.toLowerCase())) return { kind: "other" };
  if (current.length >= TRIGGERS_MAX) return { kind: "limit" };
  const action = ALL_HOTKEY_ACTIONS.find((a) => (hotkeys[a] ?? "").trim().toLowerCase() === v.toLowerCase());
  if (action) return { kind: "hotkey", action };
  const parts = v.split(" + ");
  const key = parts[parts.length - 1];
  const strong = parts.slice(0, -1).some((p) => MODIFIER.test(p) && !/Shift$/.test(p));
  if (!strong && !STANDALONE.test(key) && !(MODIFIER.test(key) && key !== "Super")) return { kind: "typing" };
  return null;
}

/** Styles of the clean-up, in the order they are offered. */
export const PRESETS: readonly PolishPreset[] = ["code", "clean", "message", "formal", "notes", "translate", "custom"];

// ── replacements and vocabulary (limits mirror settings.rs::validate_dictation) ──

export const REPLACE_FROM_MAX = 200;
export const REPLACE_TO_MAX = 2000;
export const WORD_MAX = 100;
export const LIST_MAX = 1000;
const CONTROL = /[\u0000-\u001f\u007f-\u009f]/;

export type ReplacementIssue = "empty" | "tooLong" | "exists" | "limit";

/** `index` — the row being edited (`-1` for a new one). */
export function replacementIssue(from: string, to: string, list: readonly Replacement[], index = -1): ReplacementIssue | null {
  const v = from.trim();
  if (!v || CONTROL.test(v)) return "empty";
  if ([...v].length > REPLACE_FROM_MAX || [...to].length > REPLACE_TO_MAX) return "tooLong";
  const lower = v.toLocaleLowerCase();
  if (list.some((r, i) => i !== index && r.from.trim().toLocaleLowerCase() === lower)) return "exists";
  if (index < 0 && list.length >= LIST_MAX) return "limit";
  return null;
}

/** Adds typed or pasted terms (one per line, or separated by `,` / `;`): trimmed, without
 *  repeats; `skipped` counts the ones that are too long or do not fit any more. */
export function addWords(list: readonly string[], input: string): { words: string[]; added: number; skipped: number } {
  const words = [...list];
  const seen = new Set(words.map((w) => w.toLocaleLowerCase()));
  let skipped = 0;
  for (const raw of input.split(/[\n\r,;]+/)) {
    const w = raw.replace(/\s+/g, " ").trim();
    if (!w || seen.has(w.toLocaleLowerCase())) continue;
    if ([...w].length > WORD_MAX || CONTROL.test(w) || words.length >= LIST_MAX) {
      skipped++;
      continue;
    }
    seen.add(w.toLocaleLowerCase());
    words.push(w);
  }
  return { words, added: words.length - list.length, skipped };
}

// ── clean-up through an AI service ───────────────────────────────────────────

export interface Service {
  /** in the list */
  name: string;
  /** who gets the text and issues the key */
  company: string;
  /** the name of `provider.rs::default_model` */
  model: string;
  keysUrl: string;
  /** how its keys begin */
  keyStart: string;
  /** what else to know before the text goes there */
  note: TranslationKey | null;
}

/** In the order of the list. Addresses, models and errors live in `polish/provider.rs`. */
export const SERVICES: Record<PolishProvider, Service> = {
  anthropic: { name: "Claude", company: "Anthropic", model: "Claude Haiku 5.5", keysUrl: "console.anthropic.com/settings/keys", keyStart: "sk-ant-", note: null },
  openai: { name: "OpenAI", company: "OpenAI", model: "GPT-6 Luna", keysUrl: "platform.openai.com/api-keys", keyStart: "sk-", note: null },
  gemini: { name: "Gemini", company: "Google", model: "Gemini 3.5 Flash-Lite", keysUrl: "aistudio.google.com/apikey", keyStart: "AQ", note: "settings.dict.claude.note.gemini" },
  deepseek: { name: "DeepSeek", company: "DeepSeek", model: "DeepSeek Flash", keysUrl: "platform.deepseek.com/api_keys", keyStart: "sk-", note: "settings.dict.claude.note.deepseek" },
  openrouter: { name: "OpenRouter", company: "OpenRouter", model: "Gemini 3.5 Flash-Lite", keysUrl: "openrouter.ai/settings/keys", keyStart: "sk-or-", note: "settings.dict.claude.note.openrouter" },
};

export const PROMPT_MAX = 4000;
/** Something that can be a key at all; the service has the last word (`dictation_key_test`). */
export function keyLooksValid(key: string): boolean {
  const k = key.trim();
  return k.length >= 20 && !/\s/.test(k);
}
