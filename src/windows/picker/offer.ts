// The filter offered for a plain word ("telegram"), in words: on "Nothing found" (the button) and in
// the hint row (what Enter does there).
import { t, type TranslationKey } from "$lib/i18n/index.svelte";
import type { IconName } from "$lib/icons";
import type { Suggestion } from "./query";

export function offerLabel(f: Suggestion): string {
  if (f.key === "app") return t("picker.v12.offer.app", { app: f.label ?? f.value });
  const value = f.label ?? t((f.key === "type" ? `common.kind.${f.value}` : `picker.suggest.${f.key}.${f.value}`) as TranslationKey);
  return `${t(`picker.suggest.key.${f.key}` as TranslationKey)}: ${value}`;
}

const ICON: Record<Suggestion["key"], IconName> = { app: "appWindow", type: "sliders", in: "folder", is: "heart", date: "clock" };
export const offerIcon = (f: Suggestion): IconName => ICON[f.key];
