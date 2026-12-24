// Settings sections (SPEC §4), in sidebar order and in three clusters: the app itself, what it
// does, and the reference pages. `key` is what `settings:navigate` / `settings_open(section)` and
// `?section=` use; keys of merged sections keep working through `ALIASES`.
import type { IconName } from "$lib/icons";
import type { TranslationKey } from "$lib/i18n/en";

export const SECTION_CLUSTERS = [
  [{ key: "general", icon: "sliders" }],
  [
    { key: "clipboard", icon: "clipboard" },
    { key: "history", icon: "clock" },
    { key: "snippets", icon: "document" },
    { key: "screenshot", icon: "camera" },
    { key: "dictation", icon: "mic" },
  ],
  [
    { key: "hotkeys", icon: "keyboard" },
    { key: "about", icon: "info" },
  ],
] as const satisfies readonly (readonly { key: string; icon: IconName }[])[];

export type SectionKey = (typeof SECTION_CLUSTERS)[number][number]["key"];

export const SECTION_KEYS: readonly SectionKey[] = SECTION_CLUSTERS.flatMap((c) => c.map((s) => s.key));

/** `settings:navigate { section: "onboarding" }` (first launch) shows the onboarding. */
export const ONBOARDING = "onboarding";

/** Where a place in the settings is. `label` — the title of the row or group to bring into view. */
export interface Target {
  section: SectionKey;
  /** Page of the Dictation section. */
  tab?: "main" | "models" | "text" | "claude";
  /** The folded part it sits in (`ui/Fold`). */
  fold?: string;
  label?: TranslationKey;
  /** Shown instead when `label` is not on the page (it depends on another setting). */
  near?: TranslationKey;
}

/** Sections up to v1.1: the shelf, the tray and old links still ask for them. */
export const ALIASES: Readonly<Record<string, Target>> = {
  picker: { section: "clipboard" },
  storage: { section: "history" },
  privacy: { section: "history", label: "settings.history.what" },
  ocr: { section: "screenshot", label: "settings.ocr.group" },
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
