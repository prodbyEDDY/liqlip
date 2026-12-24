// Drawing (ARCHITECTURE §18.6). `drawDoc` paints the annotation objects in array order (the
// array is kept in layer order: hide → spotlight → marker → shapes/lines/pen/text/pictures →
// counters); the SAME function draws the screen and the export, so the export is the preview by
// construction. `drawChrome` paints hover outlines, the selection and handles on a separate
// light canvas. Nothing here runs in a loop: the component calls it when state changes.
import { contrastInk, layoutText, paintText, textShape, type MeasureText } from "./textLayout";
import { counterNumbers, MARKER_ALPHA, MARKER_SCALE, strokePx, TEXT_FONT, TEXT_WEIGHT, type EdDoc, type EdObject, type Pt, type Rect } from "./doc";
import { applyEffect, blurRadius, effectMargin, pixelRect, type EffectMode } from "./effects";
import { arrowGeometry, arrowOutline, arrowRounding, tracePath } from "./geometry";
import { counterRadius, cropHandles, HANDLE_R, handlesOf, lineWidth, shapeBox, type HitEnv } from "./hit";
import type { View } from "./view";

type Ctx = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
export type Source = ImageBitmap | HTMLCanvasElement | OffscreenCanvas | HTMLImageElement;

// ── caches ───────────────────────────────────────────────────────────────────

/** Effect tiles by (rect, mode, size, unit): computed once from the source pixels. Bounded by
 *  total area (a drag makes a new tile per move; 16 Mpx ≈ 64 MB at most), oldest out first. */
export class EffectCache {
  private map = new Map<string, OffscreenCanvas>();
  private area = 0;
  constructor(private budget = 16_000_000) {}

  get(base: Source, r: Rect, mode: EffectMode, size: 1 | 2 | 3 | 4 | 5, unit: number, bw: number, bh: number): { tile: OffscreenCanvas; at: Rect } | null {
    const pr = pixelRect(r);
    const x0 = Math.max(0, pr.x),
      y0 = Math.max(0, pr.y);
    const x1 = Math.min(bw, pr.x + pr.w),
      y1 = Math.min(bh, pr.y + pr.h);
    if (x1 <= x0 || y1 <= y0) return null;
    const at = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    const key = `${mode}|${size}|${unit}|${at.x},${at.y},${at.w},${at.h}`;
    let tile = this.map.get(key);
    if (!tile) {
      const m = effectMargin(mode, size, unit);
      const gx = Math.max(0, at.x - m),
        gy = Math.max(0, at.y - m);
      const gw = Math.min(bw, at.x + at.w + m) - gx,
        gh = Math.min(bh, at.y + at.h + m) - gy;
      const grab = new OffscreenCanvas(gw, gh);
      const gctx = grab.getContext("2d", { willReadFrequently: true })!;
      gctx.drawImage(base, -gx, -gy);
      const px = gctx.getImageData(0, 0, gw, gh);
      const out = applyEffect(mode, px, { x: at.x - gx, y: at.y - gy, w: at.w, h: at.h }, size, unit);
      tile = new OffscreenCanvas(at.w, at.h);
      tile.getContext("2d")!.putImageData(new ImageData(out as Uint8ClampedArray<ArrayBuffer>, at.w, at.h), 0, 0);
      this.area += at.w * at.h;
      while (this.area > this.budget && this.map.size) {
        const [k, old] = this.map.entries().next().value!;
        this.map.delete(k);
        this.area -= old.width * old.height;
      }
      this.map.set(key, tile);
    }
    return { tile, at };
  }

  private tones = new Map<string, boolean>();
  /** Is the source dark on average inside `r`? (the marker: light over dark, dark over light) */
  dark(base: Source, r: Rect, bw: number, bh: number): boolean {
    const x = Math.max(0, Math.floor(r.x)),
      y = Math.max(0, Math.floor(r.y));
    const w = Math.min(bw, Math.ceil(r.x + r.w)) - x,
      h = Math.min(bh, Math.ceil(r.y + r.h)) - y;
    if (w <= 0 || h <= 0) return false;
    const key = `${x},${y},${w},${h}`;
    let tone = this.tones.get(key);
    if (tone === undefined) {
      const N = 8;
      const c = new OffscreenCanvas(N, N).getContext("2d", { willReadFrequently: true })!;
      c.drawImage(base, x, y, w, h, 0, 0, N, N);
      const d = c.getImageData(0, 0, N, N).data;
      let sum = 0,
        n = 0;
      for (let i = 0; i < d.length; i += 4) {
        if (!d[i + 3]) continue;
        sum += 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
        n++;
      }
      tone = n > 0 && sum / n < DARK_LUMA;
      if (this.tones.size > 400) this.tones.clear();
      this.tones.set(key, tone);
    }
    return tone;
  }

  clear(): void {
    this.map.clear();
    this.tones.clear();
    this.area = 0;
  }
}
/** Mean luma (0…255) under which the picture counts as dark. */
const DARK_LUMA = 96;

/** Decoded pictures of `image` objects (data URLs). */
export class ImageCache {
  private map = new Map<string, ImageBitmap | "loading" | "error">();
  private waiters = new Map<string, Promise<void>>();
  constructor(private onReady: () => void = () => {}) {}

  get(src: string): ImageBitmap | null {
    const v = this.map.get(src);
    if (v === undefined) void this.load(src);
    return v instanceof ImageBitmap ? v : null;
  }

  load(src: string): Promise<void> {
    const w = this.waiters.get(src);
    if (w) return w;
    this.map.set(src, "loading");
    const p = (async () => {
      try {
        const img = new Image();
        img.src = src;
        await img.decode();
        this.map.set(src, await createImageBitmap(img));
      } catch {
        this.map.set(src, "error");
      }
      this.onReady();
    })();
    this.waiters.set(src, p);
    return p;
  }

  /** Wait until every picture of `doc` is decoded (the export needs them all). */
  async ready(doc: EdDoc): Promise<void> {
    await Promise.all(doc.objects.filter((o) => o.kind === "image").map((o) => this.load((o as { src: string }).src)));
  }
}

export interface RenderEnv {
  measure: MeasureText;
  base: Source;
  effects: EffectCache;
  images: ImageCache;
  /** the text being typed is drawn by the text field, not the canvas */
  skip: string | null;
  /** the area the spotlight dims (the whole picture, or the overlay's frame) */
  area: Rect;
  /** screen only: objects a live gesture is reshaping — a blur is previewed with the canvas
   *  filter (the exact one costs 100+ ms per move on a big area); the export never passes it */
  live?: ReadonlySet<string> | null;
}

/** σ of the canvas filter matching `blur()` (three box passes of radius round(r / 2)). */
export function blurSigma(size: 1 | 2 | 3 | 4 | 5, unit: number): number {
  const rad = Math.max(1, Math.round(blurRadius(size, unit) / 2));
  return Math.sqrt((3 * ((2 * rad + 1) ** 2 - 1)) / 12);
}

/** Live preview of a blur plate: the source around it, blurred by the GPU canvas filter. */
function blurPreview(ctx: Ctx, o: Extract<EdObject, { kind: "redact" }>, doc: EdDoc, base: Source): void {
  const sigma = blurSigma(o.size, doc.unit);
  const m = Math.ceil(sigma * 3);
  const pr = pixelRect(o.r);
  const gx = Math.max(0, pr.x - m),
    gy = Math.max(0, pr.y - m);
  const gw = Math.min(doc.w, pr.x + pr.w + m) - gx,
    gh = Math.min(doc.h, pr.y + pr.h + m) - gy;
  if (gw < 1 || gh < 1) return;
  const tile = new OffscreenCanvas(gw, gh);
  const t = tile.getContext("2d")!;
  t.filter = `blur(${sigma}px)`;
  t.drawImage(base, gx, gy, gw, gh, 0, 0, gw, gh);
  ctx.beginPath();
  ctx.rect(pr.x, pr.y, pr.w, pr.h);
  ctx.clip();
  ctx.drawImage(tile, gx, gy);
}

/** A canvas 2D `measureText`-backed text measure (Inter weight 600). */
export function makeMeasure(): MeasureText {
  const c = new OffscreenCanvas(1, 1).getContext("2d")!;
  let last = "";
  return (text, size, font) => {
    const f = `${TEXT_WEIGHT} ${size}px ${font}`;
    if (f !== last) {
      c.font = f;
      last = f;
    }
    return c.measureText(text).width;
  };
}

// ── documents ────────────────────────────────────────────────────────────────

// Every annotation carries its own contrast (SPEC §9.3): a thin edge — white, dark around light
// colours — and a soft shadow. Red on a red picture still reads; on plain white the edge vanishes
// and only a breath of shadow is left. One edge for all tools, so a shot looks like one hand.

/** The edge's ink for an object of `hex`. */
export function edgeInk(hex: string): string {
  const v = parseInt(hex.slice(1), 16);
  const luma = (0.2126 * ((v >> 16) & 255) + 0.7152 * ((v >> 8) & 255) + 0.0722 * (v & 255)) / 255;
  return luma > 0.75 ? "rgba(17, 17, 17, 0.62)" : "rgba(255, 255, 255, 0.92)";
}

/** The edge's width around a stroke of `w` source px. */
export function edgeWidth(w: number, unit: number): number {
  return Math.min(2, Math.max(1, 0.75 + (w / unit) * 0.12)) * unit;
}

/** The shadow under the edge, in canvas px (canvas shadows ignore the transform). */
export const LIFT = { color: "rgba(0, 0, 0, 0.3)", blur: 4, y: 1 } as const;
function lift(ctx: Ctx, unit: number): void {
  const k = (ctx.getTransform().a || 1) * unit;
  ctx.shadowColor = LIFT.color;
  ctx.shadowBlur = LIFT.blur * k;
  ctx.shadowOffsetY = LIFT.y * k;
}

/** Stroke the current path `w` wide in `color`, over its contrast edge; `fill` — fill it too. */
function ink(ctx: Ctx, color: string, w: number, unit: number, edge: number, fill = false): void {
  ctx.save();
  lift(ctx, unit);
  ctx.strokeStyle = edgeInk(color);
  ctx.lineWidth = w + edge * 2;
  ctx.stroke();
  ctx.restore();
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  if (fill) ctx.fill();
  if (w > 0) {
    ctx.lineWidth = w;
    ctx.stroke();
  }
}

/** How far a smoothed stroke may leave its points, for a stroke `w` wide. */
export const strokeDev = (w: number, unit: number): number => Math.max(w * 0.3, unit);

function roundedRect(ctx: Ctx, r: Rect, rad: number): void {
  const k = Math.max(0, Math.min(rad, r.w / 2, r.h / 2));
  ctx.roundRect(r.x, r.y, r.w, r.h, k);
}

/** A text plate's corner radius and the contrast edge around letters, for a font of `size` px. */
export const BADGE_RADIUS = 0.35;
export function textEdge(size: number, unit: number): number {
  return Math.min(3 * unit, Math.max(unit, size * 0.06));
}

/** Rounded-rectangle radius: a little more than the stroke, never more than half a side. */
export function cornerRadius(size: 1 | 2 | 3 | 4 | 5, unit: number): number {
  return strokePx(size, unit) * 1.5 + 3 * unit;
}

/** Corners of a rectangular spotlight, logical px. */
const SPOT_RADIUS = 8;

function drawSpotlights(ctx: Ctx, spots: readonly Extract<EdObject, { kind: "spotlight" }>[], area: Rect, unit: number): void {
  if (!spots.length) return;
  ctx.save();
  // clip = area minus each hole, intersected → area minus the UNION of the holes
  for (const s of spots) {
    ctx.beginPath();
    ctx.rect(area.x, area.y, area.w, area.h);
    if (s.shape === "ellipse") ctx.ellipse(s.r.x + s.r.w / 2, s.r.y + s.r.h / 2, s.r.w / 2, s.r.h / 2, 0, 0, Math.PI * 2);
    else roundedRect(ctx, s.r, SPOT_RADIUS * unit);
    ctx.clip("evenodd");
  }
  ctx.fillStyle = "rgba(0, 0, 0, 0.55)";
  ctx.fillRect(area.x, area.y, area.w, area.h);
  ctx.restore();
}

function drawObject(ctx: Ctx, o: EdObject, doc: EdDoc, env: RenderEnv, numbers: Map<string, number>): void {
  const unit = doc.unit;
  ctx.save();
  switch (o.kind) {
    case "redact": {
      if (o.mode === "solid") {
        ctx.fillStyle = o.color;
        // whole pixels: a fractional edge would let a fringe of what is hidden through
        const r = pixelRect(o.r);
        ctx.fillRect(r.x, r.y, r.w, r.h);
      } else if (o.mode === "blur" && env.live?.has(o.id)) {
        blurPreview(ctx, o, doc, env.base);
      } else {
        const fx = env.effects.get(env.base, o.r, o.mode, o.size, unit, doc.w, doc.h);
        if (fx) {
          ctx.imageSmoothingEnabled = o.mode !== "pixelate";
          ctx.drawImage(fx.tile, fx.at.x, fx.at.y);
        }
      }
      break;
    }
    case "marker": {
      const w = strokePx(o.size, unit) * MARKER_SCALE;
      const [x, y] = o.points[0];
      // a highlighter darkens paper; over a dark window it has to add light, or nothing shows
      const dark = env.effects.dark(env.base, { x: x - w, y: y - w, w: w * 2, h: w * 2 }, doc.w, doc.h);
      ctx.globalCompositeOperation = dark ? "screen" : "multiply";
      ctx.globalAlpha = MARKER_ALPHA;
      ctx.strokeStyle = o.color;
      ctx.lineWidth = w;
      ctx.lineCap = "butt";
      ctx.lineJoin = "round";
      ctx.beginPath();
      tracePath(ctx, o.points, strokeDev(w / MARKER_SCALE, unit));
      ctx.stroke();
      break;
    }
    case "pen":
    case "line": {
      const w = strokePx(o.size, unit);
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.beginPath();
      if (o.kind !== "line") tracePath(ctx, o.points, strokeDev(w, unit));
      else {
        ctx.moveTo(o.a[0], o.a[1]);
        ctx.lineTo(o.b[0], o.b[1]);
      }
      ink(ctx, o.color, w, unit, edgeWidth(w, unit));
      break;
    }
    case "arrow": {
      const w = strokePx(o.size, unit);
      const outline = arrowOutline(arrowGeometry(o.a, o.b, o.bend, w), o.style === "double");
      if (!outline) break;
      ctx.lineJoin = "round";
      ctx.beginPath();
      outline.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
      ctx.closePath();
      ink(ctx, o.color, arrowRounding(w), unit, edgeWidth(w, unit), true);
      break;
    }
    case "rect":
    case "ellipse": {
      const w = strokePx(o.size, unit);
      ctx.beginPath();
      if (o.kind === "ellipse") ctx.ellipse(o.r.x + o.r.w / 2, o.r.y + o.r.h / 2, o.r.w / 2, o.r.h / 2, 0, 0, Math.PI * 2);
      else if (o.round) roundedRect(ctx, o.r, cornerRadius(o.size, unit));
      else ctx.rect(o.r.x, o.r.y, o.r.w, o.r.h);
      ctx.lineJoin = o.kind === "rect" && !o.round ? "miter" : "round";
      ink(ctx, o.color, o.fill ? 0 : w, unit, edgeWidth(w, unit), o.fill);
      break;
    }
    case "text": {
      if (o.id === env.skip) break;
      const s = textShape(o, unit, env.measure);
      if (o.style === "badge") {
        ctx.beginPath();
        roundedRect(ctx, { x: s.x0, y: s.y0, w: s.x1 - s.x0, h: s.y1 - s.y0 }, s.fontSize * BADGE_RADIUS);
        ctx.lineJoin = "round";
        ink(ctx, o.color, 0, unit, textEdge(s.fontSize, unit), true);
        paintText(ctx, s, contrastInk(o.color), env.measure, TEXT_WEIGHT);
      } else {
        ctx.save();
        lift(ctx, unit);
        ctx.strokeStyle = edgeInk(o.color);
        ctx.lineWidth = textEdge(s.fontSize, unit) * 2;
        ctx.lineJoin = "round";
        paintText(ctx, s, null, env.measure, TEXT_WEIGHT);
        ctx.restore();
        paintText(ctx, s, o.color, env.measure, TEXT_WEIGHT);
      }
      break;
    }
    case "counter": {
      const r = counterRadius(o.size, unit);
      ctx.beginPath();
      ctx.arc(o.at[0], o.at[1], r, 0, Math.PI * 2);
      ink(ctx, o.color, 0, unit, edgeWidth(r / 3, unit), true);
      const n = String(numbers.get(o.id) ?? 1);
      ctx.fillStyle = contrastInk(o.color);
      ctx.font = `700 ${r * (n.length > 2 ? 0.8 : n.length > 1 ? 0.95 : 1.1)}px ${TEXT_FONT}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "alphabetic";
      const m = ctx.measureText(n);
      // optical centre: the ink box of the digits, not the em box
      const dy = (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2;
      ctx.fillText(n, o.at[0], o.at[1] + dy);
      break;
    }
    case "image": {
      const bmp = env.images.get(o.src);
      if (bmp) ctx.drawImage(bmp, o.r.x, o.r.y, o.r.w, o.r.h);
      break;
    }
    case "spotlight":
      break;
  }
  ctx.restore();
}

/** Index where the spotlights' common dimming is painted: the first object above the "hide" layer. */
const dimAt = (objects: readonly EdObject[]): number => objects.findIndex((o) => o.kind !== "redact");

/** Paint the objects `from…to` of `doc` (all by default; source px under the current transform). */
export function drawDoc(ctx: Ctx, doc: EdDoc, env: RenderEnv, from = 0, to = doc.objects.length): void {
  const numbers = counterNumbers(doc.objects);
  const dim = dimAt(doc.objects);
  for (let i = from; i < to; i++) {
    if (i === dim) {
      drawSpotlights(
        ctx,
        doc.objects.filter((x): x is Extract<EdObject, { kind: "spotlight" }> => x.kind === "spotlight"),
        env.area,
        doc.unit,
      );
    }
    drawObject(ctx, doc.objects[i], doc, env, numbers);
  }
}

/**
 * How many objects at the bottom of the stack a live gesture can't change — they (and the
 * picture under them) are painted once and reused while the gesture runs. A live spotlight
 * changes the common dimming, which lies under everything but the "hide" plates.
 */
export function stillCount(objects: readonly EdObject[], live: ReadonlySet<string>): number {
  const i = objects.findIndex((o) => live.has(o.id));
  if (i < 0) return objects.length;
  return objects.some((o) => o.kind === "spotlight" && live.has(o.id)) ? Math.min(i, dimAt(objects)) : i;
}

// ── chrome (separate canvas) ─────────────────────────────────────────────────

/** Trace an object's own shape (for hover/selection outlines), grown by `g` source px. */
function traceShape(ctx: Ctx, o: EdObject, env: HitEnv, g = 0): void {
  const ell = (r: Rect) => ctx.ellipse(r.x + r.w / 2, r.y + r.h / 2, Math.max(0, r.w / 2 + g), Math.max(0, r.h / 2 + g), 0, 0, Math.PI * 2);
  const box = (r: Rect) => ctx.rect(r.x - g, r.y - g, r.w + g * 2, r.h + g * 2);
  switch (o.kind) {
    case "arrow":
      arrowOutline(arrowGeometry(o.a, o.b, o.bend, strokePx(o.size, env.unit)), o.style === "double")?.forEach((p, i) => (i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
      ctx.closePath();
      break;
    case "line":
      ctx.moveTo(o.a[0], o.a[1]);
      ctx.lineTo(o.b[0], o.b[1]);
      break;
    case "pen":
    case "marker":
      tracePath(ctx, o.points, strokeDev(strokePx(o.size, env.unit), env.unit));
      break;
    case "ellipse":
      ell(o.r);
      break;
    case "spotlight":
      if (o.shape === "ellipse") ell(o.r);
      else box(o.r);
      break;
    case "counter": {
      const r = counterRadius(o.size, env.unit) + g;
      ctx.moveTo(o.at[0] + r, o.at[1]);
      ctx.arc(o.at[0], o.at[1], r, 0, Math.PI * 2);
      break;
    }
    default:
      box(shapeBox(o, env));
  }
}

/**
 * Outline the object's shape in screen px: a light halo + a dark line, readable on any picture.
 * Strokes (pen, marker, lines, arrows) get the halo around the stroke itself — no rectangle.
 */
function outline(ctx: Ctx, o: EdObject, env: HitEnv, strong: boolean): void {
  const z = env.scale;
  // an arrow's outline is its whole body: only the rounding of its corners is stroked
  const w = o.kind === "arrow" ? arrowRounding(lineWidth(o, env.unit)) : lineWidth(o, env.unit);
  const isStroke = o.kind === "pen" || o.kind === "marker" || o.kind === "line" || o.kind === "arrow";
  ctx.save();
  ctx.lineCap = o.kind === "marker" ? "butt" : "round";
  ctx.lineJoin = "round";
  ctx.beginPath();
  // boxes: the outline runs just OUTSIDE the stroke, so the object's own colour stays visible
  traceShape(ctx, o, env, isStroke ? 0 : w / 2 + 2.5 / z);
  if (isStroke) {
    // a ring hugging the stroke: wide light pass, then cut the stroke's own width out of it
    ctx.strokeStyle = strong ? "rgba(255,255,255,0.95)" : "rgba(255,255,255,0.8)";
    ctx.lineWidth = w + 9 / z;
    ctx.stroke();
    ctx.strokeStyle = strong ? "rgba(17,17,17,0.92)" : "rgba(17,17,17,0.6)";
    ctx.lineWidth = w + (strong ? 5 : 4) / z;
    ctx.stroke();
    ctx.globalCompositeOperation = "destination-out";
    ctx.lineWidth = w + 1 / z;
    ctx.stroke();
    if (o.kind === "arrow") ctx.fill();
  } else {
    ctx.strokeStyle = "rgba(255,255,255,0.95)";
    ctx.lineWidth = 3 / z;
    ctx.stroke();
    ctx.strokeStyle = strong ? "rgba(17,17,17,0.95)" : "rgba(17,17,17,0.65)";
    ctx.lineWidth = 1.25 / z;
    if (!strong) ctx.setLineDash([4 / z, 3 / z]);
    ctx.stroke();
  }
  ctx.restore();
}

function handle(ctx: Ctx, p: Pt, z: number, round = true): void {
  ctx.beginPath();
  if (round) ctx.arc(p[0], p[1], HANDLE_R / z, 0, Math.PI * 2);
  else ctx.rect(p[0] - HANDLE_R / z, p[1] - HANDLE_R / z, (HANDLE_R * 2) / z, (HANDLE_R * 2) / z);
  ctx.fillStyle = "#ffffff";
  ctx.shadowColor = "rgba(0,0,0,0.35)";
  ctx.shadowBlur = 3;
  ctx.fill();
  ctx.shadowColor = "transparent";
  ctx.strokeStyle = "rgba(17,17,17,0.9)";
  ctx.lineWidth = 1.25 / z;
  ctx.stroke();
}

export interface ChromeState {
  objects: readonly EdObject[];
  sel: readonly string[];
  hover: string | null;
  /** marquee rectangle (source px) */
  marquee: Rect | null;
  /** pending crop (window): dims the outside, 8 handles */
  crop: Rect | null;
  /** picture size (crop dimming) */
  size: { w: number; h: number };
  /** the text being typed: no chrome for it */
  editing: string | null;
}

/** Hover outline, selection outlines + handles, marquee, crop frame (source px under the transform). */
export function drawChrome(ctx: Ctx, st: ChromeState, env: HitEnv): void {
  const z = env.scale;
  if (st.crop) {
    const c = st.crop;
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, st.size.w, st.size.h);
    ctx.rect(c.x, c.y, c.w, c.h);
    ctx.fillStyle = "rgba(0,0,0,0.5)";
    ctx.fill("evenodd");
    ctx.strokeStyle = "rgba(255,255,255,0.95)";
    ctx.lineWidth = 1.5 / z;
    ctx.strokeRect(c.x, c.y, c.w, c.h);
    // rule-of-thirds guides
    ctx.strokeStyle = "rgba(255,255,255,0.35)";
    ctx.lineWidth = 1 / z;
    ctx.beginPath();
    for (const f of [1 / 3, 2 / 3]) {
      ctx.moveTo(c.x + c.w * f, c.y);
      ctx.lineTo(c.x + c.w * f, c.y + c.h);
      ctx.moveTo(c.x, c.y + c.h * f);
      ctx.lineTo(c.x + c.w, c.y + c.h * f);
    }
    ctx.stroke();
    ctx.restore();
    for (const h of cropHandles(c, z)) handle(ctx, h.pt, z, false);
    return;
  }
  const byId = new Map(st.objects.map((o) => [o.id, o]));
  if (st.hover && !st.sel.includes(st.hover) && st.hover !== st.editing) {
    const o = byId.get(st.hover);
    if (o) outline(ctx, o, env, false);
  }
  for (const id of st.sel) {
    const o = byId.get(id);
    if (o && id !== st.editing) outline(ctx, o, env, true);
  }
  if (st.sel.length === 1) {
    const o = byId.get(st.sel[0]);
    // the arrow's bend handle is a square: it reads as "shape", not "end"
    if (o && o.id !== st.editing) for (const h of handlesOf(o, env)) handle(ctx, h.pt, z, h.id !== "mid");
  }
  if (st.marquee) {
    const m = st.marquee;
    ctx.save();
    ctx.fillStyle = "rgba(128,128,128,0.12)";
    ctx.fillRect(m.x, m.y, m.w, m.h);
    ctx.strokeStyle = "rgba(255,255,255,0.9)";
    ctx.lineWidth = 2.5 / z;
    ctx.strokeRect(m.x, m.y, m.w, m.h);
    ctx.strokeStyle = "rgba(17,17,17,0.85)";
    ctx.lineWidth = 1 / z;
    ctx.setLineDash([4 / z, 3 / z]);
    ctx.strokeRect(m.x, m.y, m.w, m.h);
    ctx.restore();
  }
}

/** Set a canvas transform so source px draw at `view` on a canvas with `dpr` device px per CSS px. */
export function setView(ctx: Ctx, v: View, dpr: number): void {
  ctx.setTransform(v.z * dpr, 0, 0, v.z * dpr, v.tx * dpr, v.ty * dpr);
}

/** Text box layout for the text field (same layout as the canvas). */
export function textFieldLayout(o: Extract<EdObject, { kind: "text" }>, unit: number, measure: MeasureText) {
  const s = textShape(o, unit, measure);
  return { shape: s, layout: layoutText(s, measure) };
}

