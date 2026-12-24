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

/** Where else a search that found nothing here finds something. */
export const elsewhereLabel = (e: { where: "all" } | { where: "snippets"; n: number }): string =>
  e.where === "all" ? t("picker.noResults.allTypes") : t("picker.use.inSnippets", { n: e.n });

const ICON: Record<Suggestion["key"], IconName> = { app: "appWindow", type: "sliders", in: "folder", is: "heart", date: "clock" };
export const offerIcon = (f: Suggestion): IconName => (f.key === "is" ? isIcon(f.value) : ICON[f.key]);
export const isIcon = (flag: string): IconName => (flag === "fav" ? "heart" : flag === "frequent" ? "chart" : "document");
