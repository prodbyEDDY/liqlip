// Where the capture overlay puts its floating chrome (ARCHITECTURE §18.7; W6-D): the panel docks
// to the frame (below outside → above outside → beside it → inside at the bottom edge) and stays on the
// monitor; the size chip sits above the frame (or inside its corner); the magnifier follows
// the cursor and flips at the monitor edges. All in view px. Pure — node-tested
// (tests/captureDock.test.mjs).
import type { Rect } from "$lib/ipc/types";
import { BAR_OFFSET, BAR_WIDTH, clamp, REACH, type Point, type Size } from "./geometry";

/** Frame edge → panel: clears what grabs the handles, with 2 px to spare. */
export const DOCK_GAP = REACH + 2;
/** Nothing floats closer than this to a monitor edge. */
export const EDGE = 8;
/** The panel inside a frame that fills the monitor: this far above the frame's bottom edge — the
 *  hints of its lower row fit under it. */
export const INSIDE_INSET = 48;
/** Without room for the full gap the panel may come this close to the frame: right behind the
 *  drawn handles (what is left of their strip still grabs), never over the picture. */
export const TIGHT_GAP = Math.ceil(BAR_OFFSET + BAR_WIDTH / 2) + 2;

export type DockSide = "below" | "above" | "right" | "left" | "inside";

export interface Docked {
  x: number;
  y: number;
  side: DockSide;
}

/**
 * Dock the panel to the frame: below it outside; if there is no room — above it outside; if the
 * full gap fits on neither side, still outside but closer (`TIGHT_GAP`, pressed against the
 * monitor edge) — W7-R4: a medium frame on a short monitor (1280 × 720 at 150 %) used to get the
 * panel inside, over most of the picture (SPEC §9.2: "at a normal area the panel doesn't cover
 * the frame"); a frame as tall as the monitor (a window snapped to one half) — beside it, right
 * then left, at its bottom (v1.2); only when even that fails (the frame fills the monitor) —
 * inside, at its bottom edge. Centred on the frame and pressed against the monitor edges, so it never leaves
 * the screen.
 */
export function dockPanel(frame: Rect, panel: Size, view: Size): Docked {
  const x = clamp(frame.x + frame.w / 2 - panel.w / 2, EDGE, Math.max(EDGE, view.w - panel.w - EDGE));
  const bottom = frame.y + frame.h;
  const below = bottom + DOCK_GAP;
  if (below + panel.h <= view.h - EDGE) return { x, y: below, side: "below" };
  const above = frame.y - DOCK_GAP - panel.h;
  if (above >= EDGE) return { x, y: above, side: "above" };
  const lowest = view.h - EDGE - panel.h;
  if (lowest >= bottom + TIGHT_GAP) return { x, y: lowest, side: "below" };
  if (EDGE + panel.h <= frame.y - TIGHT_GAP) return { x, y: EDGE, side: "above" };
  const beside = clamp(bottom - panel.h, EDGE, Math.max(EDGE, lowest));
  const right = frame.x + frame.w + DOCK_GAP;
  if (right + panel.w <= view.w - EDGE) return { x: right, y: beside, side: "right" };
  const left = frame.x - DOCK_GAP - panel.w;
  if (left >= EDGE) return { x: left, y: beside, side: "left" };
  const inside = clamp(bottom - INSIDE_INSET - panel.h, EDGE, Math.max(EDGE, view.h - panel.h - EDGE));
  return { x, y: inside, side: "inside" };
}

export const overlaps = (a: Rect, b: Rect): boolean => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** Above the frame edge, past the corner handle. */
export const CHIP_GAP = DOCK_GAP;
/** Inside the frame's top-left corner, clear of the corner bracket (it steps inside at a monitor edge). */
export const CHIP_INSET = 12;

/**
 * The size chip: above the frame's top-left corner, outside (past the handles). Without room
 * there, or when it would cover `avoid` (the docked panel), it moves inside the corner.
 */
export function placeChip(frame: Rect, chip: Size, view: Size, avoid: Rect | null = null): Point & { inside: boolean } {
  const x = clamp(frame.x, EDGE, Math.max(EDGE, view.w - chip.w - EDGE));
  const y = frame.y - CHIP_GAP - chip.h;
  const out = { x, y, w: chip.w, h: chip.h };
  if (y >= EDGE && !(avoid && overlaps(out, avoid))) return { x, y, inside: false };
  return {
    x: clamp(frame.x + CHIP_INSET, EDGE, Math.max(EDGE, view.w - chip.w - EDGE)),
    y: clamp(frame.y + CHIP_INSET, EDGE, Math.max(EDGE, view.h - chip.h - EDGE)),
    inside: true,
  };
}

/** Where the size popover opens from the chip: above it, or below when there is no room. */
export function placeSizer(chip: Rect, box: Size, view: Size): Point {
  const above = chip.y - SIZER_GAP - box.h;
  return {
    x: clamp(chip.x, EDGE, Math.max(EDGE, view.w - box.w - EDGE)),
    y: above >= EDGE ? above : Math.min(chip.y + chip.h + SIZER_GAP, Math.max(EDGE, view.h - box.h - EDGE)),
  };
}
const SIZER_GAP = 6;

/** Cursor → magnifier corner. */
export const LOUPE_OFFSET = 16;

/**
 * The magnifier box (lens + caption) at the cursor's lower right; past the right or bottom
 * monitor edge it flips to the other side of the cursor (ShareX), never off screen.
 */
export function placeLoupe(cursor: Point, box: Size, view: Size, offset = LOUPE_OFFSET): Point {
  let x = cursor.x + offset;
  let y = cursor.y + offset;
  if (x + box.w > view.w) x = cursor.x - offset - box.w;
  if (y + box.h > view.h) y = cursor.y - offset - box.h;
  return { x: clamp(x, 0, Math.max(0, view.w - box.w)), y: clamp(y, 0, Math.max(0, view.h - box.h)) };
}

/** The hint bar's zone at the top and bottom monitor edges (its 24 px inset, two lines, a gap). */
export const HINT_ZONE = 120;

/**
 * Where the stage-1 hints go: at the bottom; at the top when the cursor or the area being drawn is
 * down there; nowhere (`null`) when the area takes both — never over what is being selected.
 */
export function hintSide(cursor: Point | null, drawing: Rect | null, view: Size): "bottom" | "top" | null {
  const from = Math.min(cursor?.y ?? Infinity, drawing?.y ?? Infinity);
  const to = Math.max(cursor?.y ?? -Infinity, drawing ? drawing.y + drawing.h : -Infinity);
  if (to <= view.h - HINT_ZONE) return "bottom";
  return from >= HINT_ZONE ? "top" : null;
}
