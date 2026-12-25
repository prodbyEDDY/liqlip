// A transcript as text: to read, to copy, to save, as subtitles. Pure (tests/transcribeText.test.mjs).
import type { TranscriptSegment } from "$lib/ipc/types";

/** 65000 → "1:05", an hour and more → "1:01:05". */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const [h, m, sec] = [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(sec)}` : `${m}:${two(sec)}`;
}

/** A pause this long begins a paragraph… */
const PAUSE_MS = 1500;
/** …and so does the end of a sentence in one that is long already. */
const LONG = 600;
const ENDS = /[.!?…。！？]["»”)]*$/u;
/** Written without spaces between words. */
const TIGHT = /[\u3040-\u30ff\u3400-\u9fff\uff00-\uffef。、]$/u;

/** The pieces joined into paragraphs, each with the time it begins. */
export function paragraphs(segments: readonly TranscriptSegment[]): { startMs: number; text: string }[] {
  const out: { startMs: number; text: string }[] = [];
  let end = 0;
  for (const s of segments) {
    const last = out.at(-1);
    const fresh = !last || (ENDS.test(last.text) && (s.startMs - end >= PAUSE_MS || last.text.length >= LONG));
    if (fresh) out.push({ startMs: s.startMs, text: s.text });
    else last.text += (TIGHT.test(last.text) ? "" : " ") + s.text;
    end = s.endMs;
  }
  return out;
}

export function plainText(segments: readonly TranscriptSegment[], times: boolean): string {
  return times
    ? segments.map((s) => `[${clock(s.startMs)}] ${s.text}`).join("\n")
    : paragraphs(segments).map((p) => p.text).join("\n\n");
}

/** Two lines of 42 characters: what fits under a picture and can be read in time. */
const LINE = 42;
const CUE = LINE * 2;

/** The best place to break `text` at or before `max`: a sentence, a comma, a space, anywhere. */
function breakAt(text: string, max: number): number {
  if (text.length <= max) return text.length;
  for (const mark of [/[.!?…。！？]["»”)]*\s?/gu, /[,;:，、]\s?/gu, /\s/gu]) {
    let best = 0;
    for (const m of text.slice(0, max + 1).matchAll(mark)) {
      const at = m.index + m[0].length;
      if (at <= max + 1 && at >= max / 3) best = at;
    }
    if (best > 0) return best;
  }
  // Never between the halves of one character.
  return /[\ud800-\udbff]/.test(text[max - 1]) ? max - 1 : max;
}

function pieces(text: string, max: number): string[] {
  const out: string[] = [];
  for (let rest = text.replace(/\s+/gu, " ").trim(); rest; ) {
    const at = breakAt(rest, max);
    out.push(rest.slice(0, at).trim());
    rest = rest.slice(at).trim();
  }
  return out;
}

function stamp(ms: number): string {
  const n = Math.max(0, Math.round(ms));
  const two = (x: number) => String(x).padStart(2, "0");
  return `${two(Math.floor(n / 3_600_000))}:${two(Math.floor(n / 60_000) % 60)}:${two(Math.floor(n / 1000) % 60)},${String(n % 1000).padStart(3, "0")}`;
}

/** SubRip. The time inside a piece of speech is shared out by the length of the text. */
export function subtitles(segments: readonly TranscriptSegment[]): string {
  const cues: string[] = [];
  for (const s of segments) {
    const parts = pieces(s.text, CUE);
    const total = parts.reduce((n, p) => n + p.length, 0);
    let from = s.startMs;
    for (const p of parts) {
      const to = from + ((s.endMs - s.startMs) * p.length) / total;
      const first = p.length > LINE ? breakAt(p, Math.max(LINE, Math.ceil(p.length / 2))) : p.length;
      const lines = [p.slice(0, first).trim(), p.slice(first).trim()].filter(Boolean).join("\n");
      cues.push(`${cues.length + 1}\n${stamp(from)} --> ${stamp(to)}\n${lines}\n`);
      from = to;
    }
  }
  return cues.join("\n");
}

/** "Лекция 3.mp4" → "Лекция 3": the name of the text next to it. */
export function baseName(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
}
