// i18n runtime (ported from Liquid Tools `i18n/index.svelte.ts`). The locale follows
// `Settings.general.language` (backend-authoritative, broadcast via `settings:changed`);
// "system" resolves to the Windows UI language as the webview reports it
// (`navigator.language`). A localStorage mirror paints the first frame correctly.
//
// Each language dictionary (`en.ts` ~96 KB, `ru.ts` ~133 KB) is loaded as a separate chunk so
// every window parses only its active locale; top-level await ensures the initial dictionary
// is ready synchronously before any component mounts (zero flash of raw keys).
import type { TranslationKey } from "./en";
import { interpolate, type Vars } from "./format";
import type { Language } from "$lib/ipc/types";
import { isMac } from "$lib/platform";

export type { TranslationKey };
export type Locale = "en" | "ru";
export const LOCALES: Locale[] = ["en", "ru"];

type Dictionary = Record<TranslationKey, string>;

const STORAGE_KEY = "liqlip.locale";
const loaded = new Map<Locale, Dictionary>();

async function loadLocale(loc: Locale): Promise<Dictionary> {
  const hit = loaded.get(loc);
  if (hit) return hit;
  const common: Dictionary = loc === "ru" ? (await import("./ru")).ru : (await import("./en")).en;
  const d = isMac ? (await import("./mac")).forMac(loc, common) : common;
  loaded.set(loc, d);
  return d;
}

function systemLocale(): Locale {
  if (typeof navigator !== "undefined") {
    const lang = navigator.language?.toLowerCase() ?? "";
    if (lang.startsWith("ru")) return "ru";
  }
  return "en";
}

/** Resolve the setting to a concrete locale. */
export function resolveLanguage(language: Language): Locale {
  return language === "system" ? systemLocale() : language;
}

function detectInitial(): Locale {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === "en" || saved === "ru") return saved;
  } catch {
    /* localStorage may be unavailable */
  }
  return systemLocale();
}

// Module-level runes: any `t(...)` read in a template re-runs when the active dictionary changes.
const initialLocale = detectInitial();
let wanted: Locale = initialLocale;
const initialDict = await loadLocale(initialLocale);
let current = $state<Locale>(initialLocale);
let dict = $state.raw<Dictionary>(initialDict);

if (typeof document !== "undefined") {
  document.documentElement.lang = initialLocale;
}

export function getLocale(): Locale {
  return current;
}

export function setLocale(next: Locale): void {
  wanted = next;
  try {
    localStorage.setItem(STORAGE_KEY, next);
  } catch {
    /* ignore */
  }
  if (typeof document !== "undefined") {
    document.documentElement.lang = next;
  }
  const hit = loaded.get(next);
  if (hit) {
    current = next;
    dict = hit;
    return;
  }
  void loadLocale(next).then((d) => {
    if (wanted === next) {
      current = next;
      dict = d;
    }
  });
}

/** Apply `Settings.general.language` (called by `initAppearance`). */
export function applyLanguage(language: Language): void {
  const next = resolveLanguage(language);
  if (next !== wanted) setLocale(next);
}

/** Translate a key for the current locale, with optional `{name}` interpolation. */
export function t(key: TranslationKey, vars?: Vars): string {
  return interpolate(dict[key] ?? key, vars);
}

/** Load a dictionary chunk on demand (cached; returns immediately if already loaded). */
export async function loadDictionary(loc: Locale): Promise<Record<TranslationKey, string>> {
  return loadLocale(loc);
}

/** Synchronously return a dictionary if already loaded (e.g. active locale). */
export function loadedDictionary(loc: Locale): Record<TranslationKey, string> | undefined {
  return loaded.get(loc);
}

/** Reactive accessor for places that need the raw locale value. */
export const locale = {
  get current(): Locale {
    return current;
  },
};
