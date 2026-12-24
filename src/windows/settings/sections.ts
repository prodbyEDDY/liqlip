// Settings sections (SPEC §4), in sidebar order. Pages are named after what a person came to
// change and stand in captioned clusters: the app itself, the clipboard, the tools, about. A page
// that belongs to another one (`parent`) is a visible second-level item, never a tab. `key` is what
// `settings:navigate` / `settings_open(section)` and `?section=` use; older keys keep working
// through `ALIASES`.
import type { IconName } from "$lib/icons";
import type { TranslationKey } from "$lib/i18n/en";

export type SectionKey =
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
  | "about";

export interface SectionItem {
  key: SectionKey;
  icon?: IconName;
  parent?: SectionKey;
}

export const SECTION_CLUSTERS: readonly { title?: TranslationKey; items: readonly SectionItem[] }[] = [
  {
    items: [
      { key: "general", icon: "sliders" },
      { key: "hotkeys", icon: "keyboard" },
    ],
  },
  {
    title: "settings.cluster.clipboard",
    items: [
      { key: "window", icon: "appWindow" },
      { key: "history", icon: "clock" },
      { key: "privacy", icon: "shield" },
      { key: "folders", icon: "folder" },
      { key: "snippets", icon: "document" },
    ],
  },
  {
    title: "settings.cluster.tools",
    items: [
      { key: "screenshot", icon: "camera" },
      { key: "dictation", icon: "mic" },
      { key: "models", parent: "dictation" },
      { key: "rules", parent: "dictation" },
      { key: "claude", parent: "dictation" },
      { key: "transcribe", icon: "video" },
    ],
  },
  { items: [{ key: "about", icon: "info" }] },
];

const ITEMS = SECTION_CLUSTERS.flatMap((c) => c.items);
export const SECTION_KEYS: readonly SectionKey[] = ITEMS.map((s) => s.key);
export const parentOf = (key: SectionKey): SectionKey | null => ITEMS.find((s) => s.key === key)?.parent ?? null;

/** Pages whose subject needs a sentence before the first row. */
export const LEADS: Partial<Record<SectionKey, TranslationKey>> = {
  privacy: "settings.about.local",
  folders: "settings.picker.folders.desc",
  transcribe: "settings.transcribe.lead",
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
