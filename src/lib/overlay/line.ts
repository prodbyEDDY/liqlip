// The live line in the DOM: one span per word. A new word appears in place, whole, out of a slight
// blur; a word that was read is never animated again; a word the recogniser took back fades where
// it stood. Layout is read only when the text changes, never per frame.
import { bezier, blurred, clamp, type Ms } from "./motion";
import { headOf, isRtl, joins, match, nextCut, oneLine, wordsOf } from "./words";

const WORD_MS = 180;
/** The rest of a word that was heard to its end, a word instead of another. */
const FIX_MS = 165;
const GONE_MS = 90;
const BLUR = 2;
const appear = bezier(0.2, 0.75, 0.25, 1);

interface Fade {
  el: HTMLElement;
  start: Ms;
  ms: number;
  out: boolean;
}

export class Line {
  /** Layout width, px. */
  width = 0;
  rtl = false;
  private full = "";
  private cut = 0;
  private words: { text: string; el: HTMLElement }[] = [];
  private fades: Fade[] = [];

  constructor(
    private el: HTMLElement,
    private still: boolean,
  ) {}

  get empty(): boolean {
    return this.full === "";
  }

  clear(): void {
    this.el.replaceChildren();
    [this.full, this.cut, this.width, this.words, this.fades] = ["", 0, 0, [], []];
  }

  /** Show a new hypothesis. Returns how far the words that stayed have moved from the start of the
   *  line (the caller scrolls by as much, so they do not move on screen); null = none stayed. */
  set(raw: string, now: Ms): number | null {
    const text = oneLine(raw);
    if (text === this.full) return 0;
    this.full = text;
    const cut = nextCut(this.cut, text);
    const dropped = cut > this.cut;
    this.cut = cut;
    if (text !== "" && isRtl(text) !== this.rtl) {
      this.rtl = !this.rtl;
      this.el.dir = this.rtl ? "rtl" : "ltr";
    }

    const old = this.words;
    const next = wordsOf(text.slice(cut));
    const from = match(old.map((w) => w.text), next);
    const kept = new Set(from);
    const anchor = from.findLast((i) => i >= 0);
    const before = anchor === undefined ? 0 : this.offset(old[anchor].el);
    const firstKept = from.find((i) => i >= 0) ?? old.length;

    // Read every place first, then write.
    const leaving = old.map((w, i) => (kept.has(i) || (dropped && i < firstKept) ? null : this.offset(w.el)));
    old.forEach((w, i) => {
      if (kept.has(i)) return;
      const at = leaving[i];
      if (at === null) w.el.remove();
      else this.fadeOut(w.el, at, now);
    });
    const fixing = leaving.some((at) => at !== null);
    this.words = next.map((word, j) => {
      const known = from[j] >= 0 ? old[from[j]] : null;
      if (known) {
        if (known.text !== word) this.rewrite(known.el, known.text, word, now);
        return { text: word, el: known.el };
      }
      const el = document.createElement("span");
      el.textContent = word;
      this.fadeIn(el, now, fixing ? FIX_MS : WORD_MS);
      return { text: word, el };
    });
    let place: ChildNode | null = this.el.firstChild;
    for (const { el } of this.words) {
      if (place === el) place = el.nextSibling;
      else this.el.insertBefore(el, place);
    }

    this.width = this.el.getBoundingClientRect().width;
    return anchor === undefined ? null : this.offset(old[anchor].el) - before;
  }

  /** The line was scrolled by `px` at once: what is leaving stays where it was seen. */
  shiftLeaving(px: number): void {
    if (px === 0) return;
    for (const f of this.fades) {
      if (f.out) f.el.style.insetInlineStart = `${parseFloat(f.el.style.insetInlineStart) + px}px`;
    }
  }

  /** Bring the beginning back before the rewind; returns the width it added. */
  restoreHead(): number {
    if (this.cut === 0) return 0;
    const el = document.createElement("span");
    el.textContent = headOf(this.full, this.cut);
    this.el.prepend(el);
    this.cut = 0;
    const width = this.el.getBoundingClientRect().width;
    const added = width - this.width;
    this.width = width;
    return added;
  }

  /** Draw the words that are appearing or leaving. False = nothing moves. */
  frame(now: Ms): boolean {
    this.fades = this.fades.filter((f) => {
      const t = clamp((now - f.start) / f.ms);
      if (t < 1) {
        const a = f.out ? 1 - t : appear(t);
        f.el.style.opacity = a.toFixed(3);
        if (!this.still) f.el.style.filter = blurred((1 - a) * BLUR);
        return true;
      }
      if (f.out) f.el.remove();
      else {
        f.el.removeAttribute("style");
        // The end of a grown word becomes part of it again.
        const word = f.el.parentElement;
        if (word && word !== this.el) word.textContent = word.textContent;
      }
      return false;
    });
    return this.fades.length > 0;
  }

  /** Distance from the start of the line (its right end in a right-to-left text). */
  private offset(el: HTMLElement): number {
    const line = this.el.getBoundingClientRect();
    const box = el.getBoundingClientRect();
    return this.rtl ? line.right - box.right : box.left - line.left;
  }

  private fadeIn(el: HTMLElement, now: Ms, ms: number): void {
    el.style.opacity = "0";
    el.style.willChange = "opacity, filter";
    this.fades.push({ el, start: now, ms, out: false });
  }

  private fadeOut(el: HTMLElement, at: number, now: Ms): void {
    this.fades = this.fades.filter((f) => f.el !== el);
    el.style.cssText = `position:absolute;top:0;inset-inline-start:${at}px;will-change:opacity,filter`;
    this.fades.push({ el, start: now, ms: GONE_MS, out: true });
  }

  private rewrite(el: HTMLElement, was: string, word: string, now: Ms): void {
    this.fades = this.fades.filter((f) => f.el.parentElement !== el);
    const stem = was.trimEnd();
    // Only letters are worth it: a comma or a space just appears.
    const grown = word.startsWith(stem) && /[\p{L}\p{N}]/u.test(word.slice(stem.length)) && !joins(word);
    el.textContent = grown ? stem : word;
    if (!grown) return;
    const end = document.createElement("span");
    end.textContent = word.slice(stem.length);
    el.append(end);
    this.fadeIn(end, now, FIX_MS);
  }
}
