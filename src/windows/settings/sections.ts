// Settings sections (SPEC §4), in sidebar order: "All settings" first, then the app itself, the
// clipboard, the tools, about. Pages are named after what a person came to change. A page that
// belongs to another one (`parent`) is a tab in the title capsule beside it. `key` is what
// `settings:navigate` / `settings_open(section)` and `?section=` use; older keys keep working
// through `ALIASES`.
import type { IconName } from "$lib/icons";
import type { TranslationKey } from "$lib/i18n/en";

export type SectionKey =
  | "home"
  | "general"
  | "hotkeys"
  | "window"
  | "history"
  | "privacy"
  | "folders"
  | "snippets"
  | "screenshot"
  | "dictation"
  | "models"
  | "rules"
  | "claude"
  | "transcribe"
  | "mcp"
  | "about";

export interface SectionItem {
  key: SectionKey;
  icon: IconName;
  parent?: SectionKey;
  /** The short name on its tab. */
  tab?: TranslationKey;
}

export const SECTIONS: readonly SectionItem[] = [
  { key: "home", icon: "grid" },
  { key: "general", icon: "sliders" },
  { key: "hotkeys", icon: "keyboard" },
  { key: "window", icon: "appWindow" },
  { key: "history", icon: "clock" },
  { key: "privacy", icon: "shield" },
  { key: "folders", icon: "folder" },
  { key: "snippets", icon: "document" },
  { key: "screenshot", icon: "camera" },
  { key: "dictation", icon: "mic" },
  { key: "models", icon: "cpu", parent: "dictation" },
  { key: "rules", icon: "text", parent: "dictation", tab: "settings.tab.rules" },
  { key: "claude", icon: "sparkles", parent: "dictation", tab: "settings.tab.claude" },
  { key: "transcribe", icon: "video" },
  { key: "mcp", icon: "puzzle" },
  { key: "about", icon: "info" },
];

export const SECTION_KEYS: readonly SectionKey[] = SECTIONS.map((s) => s.key);
export const parentOf = (key: SectionKey): SectionKey | null => SECTIONS.find((s) => s.key === key)?.parent ?? null;

/** The tabs of a page: itself and what belongs to it. Empty — it stands alone. */
export function tabsOf(key: SectionKey): readonly SectionItem[] {
  const top = parentOf(key) ?? key;
  const all = SECTIONS.filter((s) => s.key === top || s.parent === top);
  return all.length > 1 ? all : [];
}

/** The cards of "All settings", the most wanted ones first. */
export const CARDS: readonly SectionKey[] = ["dictation", "screenshot", "window", "history", "privacy", "hotkeys", "models", "rules", "claude", "transcribe", "mcp", "folders", "snippets", "general", "about"];

/** Pages whose subject needs a sentence before the first row. */
export const LEADS: Partial<Record<SectionKey, TranslationKey>> = {
  privacy: "settings.about.local",
  folders: "settings.picker.folders.desc",
  transcribe: "settings.transcribe.lead",
  mcp: "settings.mcp.lead",
};

/** `settings:navigate { section: "onboarding" }` (first launch) shows the onboarding. */
export const ONBOARDING = "onboarding";

/** Where a place in the settings is. `label` — the title of the row or group to bring into view. */
export interface Target {
  section: SectionKey;
  /** The folded part it sits in (`ui/Fold`). */
  fold?: string;
  label?: TranslationKey;
  /** Shown instead when `label` is not on the page (it depends on another setting). */
  near?: TranslationKey;
}

/** Keys of earlier versions: the shelf, the tray and old links still ask for them. */
export const ALIASES: Readonly<Record<string, Target>> = {
  clipboard: { section: "window" },
  picker: { section: "window" },
  storage: { section: "history" },
  ocr: { section: "history", label: "settings.ocr.group" },
  import: { section: "general", label: "settings.general.data" },
};

/** `?section=` / `settings:navigate` → a place, or `null` for an unknown key. */
export function resolveTarget(raw: string | null | undefined): Target | null {
  const k = raw?.trim().toLowerCase();
  if (!k) return null;
  return SECTION_KEYS.find((s) => s === k) ? { section: k as SectionKey } : (Object.hasOwn(ALIASES, k) ? ALIASES[k] : null);
}

export function sectionTitleKey(key: SectionKey): TranslationKey {
  return `settings.section.${key}`;
}
