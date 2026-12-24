// Magnetic edges of the capture overlay (ARCHITECTURE §18.7): while an area is drawn or an edge of
// the frame is dragged, it catches on what is visibly there — the borders of windows, of their
// panes and of the monitor — so "exactly this window plus that panel" needs no pixel hunting.
// Only edges the user can see near the pointer catch: a border covered by another window does not.
// All in frame px. Pure — node-tested (tests/captureMagnet.test.mjs).
import type { CaptureTarget } from "./captureTargets";
import { clamp, type Handle, type Point, type Size } from "./geometry";

/** How close (view px) an edge has to come to catch: tight, so a near miss stays possible. */
export const MAGNET = 5;

/** What caught: a line at `at` (x for a vertical edge, y for a horizontal one) from `from` to `to`. */
export interface Edge {
  at: number;
  from: number;
  to: number;
}

export interface Caught {
  point: Point;
  /** the vertical edge that took `x`, the horizontal one that took `y` */
  x: Edge | null;
  y: Edge | null;
}

const inside = (t: CaptureTarget, x: number, y: number) => x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h;

/**
 * Snap `p` to the nearest visible vertical and horizontal edges within `reach` px, each axis on
 * its own (a corner catches on both).
 */
export function magnet(targets: readonly CaptureTarget[], p: Point, reach: number, frame: Size): Caught {
  let x: Edge | null = null;
  let y: Edge | null = null;
  const nearer = (best: Edge | null, at: number, v: number) => Math.abs(at - v) <= reach && (!best || Math.abs(at - v) < Math.abs(best.at - v));
  /** `shows` — is the pixel of this target on top of everything there? */
  const visit = (t: CaptureTarget, shows: (px: number, py: number) => boolean): void => {
    if (t.w < 1 || t.h < 1) return;
    // the pointer may be just past the corner: look at the edge's nearest pixel
    const alongX = clamp(p.x, t.x, t.x + t.w - 1);
    const alongY = clamp(p.y, t.y, t.y + t.h - 1);
    if (Math.abs(alongY - p.y) <= reach) {
      for (const [at, pixel] of [[t.x, t.x], [t.x + t.w, t.x + t.w - 1]]) {
        if (at >= 0 && at <= frame.w && nearer(x, at, p.x) && shows(pixel, alongY)) x = { at, from: t.y, to: t.y + t.h };
      }
    }
    if (Math.abs(alongX - p.x) <= reach) {
      for (const [at, pixel] of [[t.y, t.y], [t.y + t.h, t.y + t.h - 1]]) {
        if (at >= 0 && at <= frame.h && nearer(y, at, p.y) && shows(alongX, pixel)) y = { at, from: t.x, to: t.x + t.w };
      }
    }
    const children = t.children ?? [];
    children.forEach((c, i) => visit(c, (px, py) => shows(px, py) && inside(t, px, py) && !children.slice(0, i).some((over) => inside(over, px, py))));
  };
  targets.forEach((t, i) => visit(t, (px, py) => !targets.slice(0, i).some((over) => inside(over, px, py))));
  visit({ x: 0, y: 0, w: frame.w, h: frame.h }, () => true);
  const vx = x as Edge | null;
  const vy = y as Edge | null;
  return { point: { x: vx ? vx.at : p.x, y: vy ? vy.at : p.y }, x: vx, y: vy };
}

/**
 * The same for a handle being dragged: `edge` — where its edges would be; along a side the pointer
 * says which borders are near. Only the axes the handle moves are caught.
 */
export function magnetHandle(targets: readonly CaptureTarget[], handle: Handle, edge: Point, pointer: Point, reach: number, frame: Size): Caught {
  const movesX = handle.includes("w") || handle.includes("e");
  const movesY = handle.includes("n") || handle.includes("s");
  const c = magnet(targets, { x: movesX ? edge.x : pointer.x, y: movesY ? edge.y : pointer.y }, reach, frame);
  return { point: { x: movesX ? c.point.x : edge.x, y: movesY ? c.point.y : edge.y }, x: movesX ? c.x : null, y: movesY ? c.y : null };
}
