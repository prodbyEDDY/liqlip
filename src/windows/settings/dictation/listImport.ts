// Puts an imported or pasted list into the settings and says what happened, with "Undo".
import { t } from "$lib/i18n/index.svelte";
import { settings } from "../settings.svelte";
import { toasts } from "../ui.svelte";
import { saveList } from "./dict.svelte";
import { importReplacements, importVocabulary, type ListKind } from "./lists";

export function importText(kind: ListKind, text: string, n: (v: number) => string): void {
  const d = settings.value!.dictation;
  const before = d[kind].map((x) => (typeof x === "string" ? x : { ...x }));
  const r = kind === "vocabulary" ? importVocabulary(d.vocabulary, text) : importReplacements(d.replacements, text);
  if (r.added + r.updated === 0) {
    const message = r.otherKind
      ? t(kind === "vocabulary" ? "settings.dict.list.isReplacements" : "settings.dict.list.isVocabulary")
      : t(r.skipped === 0 && before.length > 0 ? "settings.dict.list.nothing" : "settings.dict.list.empty");
    toasts.show({ message, icon: "warning", duration: 6000 });
    return;
  }
  saveList(kind, r.list);
  const parts = [
    r.added > 0 && t("settings.dict.list.added", { added: n(r.added) }),
    r.updated > 0 && t("settings.dict.list.updated", { updated: n(r.updated) }),
    r.skipped > 0 && t("settings.dict.list.skipped", { skipped: n(r.skipped) }),
  ];
  toasts.show({
    message: parts.filter(Boolean).join(" "),
    icon: "check",
    duration: 8000,
    action: { label: t("common.undo"), run: () => saveList(kind, before) },
  });
}
