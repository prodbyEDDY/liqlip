// Geometry of the capture overlay (ARCHITECTURE §18.7; W6-D). Two coordinate spaces:
//
//   frame px — physical pixels of the monitor frame (`session.monitor`, `session.windows`,
//              `ShotCommit.rect`). Every selection and the stage-2 frame live here.
//   view px  — CSS px of the overlay window (pointer events, the chrome's layout).
//
// The factor is `frame.width / innerWidth` — never `devicePixelRatio`: the window has just been
// moved to the monitor of the cursor and the ratio the page sees can be stale (research §4,
// П-22). Pure — node-tested (tests/captureGeometry.test.mjs).
import type { Rect } from "$lib/ipc/types";

export interface Point {
  x: number;
  y: number;
}

export interface Size {
  w: number;
  h: number;
}

/** View px → frame px factors (horizontal and vertical; equal in the real window). */
export interface Scale {
  kx: number;
  ky: number;
}

export const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));

/** `frame.width / innerWidth` (and the same vertically). A zero-sized view keeps 1. */
export function viewScale(frame: Size, view: Size): Scale {
  const kx = view.w > 0 && frame.w > 0 ? frame.w / view.w : 1;
  const ky = view.h > 0 && frame.h > 0 ? frame.h / view.h : kx;
  return { kx, ky };
}

export const toFrame = (p: Point, k: Scale): Point => ({ x: p.x * k.kx, y: p.y * k.ky });
export const toView = (p: Point, k: Scale): Point => ({ x: p.x / k.kx, y: p.y / k.ky });
export const rectToView = (r: Rect, k: Scale): Rect => ({ x: r.x / k.kx, y: r.y / k.ky, w: r.w / k.kx, h: r.h / k.ky });

/**
 * The integer frame position under a view point: the pixel the cursor is on, as a grid
 * position `0…frame.w` (the right/bottom edge is reachable, so a region can end at the edge).
 */
export function framePoint(p: Point, k: Scale, frame: Size): Point {
  return { x: clamp(Math.floor(p.x * k.kx), 0, frame.w), y: clamp(Math.floor(p.y * k.ky), 0, frame.h) };
}

/** A pointer that moved at least this far (view px, either axis) is a drag, not a click. */
export const DRAG_THRESHOLD = 5;

export const isDrag = (down: Point, now: Point, threshold = DRAG_THRESHOLD): boolean =>
  Math.max(Math.abs(now.x - down.x), Math.abs(now.y - down.y)) >= threshold;

export const contains = (r: Rect, p: Point): boolean => p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h;

export const sameRect = (a: Rect | null, b: Rect | null): boolean =>
  a === b || (!!a && !!b && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h);

/** The whole frame as a rectangle. */
export const fullRect = (frame: Size): Rect => ({ x: 0, y: 0, w: frame.w, h: frame.h });

/** Round to whole frame pixels and keep inside the frame (`null` when nothing is left). */
export function snapRect(r: Rect, frame: Size): Rect | null {
  const x0 = clamp(Math.round(Math.min(r.x, r.x + r.w)), 0, frame.w);
  const y0 = clamp(Math.round(Math.min(r.y, r.y + r.h)), 0, frame.h);
  const x1 = clamp(Math.round(Math.max(r.x, r.x + r.w)), 0, frame.w);
  const y1 = clamp(Math.round(Math.max(r.y, r.y + r.h)), 0, frame.h);
  return x1 - x0 >= 1 && y1 - y0 >= 1 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null;
}

// ── drawing a region ─────────────────────────────────────────────────────────

/** Shift — a square; Alt — from the centre (SPEC §9.2). */
export interface RegionMods {
  square: boolean;
  fromCenter: boolean;
}

/**
 * The region from the anchor (where the drag started) to the cursor, inside the frame. A square
 * keeps square at the frame edges (its side is limited by the room on both axes); from the
 * centre the anchor is the middle of the region.
 */
export function regionFrom(a: Point, c: Point, mods: RegionMods, frame: Size): Rect {
  const sx = c.x - a.x < 0 ? -1 : 1;
  const sy = c.y - a.y < 0 ? -1 : 1;
  const roomX = mods.fromCenter ? Math.min(a.x, frame.w - a.x) : sx > 0 ? frame.w - a.x : a.x;
  const roomY = mods.fromCenter ? Math.min(a.y, frame.h - a.y) : sy > 0 ? frame.h - a.y : a.y;
  let dx = Math.min(Math.abs(c.x - a.x), Math.max(0, roomX));
  let dy = Math.min(Math.abs(c.y - a.y), Math.max(0, roomY));
  if (mods.square) dx = dy = Math.min(Math.max(dx, dy), Math.max(0, roomX), Math.max(0, roomY));
  if (mods.fromCenter) return { x: a.x - dx, y: a.y - dy, w: 2 * dx, h: 2 * dy };
  return { x: sx > 0 ? a.x : a.x - dx, y: sy > 0 ? a.y : a.y - dy, w: dx, h: dy };
}

/** Keep a point on the frame grid (`0…w`, `0…h`). */
export const clampPoint = (p: Point, frame: Size): Point => ({ x: clamp(p.x, 0, frame.w), y: clamp(p.y, 0, frame.h) });

// ── the stage-2 frame ────────────────────────────────────────────────────────

/** Move a rectangle, keeping it inside the frame (its size never changes). */
export function moveRect(r: Rect, dx: number, dy: number, frame: Size): Rect {
  return { x: clamp(r.x + dx, 0, Math.max(0, frame.w - r.w)), y: clamp(r.y + dy, 0, Math.max(0, frame.h - r.h)), w: r.w, h: r.h };
}

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

/** Hit priority: corners first (on a small frame the side handles overlap them). */
export const HANDLES: readonly Handle[] = ["nw", "ne", "se", "sw", "n", "e", "s", "w"];

export const HANDLE_CURSOR: Record<Handle, string> = {
  nw: "nwse-resize",
  se: "nwse-resize",
  ne: "nesw-resize",
  sw: "nesw-resize",
  n: "ns-resize",
  s: "ns-resize",
  e: "ew-resize",
  w: "ew-resize",
};

/**
 * Resize from the rectangle the drag started with: the handle's edges follow the pointer
 * delta (frame px), clamped to the frame. Dragging an edge past the opposite one flips the
 * rectangle; it never gets thinner than 1 px.
 */
export function resizeRect(start: Rect, handle: Handle, dx: number, dy: number, frame: Size): Rect {
  let x0 = start.x;
  let y0 = start.y;
  let x1 = start.x + start.w;
  let y1 = start.y + start.h;
  if (handle.includes("w")) x0 = clamp(x0 + dx, 0, frame.w);
  if (handle.includes("e")) x1 = clamp(x1 + dx, 0, frame.w);
  if (handle.includes("n")) y0 = clamp(y0 + dy, 0, frame.h);
  if (handle.includes("s")) y1 = clamp(y1 + dy, 0, frame.h);
  const [x, w] = span(x0, x1, frame.w);
  const [y, h] = span(y0, y1, frame.h);
  return { x, y, w, h };
}

/** `[start, length]` of an edge pair, at least 1 px and inside `0…max`. */
function span(a: number, b: number, max: number): [number, number] {
  const len = Math.abs(b - a);
  return len >= 1 ? [Math.min(a, b), len] : [Math.min(Math.min(a, b), max - 1), 1];
}

/** Shift — keep the proportions; Alt — from the centre (v1.2). */
export interface ResizeMods {
  ratio: boolean;
  fromCenter: boolean;
}

/**
 * {@link resizeRect} with the modifiers held. The opposite corner / edge (Alt — the centre) stays;
 * with Shift a side handle scales the other side around its middle. The result is whole pixels
 * inside the frame: at its edge the rectangle stops growing instead of losing its proportions.
 */
export function resizeWith(start: Rect, handle: Handle, dx: number, dy: number, mods: ResizeMods, frame: Size): Rect {
  if (!mods.ratio && !mods.fromCenter) return resizeRect(start, handle, dx, dy, frame);
  const axis = (at: number, len: number, max: number, dir: number, d: number) => {
    const middle = mods.fromCenter || dir === 0;
    const anchor = middle ? at + len / 2 : dir > 0 ? at : at + len;
    const to = (dir > 0 ? at + len : at) + d;
    const sign = to < anchor ? -1 : 1;
    const room = middle ? 2 * Math.min(anchor, max - anchor) : sign > 0 ? max - anchor : anchor;
    const want = dir === 0 ? len : Math.abs(to - anchor) * (middle ? 2 : 1);
    const place = (size: number): [number, number] => {
      const n = clamp(Math.round(size), 1, max);
      const from = middle ? anchor - n / 2 : sign > 0 ? anchor : anchor - n;
      return [clamp(Math.round(from), 0, max - n), n];
    };
    return { want, room, place };
  };
  const hx = handle.includes("e") ? 1 : handle.includes("w") ? -1 : 0;
  const hy = handle.includes("s") ? 1 : handle.includes("n") ? -1 : 0;
  const ax = axis(start.x, start.w, frame.w, hx, dx);
  const ay = axis(start.y, start.h, frame.h, hy, dy);
  let w = Math.min(ax.want, ax.room);
  let h = Math.min(ay.want, ay.room);
  if (mods.ratio) {
    const by = hx && hy ? Math.max(ax.want / start.w, ay.want / start.h) : hx ? ax.want / start.w : ay.want / start.h;
    const s = Math.min(by, ax.room / start.w, ay.room / start.h);
    w = start.w * s;
    h = start.h * s;
  }
  const [x, nw] = ax.place(w);
  const [y, nh] = ay.place(h);
  return { x, y, w: nw, h: nh };
}

/**
 * The frame pixel a resize is about — what the magnifier shows: the last pixel inside the edge
 * (the handle itself sits outside it); along a side handle's edge — the cursor.
 */
export function handlePixel(r: Rect, handle: Handle, cursor: Point): Point {
  const along = (c: number, at: number, len: number) => clamp(c, at, at + len - 1);
  return {
    x: handle.includes("w") ? r.x : handle.includes("e") ? r.x + r.w - 1 : along(cursor.x, r.x, r.w),
    y: handle.includes("n") ? r.y : handle.includes("s") ? r.y + r.h - 1 : along(cursor.y, r.y, r.h),
  };
}

/** Arrow key → unit direction (`KeyboardEvent.code`). */
export function arrowDelta(code: string): Point | null {
  switch (code) {
    case "ArrowLeft":
      return { x: -1, y: 0 };
    case "ArrowRight":
      return { x: 1, y: 0 };
    case "ArrowUp":
      return { x: 0, y: -1 };
    case "ArrowDown":
      return { x: 0, y: 1 };
    default:
      return null;
  }
}

/**
 * Arrows (also with `Ctrl`) move the frame, `Alt+arrows` resize it from the right/bottom edge
 * (→ / ↓ grow, ← / ↑ shrink, never below 1 px, never past the frame) — SPEC §9.2 (INT-5: not
 * `Ctrl+Alt+arrows`, which some Intel drivers take for screen rotation).
 */
export function nudgeRect(r: Rect, d: Point, step: number, mode: "move" | "resize", frame: Size): Rect {
  if (mode === "move") return moveRect(r, d.x * step, d.y * step, frame);
  return {
    x: r.x,
    y: r.y,
    w: clamp(r.w + d.x * step, 1, frame.w - r.x),
    h: clamp(r.h + d.y * step, 1, frame.h - r.y),
  };
}

/** An exact size (the size chip's fields): the top-left corner stays; without room to the right or
 *  below the rectangle steps back, never past the frame. */
export function sizeTo(r: Rect, size: Partial<Size>, frame: Size): Rect {
  const w = clamp(Math.round(size.w ?? r.w), 1, frame.w);
  const h = clamp(Math.round(size.h ?? r.h), 1, frame.h);
  return { x: clamp(r.x, 0, frame.w - w), y: clamp(r.y, 0, frame.h - h), w, h };
}

/** The proportions `ratio` (w / h) around the same middle with the same area, so going through the
 *  ratios neither grows nor shrinks the frame; what doesn't fit the monitor is scaled down. */
export function ratioTo(r: Rect, ratio: number, frame: Size): Rect {
  const area = r.w * r.h;
  const w0 = Math.min(Math.sqrt(area * ratio), frame.w, frame.h * ratio);
  const w = clamp(Math.round(w0), 1, frame.w);
  const h = clamp(Math.round(w0 / ratio), 1, frame.h);
  return moveRect({ x: Math.round(r.x + (r.w - w) / 2), y: Math.round(r.y + (r.h - h) / 2), w, h }, 0, 0, frame);
}

/** Is `r` already `ratio`, to the pixel? */
export const hasRatio = (r: Rect, ratio: number): boolean => Math.abs(r.w - r.h * ratio) < Math.max(1, ratio);

// ── frame chrome (view px) ───────────────────────────────────────────────────
// The handles are brackets hugging the frame from OUTSIDE: corners and bars, the crop language of
// every photo app — and nothing like the round handles of a selected annotation inside. They are
// grabbed by a strip around them that never reaches into the frame, so drawing at its very edge
// stays drawing (§18.7).

/** How far outside the frame edge a handle can be grabbed. */
export const REACH = 14;
/** At a monitor edge there is no outside: the strip comes this far into the frame. */
export const EDGE_REACH = 8;
/** A corner is grabbed this far along both its edges, a side — this far each way from its middle;
 *  what is left between them moves the frame. */
export const ARM = 20;
export const SIDE_ARM = 16;
/** The move band: this wide, just outside the frame edge. */
export const BAND = 10;
/** Side handles hide on a side shorter than this (the corners take it all). */
export const SIDE_HANDLE_MIN = 64;
/** The drawn bracket: the middle of its line sits this far outside the edge, this thick… */
export const BAR_OFFSET = 4;
export const BAR_WIDTH = 3;
/** …a corner's arm and half a side bar are this long. */
export const BAR_ARM = 16;
export const BAR_HALF = 12;

/** The handles a frame shows (side handles only on a long enough side). */
export function visibleHandles(r: Rect): Handle[] {
  return HANDLES.filter((h) => (h === "n" || h === "s" ? r.w >= SIDE_HANDLE_MIN : h === "e" || h === "w" ? r.h >= SIDE_HANDLE_MIN : true));
}

/** Where the outer strips of a frame run on one axis: `[from, to]` before its near edge and after
 *  its far one; pressed against the monitor, they step inside just enough to be grabbed. */
function strips(at: number, len: number, max: number): { near: [number, number]; far: [number, number] } {
  return {
    near: [Math.max(0, at - REACH), Math.max(at, EDGE_REACH)],
    far: [Math.min(at + len, max - EDGE_REACH), Math.min(max, at + len + REACH)],
  };
}

/** What grabs each handle: one strip along the edge for a side, two (an L) for a corner. */
export function handleZones(r: Rect, view: Size): { handle: Handle; box: Rect }[] {
  const x = strips(r.x, r.w, view.w);
  const y = strips(r.y, r.h, view.h);
  const armX = Math.min(ARM, r.w / 3);
  const armY = Math.min(ARM, r.h / 3);
  const box = (x0: number, y0: number, x1: number, y1: number): Rect => ({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
  const out: { handle: Handle; box: Rect }[] = [];
  for (const h of visibleHandles(r)) {
    const across = h.includes("w") ? x.near : h.includes("e") ? x.far : null;
    const down = h.includes("n") ? y.near : h.includes("s") ? y.far : null;
    const mx = r.x + r.w / 2;
    const my = r.y + r.h / 2;
    if (across && down) {
      const alongX: [number, number] = h.includes("w") ? [across[0], r.x + armX] : [r.x + r.w - armX, across[1]];
      const alongY: [number, number] = h.includes("n") ? [down[0], r.y + armY] : [r.y + r.h - armY, down[1]];
      out.push({ handle: h, box: box(alongX[0], down[0], alongX[1], down[1]) }, { handle: h, box: box(across[0], alongY[0], across[1], alongY[1]) });
    } else if (down) out.push({ handle: h, box: box(mx - SIDE_ARM, down[0], mx + SIDE_ARM, down[1]) });
    else if (across) out.push({ handle: h, box: box(across[0], my - SIDE_ARM, across[1], my + SIDE_ARM) });
  }
  return out;
}

/** The brackets as one SVG path (view px); at a monitor edge they step inside the frame. */
export function handlePath(r: Rect, view: Size): string {
  const pad = BAR_WIDTH / 2 + 1;
  const x0 = Math.max(pad, r.x - BAR_OFFSET);
  const y0 = Math.max(pad, r.y - BAR_OFFSET);
  const x1 = Math.min(view.w - pad, r.x + r.w + BAR_OFFSET);
  const y1 = Math.min(view.h - pad, r.y + r.h + BAR_OFFSET);
  const ax = Math.min(BAR_ARM, (x1 - x0) / 3);
  const ay = Math.min(BAR_ARM, (y1 - y0) / 3);
  const mx = r.x + r.w / 2;
  const my = r.y + r.h / 2;
  const at: Record<Handle, string> = {
    nw: `M${x0} ${y0 + ay}V${y0}H${x0 + ax}`,
    ne: `M${x1 - ax} ${y0}H${x1}V${y0 + ay}`,
    se: `M${x1} ${y1 - ay}V${y1}H${x1 - ax}`,
    sw: `M${x0 + ax} ${y1}H${x0}V${y1 - ay}`,
    n: `M${mx - BAR_HALF} ${y0}h${2 * BAR_HALF}`,
    s: `M${mx - BAR_HALF} ${y1}h${2 * BAR_HALF}`,
    w: `M${x0} ${my - BAR_HALF}v${2 * BAR_HALF}`,
    e: `M${x1} ${my - BAR_HALF}v${2 * BAR_HALF}`,
  };
  return visibleHandles(r)
    .map((h) => at[h])
    .join("");
}

export type FrameHit = { kind: "handle"; handle: Handle } | { kind: "band" } | { kind: "inside" } | { kind: "outside" };

/** What a view point hits around the frame: a handle, the move band, the inside, or outside. */
export function hitFrame(p: Point, r: Rect, view: Size): FrameHit {
  const zone = handleZones(r, view).find((z) => contains(z.box, p));
  if (zone) return { kind: "handle", handle: zone.handle };
  if (contains(r, p)) return { kind: "inside" };
  if (contains({ x: r.x - BAND, y: r.y - BAND, w: r.w + 2 * BAND, h: r.h + 2 * BAND }, p)) return { kind: "band" };
  return { kind: "outside" };
}
