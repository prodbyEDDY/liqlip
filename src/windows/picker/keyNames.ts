// Key names as they are printed on a Windows keyboard: the key map and the menu model write
// chords short ("⇧ ↵"), people read "Shift Enter" — at 11 px an arrow glyph says nothing.
import { t } from "$lib/i18n/index.svelte";
import { keycap } from "$lib/platform";

export function keyLabel(chord: string): string {
  const label = chord
    .split(" ")
    .map((k) => (k === "⇧" ? "Shift" : k === "↵" ? "Enter" : k === "Space" ? t("picker.v12.keys.space") : k))
    .join(" ");
  return keycap(label);
}
