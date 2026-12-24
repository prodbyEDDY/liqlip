// Text typed in the wrong keyboard layout: "ghbdtn" ↔ "привет" (the keys of the US and the
// Russian layout, SPEC §3.4). The shelf offers the other reading when a search found nothing.
// Pure — node-tested (tests/pickerLayoutSwap).
const EN = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.~QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>/?@#$^&|";
const RU = "ёйцукенгшщзхъфывапролджэячсмитьбюЁЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ.,\"№;:?/";

const map = (from: string, to: string) => new Map([...from].map((c, i) => [c, to[i]]));
const EN_RU = map(EN, RU);
const RU_EN = map(RU, EN);

/** `text` as the same key presses in the other layout, or `null` when there is no other
 *  reading: no letters, or letters of both alphabets (then the layout was switched on purpose). */
export function swapLayout(text: string): string | null {
  const latin = /[a-z]/i.test(text);
  const cyrillic = /[а-яё]/i.test(text);
  if (latin === cyrillic) return null;
  const m = latin ? EN_RU : RU_EN;
  return [...text].map((c) => m.get(c) ?? c).join("");
}
