// The live line as a list of words, and what changed between two hypotheses (pure, tested in
// tests/dictationWords.test.mjs). The view is line.ts.

/** Longest text kept in the DOM, and what stays after a cut. */
const TEXT_MAX = 400;
const TEXT_KEEP = 200;
/** How much of the beginning is brought back for the rewind (two capsules of text). */
const HEAD = 220;

/** One line: every run of white space is a space. */
export function oneLine(text: string): string {
  return text.replace(/\s+/g, " ").trimStart();
}

/** Characters that must stay with the one before them. */
const GLUED = /^(?:[\u200d\ufe00-\ufe0f\udc00-\udfff]|\p{M})/u;

/** The nearest place at or after `at` where a text may be cut. */
function safe(text: string, at: number): number {
  while (at > 0 && at < text.length && (GLUED.test(text[at]) || text[at - 1] === "\u200d")) at += 1;
  return at;
}

/** Where the shown text starts. The cut moves rarely and by a lot, never word by word. */
export function nextCut(cut: number, text: string): number {
  if (cut > text.length) return nextCut(0, text); // a revised or a new text
  if (text.length - cut <= TEXT_MAX) return cut;
  const at = text.length - TEXT_KEEP;
  const space = text.indexOf(" ", at);
  return space < 0 || space > at + 60 ? safe(text, at) : space + 1;
}

/** The beginning of the text for the rewind; `cut` characters of it are not in the DOM. The words
 *  between the two are left out: they would pass faster than anyone can see. */
export function headOf(text: string, cut: number): string {
  if (cut <= HEAD) return text.slice(0, cut);
  const space = text.lastIndexOf(" ", HEAD);
  return space > HEAD / 2 ? text.slice(0, space + 1) : text.slice(0, safe(text, HEAD));
}

/** Scripts written without spaces between words. */
const UNSPACED = /[\u0e00-\u0eff\u1780-\u17ff\u2e80-\u9fff\uf900-\ufaff\uff00-\uff9f\u{20000}-\u{3ffff}]/u;
let segmenter: Intl.Segmenter | undefined;

/** Words with the space after them; joined they are the text again. */
export function wordsOf(text: string): string[] {
  const words = text.match(/\S+ ?| /g) ?? [];
  if (!UNSPACED.test(text)) return words;
  segmenter ??= new Intl.Segmenter(undefined, { granularity: "word" });
  const out: string[] = [];
  for (const word of words) {
    if (!UNSPACED.test(word)) {
      out.push(word);
      continue;
    }
    for (const { segment, isWordLike } of segmenter.segment(word)) {
      // Punctuation and the space belong to the word before them.
      if (!isWordLike && out.length > 0 && segment.length === 1 && !/ $/.test(out[out.length - 1])) out[out.length - 1] += segment;
      else out.push(segment);
    }
  }
  return out;
}

/** The same word to a reader: a capital or a comma is not worth an animation. */
function same(a: string, b: string): boolean {
  if (a === b) return true;
  const bare = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
  const word = bare(a);
  return word !== "" && word === bare(b);
}

/** For every new word the index of the old one it continues, or -1. Always ascending. */
export function match(old: string[], next: string[]): number[] {
  const from = new Array<number>(next.length).fill(-1);
  let head = 0;
  while (head < old.length && head < next.length && same(old[head], next[head])) from[head] = head++;
  let tail = 0;
  while (tail < old.length - head && tail < next.length - head && same(old[old.length - 1 - tail], next[next.length - 1 - tail])) {
    tail += 1;
    from[next.length - tail] = old.length - tail;
  }
  // The changed middle: longest common subsequence (at most TEXT_MAX characters of words).
  const a = old.slice(head, old.length - tail);
  const b = next.slice(head, next.length - tail);
  if (a.length > 0 && b.length > 0) {
    const best = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1));
    const eq = a.map((x) => b.map((y) => same(x, y)));
    for (let i = a.length - 1; i >= 0; i--)
      for (let j = b.length - 1; j >= 0; j--) best[i][j] = eq[i][j] ? best[i + 1][j + 1] + 1 : Math.max(best[i + 1][j], best[i][j + 1]);
    for (let i = 0, j = 0; i < a.length && j < b.length; ) {
      if (eq[i][j]) from[head + j++] = head + i++;
      else if (best[i + 1][j] >= best[i][j + 1]) i += 1;
      else j += 1;
    }
  }
  // A word that was heard to its end: "при" → "привет".
  for (let j = 0; j < next.length; j++) {
    if (from[j] !== -1) continue;
    const i = j === 0 ? 0 : from[j - 1] + 1;
    if ((j > 0 && from[j - 1] === -1) || i >= old.length || from.includes(i)) continue;
    const stem = old[i].trimEnd();
    if (stem !== "" && next[j].startsWith(stem)) from[j] = i;
  }
  return from;
}

/** Right-to-left text? The first letter with a direction decides (UAX #9, P2). */
export function isRtl(text: string): boolean {
  const first = text.match(/\p{L}/u)?.[0];
  return first !== undefined && /[\p{Script=Hebrew}\p{Script=Arabic}\p{Script=Syriac}\p{Script=Thaana}\p{Script=Nko}]/u.test(first);
}

/** Letters that change their shape with their neighbours: a word of them is never split. */
export function joins(word: string): boolean {
  return /[\p{Script=Arabic}\p{Script=Syriac}\p{Script=Mongolian}\p{Script=Devanagari}\p{M}\u200d]/u.test(word);
}
