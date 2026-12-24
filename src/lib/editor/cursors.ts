// Cursors that show what the press will leave: the pencil's dot and the marker's nib in their
// real colour and thickness, the next number, the eyedropper's tip. Drawn as small SVGs with the
// same contrast edge as the annotations, so they are never lost on the picture; the system's
// crosshair is the fallback (and everything else's cursor). Pure — tests/editorCursors.test.mjs.
import { contrastInk } from "./textLayout";
import { GLYPHS } from "./glyphs/glyphs";

export type Nib =
  | { kind: "pen"; color: string; width: number }
  | { kind: "marker"; color: string; width: number }
  | { kind: "number"; color: string; radius: number; n: number }
  | { kind: "eyedropper" };

/** Chromium drops cursor pictures over 128 px (and over 32 px at the window's edge — crosshair). */
const MAX = 96;
const MIN = 5;

const px = (v: number) => Math.round(v * 10) / 10;

function picture(size: number, hot: [number, number], body: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">${body}</svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}") ${Math.round(hot[0])} ${Math.round(hot[1])}, crosshair`;
}

/** White inside a thin dark line: reads on any picture. */
const EDGE = 'stroke="#fff" stroke-width="1.5"';
const LINE = 'fill="none" stroke="#000" stroke-opacity=".45" stroke-width="3"';

/** The cursor for `nib`; sizes in CSS px of the screen. */
export function nibCursor(nib: Nib): string {
  if (nib.kind === "pen") {
    const d = Math.min(MAX, Math.max(MIN, nib.width));
    const s = Math.ceil(d) + 6;
    const c = `cx="${s / 2}" cy="${s / 2}" r="${px(d / 2)}"`;
    return picture(s, [s / 2, s / 2], `<circle ${c} ${LINE}/><circle ${c} fill="${nib.color}" ${EDGE}/>`);
  }
  if (nib.kind === "marker") {
    const h = Math.min(MAX, Math.max(MIN, nib.width));
    const s = Math.ceil(h) + 6;
    const r = `x="${s / 2 - 2.5}" y="${px((s - h) / 2)}" width="5" height="${px(h)}" rx="1.5"`;
    return picture(s, [s / 2, s / 2], `<rect ${r} ${LINE}/><rect ${r} fill="${nib.color}" ${EDGE}/>`);
  }
  if (nib.kind === "number") {
    const r = Math.min(MAX / 2, Math.max(8, nib.radius));
    const s = Math.ceil(r * 2) + 4;
    const label = String(nib.n);
    const font = px(r * (label.length > 2 ? 0.8 : label.length > 1 ? 0.95 : 1.1));
    // a preview, not the thing itself: a little transparent until it is placed
    return picture(
      s,
      [s / 2, s / 2],
      `<g opacity=".85"><circle cx="${s / 2}" cy="${s / 2}" r="${px(r)}" fill="${nib.color}" ${EDGE}/><text x="${s / 2}" y="${s / 2}" dy=".36em" text-anchor="middle" font-family="Inter Variable,Inter,Segoe UI,sans-serif" font-weight="700" font-size="${font}" fill="${contrastInk(nib.color)}">${label}</text></g>`,
    );
  }
  const g = (color: string, w: number) => `<g fill="none" stroke="${color}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round">${GLYPHS.eyedropper}</g>`;
  return picture(24, [4, 20], g("#fff", 4.5) + g("#111", 1.75));
}
