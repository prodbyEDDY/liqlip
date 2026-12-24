// The editor's brain (SPEC §9.3 rules 1–12, ARCHITECTURE §18.6): a PURE dispatcher —
// `dispatch(state, event, env) → { state, handled, intent?, effect? }`. It knows nothing about
// the DOM: Editor.svelte turns pointer/keyboard events into `EdEvent`s (points in SOURCE px,
// keys by `KeyboardEvent.code`) and draws whatever state comes back. Every rule is a node test
// on this module (tests/editorRules.test.mjs).
//
// The model in one paragraph: a drawing tool ALWAYS starts a new object on a press — over,
// inside or on top of anything (rule 1), and stays active afterwards (rule 2). New objects are
// never selected (rule 3); instead the just-created object is remembered as `last` until the
// next press, a tool change or Esc, and a property change goes to it and to the tool's default
// (rule 4). Selecting is the Select tool's job, or Ctrl held with any tool (rule 5).
import { isBrowserShortcut, type BrowserKeyInput } from "$lib/browserKeys";
import {
  DRAW_TOOLS,
  FONT_SIZES,
  insertIndex,
  newId,
  translate,
  type EdDoc,
  type EdObject,
  type ImageObj,
  type Pt,
  type Rect,
  type Size,
  type TextObj,
  type ToolId,
} from "./doc";
import { PRESETS, pushRecent, toolOfKind, type Defaults, type StyleTool, type ToolStyle } from "./defaults";
import { dist, inRect, rectFrom } from "./geometry";
import { cropHandleAt, handleAt, handleCursor, inMarquee, topHit, type HandleId, type HitEnv } from "./hit";
import { emptyHistory, record, redo as histRedo, undo as histUndo, type History, type Snap } from "./history";
import { textPadding, textShape, TEXT_LINE_HEIGHT, type MeasureText } from "./textLayout";
import { begin, CLICK_PX, finish, update, type CreateTool, type Mods } from "./tools/create";
import { dragCrop, fullRect, isFull, type CropGrip } from "./tools/crop";
import { applyProp, axisLock, duplicate, hasProp, moveObjects, remove, resizeObject, styleOf, zorder, type StyleProp, type ZDir } from "./tools/transform";

export type { Mods };
export type EditorMode = "overlay" | "window";
export type EditorIntent = "done" | "copy" | "save" | "save_as" | "pin" | "text" | "close";

/** What the dispatcher needs from the host component. */
export interface Env {
  mode: EditorMode;
  /** screen (CSS) px per source px */
  scale: number;
  measure: MeasureText;
  /** overlay: the frame — presses outside it are ignored, drawing is clamped into it */
  clip: Rect | null;
  /** eyedropper: the source colour at a point (`#rrggbb`) */
  sample?: (p: Pt) => string | null;
  /** the host listens to intents (Enter / Ctrl+C / Ctrl+S / Ctrl+P / Ctrl+W are then eaten) */
  intents: boolean;
}

export interface PointerIn {
  pt: Pt;
  button: number;
  mods: Mods;
  time: number;
}

export interface KeyIn {
  code: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  repeat: boolean;
  /** IME composition in progress (`KeyboardEvent.isComposing`) */
  composing: boolean;
  time: number;
}

export type EdEvent =
  | ({ type: "down" } & PointerIn)
  | ({ type: "move" } & PointerIn)
  | ({ type: "up" } & PointerIn)
  | ({ type: "dbl" } & PointerIn)
  | { type: "cancel" }
  | ({ type: "key" } & KeyIn)
  | { type: "mods"; mods: Mods }
  | { type: "escape" }
  | { type: "tool"; tool: ToolId }
  /** `recent: false` — a live preview (the system colour picker while it is dragged): the colour
   *  is applied but doesn't enter the "recent" list (its final `change` does). Default true. */
  | { type: "prop"; prop: StyleProp; value: ToolStyle[StyleProp]; time: number; recent?: boolean }
  | { type: "undo" }
  | { type: "redo" }
  | { type: "text"; value: string }
  | { type: "textCommit" }
  | { type: "image"; src: string; box: Rect; time: number }
  | { type: "selectAll" }
  | { type: "delete"; time: number }
  /** `doc` — the document that was saved (edits made while the save ran stay "unsaved") */
  | { type: "saved"; doc?: Snap }
  /** finish what is pending before an export: typed text, a drawn but not applied crop */
  | { type: "settle" }
  /** Space held / released while an object is being drawn: the drag moves it instead */
  | { type: "hold"; on: boolean }
  /** Ctrl+V of the objects copied with Ctrl+C */
  | { type: "pasteObjects"; time: number }
  /** unsaved work found after a crash: put back as ONE undoable step */
  | { type: "restore"; snap: Snap };

export type Effect = { type: "view"; action: "fit" | "actual" | "in" | "out" } | { type: "cheatsheet" };

export interface Result {
  state: EdState;
  handled: boolean;
  intent?: EditorIntent;
  effect?: Effect;
}

type Gesture =
  | { kind: "create"; id: string; start: Pt; cur: Pt; travel: number; straight: boolean; before: Snap; held: Pt | null }
  /** `ends` — the press finished another text: a click only finishes it, a drag still makes a block */
  | { kind: "textPlace"; start: Pt; cur: Pt; travel: number; ends: boolean }
  | { kind: "move"; start: Pt; origin: EdObject[]; ids: string[]; pressed: string; travel: number; before: Snap }
  | { kind: "resize"; id: string; handle: HandleId; start: Pt; orig: EdObject; travel: number; before: Snap }
  | { kind: "marquee"; start: Pt; cur: Pt; base: string[] }
  | { kind: "crop"; grip: CropGrip; start: Pt; orig: Rect };

export interface TextEdit {
  id: string;
  isNew: boolean;
  before: Snap;
}

export interface EdState {
  doc: EdDoc;
  tool: ToolId;
  /** the tool to return to after the eyedropper / crop */
  prevTool: ToolId;
  sel: string[];
  /** the just-created object (rule 4) — not a selection: nothing is drawn around it */
  last: string | null;
  hover: string | null;
  hoverHandle: HandleId | "inside" | null;
  pointer: Pt | null;
  mods: Mods;
  gesture: Gesture | null;
  text: TextEdit | null;
  /** pending crop rectangle while the crop tool is active */
  crop: Rect | null;
  hist: History;
  /** the snapshot that counts as "saved" (dirty = the document differs from it) */
  baseline: Snap;
  defaults: Defaults;
  digits: { id: string; buf: string; time: number } | null;
  /** objects copied with Ctrl+C (pasted back with Ctrl+V) and when */
  board: { objects: EdObject[]; time: number } | null;
}

/** Less travel than this (screen px) on an existing object is a click with a shaky hand: nothing moves. */
const DRAG_PX = 3;

const NO_MODS: Mods = { shift: false, ctrl: false, alt: false };

export function createState(doc: EdDoc, defaults: Defaults, tool: ToolId = "arrow"): EdState {
  const snap = { objects: doc.objects, crop: doc.crop };
  return {
    doc,
    tool,
    prevTool: tool === "crop" || tool === "eyedropper" ? "arrow" : tool,
    sel: [],
    last: null,
    hover: null,
    hoverHandle: null,
    pointer: null,
    mods: NO_MODS,
    gesture: null,
    text: null,
    crop: null,
    hist: emptyHistory(),
    baseline: snap,
    defaults,
    digits: null,
    board: null,
  };
}

// ── queries (used by the UI and the tests) ───────────────────────────────────

export const snapOf = (doc: EdDoc): Snap => ({ objects: doc.objects, crop: doc.crop });

export function isDirty(s: EdState): boolean {
  if (pendingCrop(s)) return true;
  // a text field that was only opened (nothing typed, nothing changed) is not a change
  const objects = s.text && !textChanged(s) ? s.text.before.objects : s.doc.objects;
  return objects !== s.baseline.objects || s.doc.crop !== s.baseline.crop;
}

/** Did the open text session change anything (an empty new text hasn't)? */
function textChanged(s: EdState): boolean {
  const te = s.text;
  const o = find(s, te?.id ?? null);
  if (!te || o?.kind !== "text") return false;
  if (te.isNew) return o.text.trim() !== "";
  return JSON.stringify(te.before.objects.find((x) => x.id === te.id)) !== JSON.stringify(o);
}

/** A crop drawn in the crop tool and not applied yet. */
export function pendingCrop(s: EdState): boolean {
  if (s.tool !== "crop" || !s.crop) return false;
  const a = isFull(s.crop, s.doc.w, s.doc.h) ? null : s.crop;
  const b = s.doc.crop;
  return a === null || b === null ? a !== b : a.x !== b.x || a.y !== b.y || a.w !== b.w || a.h !== b.h;
}

export function find(s: EdState, id: string | null): EdObject | undefined {
  return id === null ? undefined : s.doc.objects.find((o) => o.id === id);
}

/** Select mode: the Select tool, or Ctrl held with a drawing tool (rule 5). */
export function selecting(s: EdState, mods: Mods = s.mods): boolean {
  return s.tool === "select" || (mods.ctrl && s.tool !== "crop");
}

/** The style tool behind the current tool (the eyedropper borrows the previous one). */
export function styleTool(s: EdState): StyleTool | null {
  const t = s.tool === "eyedropper" ? s.prevTool : s.tool;
  return t === "select" || t === "crop" || t === "eyedropper" ? null : t;
}

/** Who a property change goes to (rule 4). */
export function propTarget(s: EdState): "selection" | "last" | "tool" | null {
  if (s.sel.length) return "selection";
  if (s.last && find(s, s.last)) return "last";
  return styleTool(s) ? "tool" : null;
}

function targets(s: EdState): EdObject[] {
  const ids = acting(s);
  return ids.length ? s.doc.objects.filter((o) => ids.includes(o.id)) : [];
}

/** What Delete, the arrow keys, Ctrl+D and Ctrl+[ ] act on: the selection, else the object just
 *  drawn (the same target a property change has — rule 4). */
export function acting(s: EdState): string[] {
  if (s.sel.length) return s.sel;
  return s.last && find(s, s.last) ? [s.last] : [];
}

/** What is outlined with handles: the selection; while Ctrl is held over a drawing tool also the
 *  object just drawn, so it can be adjusted at once (let go of Ctrl — drawing again). */
export function shownSel(s: EdState): string[] {
  if (s.sel.length || !s.mods.ctrl || s.tool === "select" || s.tool === "crop" || s.text) return s.sel;
  const g = s.gesture;
  return g === null || g.kind === "resize" ? acting(s) : s.sel;
}

/** Keep the target of an operation where it was: the selection, or the object just drawn. */
function retarget(s: EdState, ids: string[]): Pick<EdState, "sel" | "last"> {
  return s.sel.length ? { sel: ids, last: null } : { sel: [], last: ids[ids.length - 1] ?? null };
}

/** The style the properties bar shows (the target's own values). */
export function currentStyle(s: EdState): ToolStyle | null {
  const t = targets(s);
  if (t.length) {
    const kind = toolOfKind(t[0].kind);
    return styleOf(t[0], kind ? s.defaults.tools[kind] : s.defaults.tools.arrow);
  }
  const st = styleTool(s);
  return st ? s.defaults.tools[st] : null;
}

/** Properties that make sense for the current target. */
export function propsFor(s: EdState): StyleProp[] {
  const all: StyleProp[] = ["color", "size", "fill", "round", "arrowStyle", "textStyle", "redactMode", "spotShape"];
  const t = targets(s);
  if (t.length) return all.filter((p) => t.some((o) => hasProp(o, p)));
  const st = styleTool(s);
  if (!st) return [];
  if (st === "text") return ["color", "size", "textStyle"];
  const probe = begin(st, [0, 0], s.defaults.tools[st]);
  return all.filter((p) => hasProp(probe, p));
}

/** Objects whose geometry the live gesture is changing (the renderer may draw cheap previews of
 *  them — a blur is recomputed exactly once the gesture ends). */
export function liveIds(s: EdState): ReadonlySet<string> | null {
  const g = s.gesture;
  if (!g) return null;
  if (g.kind === "create" || g.kind === "resize") return new Set([g.id]);
  if (g.kind === "move") return new Set(g.ids);
  return null;
}

export function canUndo(s: EdState): boolean {
  return s.hist.past.length > 0 || s.gesture !== null;
}
export function canRedo(s: EdState): boolean {
  return s.hist.future.length > 0;
}

function hitEnv(s: EdState, env: Env): HitEnv {
  return { unit: s.doc.unit, measure: env.measure, scale: env.scale };
}

/** CSS cursor (rule 5): crosshair for drawing; move / resize over objects in select mode. */
export function cursorFor(s: EdState): string {
  const g = s.gesture;
  if (g) {
    if (g.kind === "move") return "move";
    if (g.kind === "resize") return handleCursor(g.handle);
    if (g.kind === "crop") return g.grip === "move" ? "move" : g.grip === "new" ? "crosshair" : handleCursor(g.grip);
    if (g.kind === "marquee") return "default";
    return s.tool === "text" ? "text" : "crosshair";
  }
  if (s.tool === "crop") {
    if (s.hoverHandle === "inside") return "move";
    return s.hoverHandle ? handleCursor(s.hoverHandle) : "crosshair";
  }
  if (selecting(s)) {
    if (s.hoverHandle && s.hoverHandle !== "inside") return handleCursor(s.hoverHandle);
    return s.hover ? "move" : "default";
  }
  return s.tool === "text" ? "text" : "crosshair";
}

// ── helpers ──────────────────────────────────────────────────────────────────

function withObjects(s: EdState, objects: EdObject[]): EdState {
  return { ...s, doc: { ...s.doc, objects } };
}

function replaceObj(objects: readonly EdObject[], o: EdObject): EdObject[] {
  return objects.map((x) => (x.id === o.id ? o : x));
}

function insertObj(objects: readonly EdObject[], o: EdObject): EdObject[] {
  const at = insertIndex(objects, o.kind);
  return [...objects.slice(0, at), o, ...objects.slice(at)];
}

function clampToClip(p: Pt, env: Env): Pt {
  const c = env.mode === "overlay" ? env.clip : null;
  if (!c) return p;
  return [Math.max(c.x, Math.min(c.x + c.w, p[0])), Math.max(c.y, Math.min(c.y + c.h, p[1]))];
}

function done(state: EdState, handled = true, extra: Partial<Result> = {}): Result {
  return { state, handled, ...extra };
}

/** The area objects should stay in: the overlay's frame, or the (cropped) picture. */
function areaOf(s: EdState, env: Env): Rect {
  if (env.mode === "overlay" && env.clip) return env.clip;
  return s.doc.crop ?? fullRect(s.doc.w, s.doc.h);
}

/** A text typed past the edge of the picture would be cut off in the result: it slides back
 *  inside; one wider than the picture gets a block width and wraps. */
function keepTextInside(o: TextObj, area: Rect, unit: number, measure: MeasureText): TextObj {
  let n = o;
  let sh = textShape(n, unit, measure);
  if (sh.x1 <= area.x + area.w && sh.y1 <= area.y + area.h) return o;
  if (sh.x1 - sh.x0 > area.w) {
    n = { ...n, width: area.w };
    sh = textShape(n, unit, measure);
  }
  const x = Math.max(area.x, Math.min(n.at[0], area.x + area.w - (sh.x1 - sh.x0)));
  const y = Math.max(area.y, Math.min(n.at[1], area.y + area.h - (sh.y1 - sh.y0)));
  return { ...n, at: [Math.min(x, Math.max(area.x, n.at[0])), Math.min(y, Math.max(area.y, n.at[1]))] };
}

/** Finish a text session: kept (one history step), or removed when empty (rule 8). A session
 *  that changed nothing leaves the very same document (no undo step, not "unsaved"). */
function commitText(s: EdState, env: Env): EdState {
  const te = s.text;
  if (!te) return s;
  const o = find(s, te.id) as TextObj | undefined;
  let next: EdState = { ...s, text: null };
  if (!o) return next;
  if (o.text.trim() === "") {
    if (te.isNew) next = withObjects(next, te.before.objects);
    else next = { ...withObjects(next, remove(s.doc.objects, new Set([te.id]))), hist: record(s.hist, te.before, null, 0) };
    return { ...next, sel: next.sel.filter((id) => id !== te.id), last: next.last === te.id ? null : next.last };
  }
  if (!textChanged(s)) return { ...withObjects(next, te.before.objects), last: te.id };
  const area = areaOf(s, env);
  const kept = inRect(o.at, area, textPadding(o.style, o.fontSize * s.doc.unit).x + 1) ? keepTextInside(o, area, s.doc.unit, env.measure) : o;
  if (kept !== o) next = withObjects(next, replaceObj(s.doc.objects, kept));
  return { ...next, last: te.id, hist: record(s.hist, te.before, null, 0) };
}

function startTextEdit(s: EdState, o: TextObj): EdState {
  return { ...s, text: { id: o.id, isNew: false, before: snapOf(s.doc) }, sel: [], gesture: null };
}

/** Undo the live gesture (rule 11: Ctrl+Z during a gesture; right click; Esc). */
function cancelGesture(s: EdState): EdState {
  const g = s.gesture;
  if (!g) return s;
  const base = { ...s, gesture: null };
  switch (g.kind) {
    case "create":
    case "move":
    case "resize":
      return { ...base, doc: { ...s.doc, objects: g.before.objects, crop: g.before.crop } };
    case "marquee":
      return { ...base, sel: g.base };
    case "crop":
      return { ...base, crop: g.orig };
    default:
      return base;
  }
}

function setTool(s: EdState, tool: ToolId, env: Env): EdState {
  if (tool === "crop" && env.mode !== "window") return s;
  let next = cancelGesture(commitText(s, env));
  // leaving the crop tool keeps the crop that was drawn (undoable); only Esc drops it
  if (tool !== "crop" && pendingCrop(next)) next = { ...applyCrop(next, 0), tool: "crop" };
  if (next.tool === tool) {
    // `C` again inside the crop tool: back to the full picture
    if (tool === "crop") return { ...next, crop: fullRect(next.doc.w, next.doc.h) };
    return next;
  }
  const prevTool = next.tool === "crop" || next.tool === "eyedropper" ? next.prevTool : next.tool;
  next = { ...next, tool, prevTool, last: null, crop: null, hover: null, hoverHandle: null, digits: null };
  if (tool === "crop") next = { ...next, crop: next.doc.crop ?? fullRect(next.doc.w, next.doc.h), sel: [] };
  else if (tool !== "select" && tool !== "eyedropper") next = { ...next, sel: [] };
  return next;
}

/** Rule 4: a property change goes to the selection, else to the just-created object, and
 *  always becomes the default of the tool(s) involved. */
function setProp<P extends StyleProp>(s: EdState, prop: P, value: ToolStyle[P], time: number, recent = true): EdState {
  const tgt = targets(s);
  let next = s;
  if (tgt.length) {
    const before = snapOf(s.doc);
    const ids = new Set(tgt.map((o) => o.id));
    let changed = false;
    const objects = s.doc.objects.map((o) => {
      if (!ids.has(o.id)) return o;
      const n = applyProp(o, prop, value);
      if (n !== o) changed = true;
      return n;
    });
    if (changed) {
      next = withObjects(next, objects);
      next = { ...next, hist: record(s.hist, before, `prop:${prop}:${[...ids].join(",")}`, time) };
    }
  }
  // defaults: the kinds of the targets, or the current tool
  const tools = new Set<StyleTool>();
  for (const o of tgt) {
    const t = toolOfKind(o.kind);
    if (t) tools.add(t);
  }
  if (!s.sel.length) {
    const st = styleTool(s);
    if (st) tools.add(st);
  }
  return setDefaults(next, tools, prop, value, recent);
}

function setDefaults<P extends StyleProp>(s: EdState, tools: Iterable<StyleTool>, prop: P, value: ToolStyle[P], toRecent = true): EdState {
  const all = { ...s.defaults.tools };
  for (const t of tools) all[t] = { ...all[t], [prop]: value };
  const recent = prop === "color" && toRecent ? pushRecent(s.defaults.recent, value as string) : s.defaults.recent;
  return { ...s, defaults: { tools: all, recent } };
}

/** A property change while typing goes to the text being typed (part of its one undo step). */
function setTextProp<P extends StyleProp>(s: EdState, prop: P, value: ToolStyle[P], recent = true): EdState {
  const o = s.text ? find(s, s.text.id) : undefined;
  const next = o ? withObjects(s, replaceObj(s.doc.objects, applyProp(o, prop, value))) : s;
  return setDefaults(next, ["text"], prop, value, recent);
}

function cycle<T>(list: readonly T[], cur: T): T {
  return list[(list.indexOf(cur) + 1) % list.length];
}

function updateHover(s: EdState, p: Pt, mods: Mods, env: Env): EdState {
  if (s.tool === "crop" && s.crop) {
    const h = cropHandleAt(s.crop, p, env.scale);
    return { ...s, hover: null, hoverHandle: h ?? (inRect(p, s.crop) ? "inside" : null) };
  }
  if (!selecting(s, mods)) return s.hover || s.hoverHandle ? { ...s, hover: null, hoverHandle: null } : s;
  const he = hitEnv(s, env);
  const shown = shownSel({ ...s, mods });
  const single = shown.length === 1 ? find(s, shown[0]) : undefined;
  const handle = single ? handleAt(single, p, he) : null;
  const hit = topHit(s.doc.objects, p, he, s.text?.id ?? null);
  return { ...s, hover: hit?.id ?? null, hoverHandle: handle };
}

// ── pointer ──────────────────────────────────────────────────────────────────

function onDown(s0: EdState, e: PointerIn, env: Env): Result {
  let s: EdState = { ...s0, pointer: e.pt, mods: e.mods };
  if (s.gesture) {
    // a second button during a gesture: right click cancels it (SPEC §9.2), others are ignored
    return done(e.button === 2 ? cancelGesture(s) : s);
  }
  if (e.button !== 0) return done(s0, false); // right click: nothing; middle: the host pans
  if (env.mode === "overlay" && env.clip && !inRect(e.pt, env.clip)) {
    return done(s.text ? commitText(s, env) : s0, !!s.text);
  }
  // a click that finishes a typed text only finishes it: no new empty text pops up in its place
  const ends = s.text !== null && textChanged(s);
  s = commitText(s, env);
  const p = e.pt;
  const he = hitEnv(s, env);

  if (s.tool === "crop") {
    const r = s.crop ?? fullRect(s.doc.w, s.doc.h);
    const h = cropHandleAt(r, p, env.scale);
    // inside the crop it moves — unless the crop is still the whole picture: then a drag draws it
    const grip: CropGrip = h ?? (inRect(p, r) && !isFull(r, s.doc.w, s.doc.h) ? "move" : "new");
    return done({ ...s, crop: r, gesture: { kind: "crop", grip, start: p, orig: r } });
  }

  if (s.tool === "eyedropper" && !e.mods.ctrl) {
    const c = env.sample?.(p) ?? null;
    let next: EdState = { ...s, tool: s.prevTool };
    if (c) next = setProp({ ...s, tool: "eyedropper" }, "color", c, e.time);
    return done({ ...next, tool: s.prevTool, hover: null, hoverHandle: null });
  }

  if (selecting(s, e.mods)) {
    const shown = shownSel(s);
    const single = shown.length === 1 ? find(s, shown[0]) : undefined;
    const handle = single ? handleAt(single, p, he) : null;
    if (single && handle) {
      return done({ ...s, gesture: { kind: "resize", id: single.id, handle, start: p, orig: single, travel: 0, before: snapOf(s.doc) } });
    }
    const hit = topHit(s.doc.objects, p, he);
    if (hit) {
      let sel = s.sel;
      if (e.mods.shift) {
        if (sel.includes(hit.id)) return done({ ...s, last: null, sel: sel.filter((id) => id !== hit.id) });
        sel = [...sel, hit.id];
      } else if (!sel.includes(hit.id)) sel = [hit.id];
      const before = snapOf(s.doc);
      let objects = s.doc.objects;
      if (e.mods.alt) {
        // Alt-drag duplicates (rule 10): copies stay under the pointer and move, originals stay
        const d = duplicate(objects, new Set(sel), 0, 0);
        objects = d.objects;
        sel = d.ids;
      }
      const next = withObjects({ ...s, sel, last: null }, objects);
      return done({ ...next, gesture: { kind: "move", start: p, origin: objects, ids: sel, pressed: e.mods.alt ? sel[0] : hit.id, travel: 0, before } });
    }
    const base = e.mods.shift ? s.sel : [];
    return done({ ...s, sel: base, last: null, gesture: { kind: "marquee", start: p, cur: p, base } });
  }

  if (!DRAW_TOOLS.has(s.tool)) return done(s, false);

  // rule 1: a drawing tool never hit-tests existing objects — a press is a new object
  s = { ...s, sel: [], last: null, hover: null, hoverHandle: null, digits: null };
  const style = s.defaults.tools[s.tool as StyleTool];
  const at = clampToClip(p, env);
  if (s.tool === "text") {
    // the one exception (rule 8): a click with Text on existing text edits it
    const hit = topHit(
      s.doc.objects.filter((o) => o.kind === "text"),
      p,
      he,
    );
    if (hit && hit.kind === "text") return done(startTextEdit(s, hit));
    return done({ ...s, gesture: { kind: "textPlace", start: at, cur: at, travel: 0, ends } });
  }
  const draft = begin(s.tool as CreateTool, at, style);
  const before = snapOf(s.doc);
  const straight = e.mods.shift && (draft.kind === "pen" || draft.kind === "marker");
  const next = withObjects(s, insertObj(s.doc.objects, draft));
  return done({ ...next, gesture: { kind: "create", id: draft.id, start: at, cur: at, travel: 0, straight, before, held: null } });
}

function onMove(s0: EdState, e: PointerIn, env: Env): Result {
  const s: EdState = { ...s0, pointer: e.pt, mods: e.mods };
  const g = s.gesture;
  if (!g) return done(updateHover(s, e.pt, e.mods, env), false);
  const p = e.pt;
  switch (g.kind) {
    case "create": {
      const cur = clampToClip(p, env);
      const draft = find(s, g.id);
      if (!draft) return done({ ...s, gesture: null });
      if (g.held) {
        // Space held: the pointer carries the whole draft
        const dx = p[0] - g.held[0],
          dy = p[1] - g.held[1];
        const start: Pt = [g.start[0] + dx, g.start[1] + dy];
        const at: Pt = [g.cur[0] + dx, g.cur[1] + dy];
        return done({ ...withObjects(s, replaceObj(s.doc.objects, translate(draft, dx, dy))), gesture: { ...g, start, cur: at, held: p } });
      }
      const travel = Math.max(g.travel, dist(cur, g.start) * env.scale);
      const next = update(draft, g.start, cur, e.mods, { unit: s.doc.unit, scale: env.scale }, g.straight);
      return done({ ...withObjects(s, replaceObj(s.doc.objects, next)), gesture: { ...g, cur, travel } });
    }
    case "textPlace": {
      const cur = clampToClip(p, env);
      return done({ ...s, gesture: { ...g, cur, travel: Math.max(g.travel, dist(cur, g.start) * env.scale) } });
    }
    case "move": {
      const [dx, dy] = axisLock(p[0] - g.start[0], p[1] - g.start[1], e.mods.shift);
      const travel = Math.max(g.travel, dist(p, g.start) * env.scale);
      if (travel < DRAG_PX) return done({ ...s, gesture: { ...g, travel } });
      return done({ ...withObjects(s, moveObjects(g.origin, new Set(g.ids), dx, dy)), gesture: { ...g, travel } });
    }
    case "resize": {
      const travel = Math.max(g.travel, dist(p, g.start) * env.scale);
      if (travel < DRAG_PX) return done({ ...s, gesture: { ...g, travel } });
      const next = resizeObject(g.orig, g.handle, g.start, p, e.mods, s.doc.unit, env.measure);
      return done({ ...withObjects(s, replaceObj(s.doc.objects, next)), gesture: { ...g, travel } });
    }
    case "marquee": {
      const r = rectFrom(g.start, p);
      const picked = inMarquee(s.doc.objects, r, hitEnv(s, env));
      return done({ ...s, sel: [...new Set([...g.base, ...picked])], gesture: { ...g, cur: p } });
    }
    case "crop": {
      const crop = dragCrop(g.orig, g.grip, g.start, p, s.doc.w, s.doc.h, e.mods, Math.max(1, 8 / env.scale));
      return done({ ...s, crop });
    }
  }
}

function onUp(s0: EdState, e: PointerIn, env: Env): Result {
  const r = finishGesture(s0, e, env);
  // what is under the pointer now (after a move / an Alt-copy the old hover outline was stale)
  return r.handled ? { ...r, state: updateHover(r.state, e.pt, e.mods, env) } : r;
}

function finishGesture(s0: EdState, e: PointerIn, env: Env): Result {
  const s: EdState = { ...s0, pointer: e.pt, mods: e.mods };
  const g = s.gesture;
  if (!g) return done(s, false);
  const base: EdState = { ...s, gesture: null };
  switch (g.kind) {
    case "create": {
      const draft = find(s, g.id);
      const kept = draft ? finish(draft, g.travel, { unit: s.doc.unit, scale: env.scale }, clampToClip(e.pt, env)) : null;
      if (!kept) return done(withObjects(base, g.before.objects));
      const next = withObjects(base, replaceObj(s.doc.objects, kept));
      return done({ ...next, last: kept.id, hist: record(s.hist, g.before, null, e.time) });
    }
    case "textPlace": {
      const style = s.defaults.tools.text;
      const fontSize = FONT_SIZES[style.size - 1];
      const px = fontSize * s.doc.unit;
      const pad = textPadding(style.textStyle === "badge" ? "badge" : "text", px);
      const block = g.travel >= CLICK_PX;
      if (g.ends && !block) return done(base);
      const r = rectFrom(g.start, g.cur);
      const at: Pt = block ? [r.x, r.y] : [g.start[0] - pad.x, g.start[1] - (px * TEXT_LINE_HEIGHT) / 2 - pad.y];
      const width = block ? Math.max(r.w, pad.x * 2 + px) : null;
      const o: TextObj = { id: newId(), color: style.color, kind: "text", at, width, text: "", fontSize, style: style.textStyle };
      const before = snapOf(s.doc);
      const next = withObjects(base, insertObj(s.doc.objects, o));
      return done({ ...next, text: { id: o.id, isNew: true, before } });
    }
    case "move": {
      if (g.travel < DRAG_PX) {
        // Alt-click without a drag: drop the copies again
        if (g.origin !== g.before.objects) return done({ ...withObjects(base, g.before.objects), sel: [] });
        // a click on one member of a multi-selection selects just it
        return done({ ...base, sel: !e.mods.shift && s.sel.length > 1 ? [g.pressed] : s.sel });
      }
      return done({ ...base, hist: record(s.hist, g.before, null, e.time) });
    }
    case "resize": {
      const changed = find(s, g.id) !== g.orig;
      return done(changed ? { ...base, hist: record(s.hist, g.before, null, e.time) } : base);
    }
    case "marquee":
      return done(base);
    case "crop":
      return done(base);
  }
}

const DRAG_ONLY: ReadonlySet<ToolId> = new Set<ToolId>(["arrow", "line", "rect", "ellipse", "marker", "redact", "spotlight"]);

function onDbl(s: EdState, e: PointerIn, env: Env): Result {
  if (s.text || s.gesture) return done(s, false);
  if (selecting(s, e.mods)) {
    const hit = topHit(s.doc.objects, e.pt, hitEnv(s, env));
    if (hit?.kind === "text") return done(startTextEdit(s, hit));
    if (!hit && env.mode === "overlay" && env.intents && s.tool === "select") return done(s, true, { intent: "done" });
    return done(s, false);
  }
  // tools whose click creates nothing: a double click on a text edits it, as everywhere else
  if (DRAG_ONLY.has(s.tool)) {
    const hit = topHit(s.doc.objects, e.pt, hitEnv(s, env));
    if (hit?.kind === "text") return done(startTextEdit(s, hit));
  }
  return done(s, s.tool === "text");
}

// ── keyboard ─────────────────────────────────────────────────────────────────

const TOOL_KEYS: Record<string, ToolId> = {
  KeyV: "select",
  KeyA: "arrow",
  KeyL: "line",
  KeyR: "rect",
  KeyE: "ellipse",
  KeyO: "ellipse",
  KeyP: "pen",
  KeyD: "pen",
  KeyH: "marker",
  KeyT: "text",
  KeyN: "counter",
  KeyB: "redact",
  KeyS: "spotlight",
  KeyC: "crop",
  KeyI: "eyedropper",
};

/** Shift + tool key: the tool's next variant. */
const VARIANTS: Partial<Record<ToolId, { prop: StyleProp; list: readonly string[] }>> = {
  arrow: { prop: "arrowStyle", list: ["straight", "curved", "double"] },
  text: { prop: "textStyle", list: ["plain", "badge"] },
  redact: { prop: "redactMode", list: ["solid", "pixelate", "blur"] },
  spotlight: { prop: "spotShape", list: ["rect", "ellipse"] },
};

const DIGIT = /^(?:Digit|Numpad)(\d)$/;

function intent(s: EdState, env: Env, i: EditorIntent): Result {
  return env.intents ? done(s, true, { intent: i }) : done(s, false);
}

function onKey(s: EdState, k: KeyIn, env: Env): Result {
  // rule 12: nothing reaches the editor while text is typed or an IME composes (the text
  // field stops its own keys; this is the safety net). Esc goes through escape().
  if (k.code === "Escape") return done(s, false);
  if (s.text || k.composing) return done(s, true);
  const ctrl = k.ctrl;
  if (s.gesture) {
    if (ctrl && k.code === "KeyZ") return done(cancelGesture(s));
    return done(s, true);
  }
  if (ctrl && !k.alt) {
    switch (k.code) {
      case "KeyZ":
        return done(k.shift ? doRedo(s) : doUndo(s));
      case "KeyY":
        return done(doRedo(s));
      case "KeyA":
        return done({ ...setTool(s, "select", env), sel: s.doc.objects.map((o) => o.id) });
      case "KeyD": {
        const ids = acting(s);
        if (!ids.length) return done(s, true);
        const off = 10 * s.doc.unit;
        const before = snapOf(s.doc);
        const d = duplicate(s.doc.objects, new Set(ids), off, off);
        return done({ ...withObjects(s, d.objects), ...retarget(s, d.ids), hist: record(s.hist, before, null, k.time) });
      }
      case "BracketRight":
      case "BracketLeft": {
        const ids = acting(s);
        if (!ids.length) return done(s, true);
        const dir: ZDir = k.code === "BracketRight" ? (k.shift ? "top" : "up") : k.shift ? "bottom" : "down";
        const objects = zorder(s.doc.objects, new Set(ids), dir);
        const moved = objects.some((o, i) => o !== s.doc.objects[i]);
        return done(moved ? { ...withObjects(s, objects), hist: record(s.hist, snapOf(s.doc), null, k.time) } : s);
      }
      case "KeyC":
        // the picture always goes to the clipboard; selected objects are also remembered, so
        // Ctrl+V in the editor brings them back as objects
        return intent(s.sel.length ? { ...s, board: { objects: targets(s), time: k.time } } : s, env, "copy");
      case "KeyS":
        return intent(s, env, k.shift ? "save_as" : "save");
      case "KeyP":
        return intent(s, env, "pin");
      case "KeyW":
        return intent(s, env, "close");
      case "Digit0":
      case "Numpad0":
        return env.mode === "window" ? done(s, true, { effect: { type: "view", action: "fit" } }) : done(s, false);
      case "Digit1":
      case "Numpad1":
        return env.mode === "window" ? done(s, true, { effect: { type: "view", action: "actual" } }) : done(s, false);
      case "Equal":
      case "NumpadAdd":
        return env.mode === "window" ? done(s, true, { effect: { type: "view", action: "in" } }) : done(s, false);
      case "Minus":
      case "NumpadSubtract":
        return env.mode === "window" ? done(s, true, { effect: { type: "view", action: "out" } }) : done(s, false);
      default:
        return done(s, false); // Ctrl+V reaches the page as a `paste` event
    }
  }
  if (k.alt || ctrl) return done(s, false);

  const code = k.code;
  if (k.shift && code === "Slash") return done(s, true, { effect: { type: "cheatsheet" } });
  const digit = DIGIT.exec(code);
  if (digit) {
    const d = Number(digit[1]);
    if (k.shift && d >= 1 && d <= 8) return done(setProp(s, "color", PRESETS[d - 1], k.time));
    // a digit on one selected counter sets its number ("1", "2" typed quickly → 12)
    const one = s.sel.length === 1 ? find(s, s.sel[0]) : undefined;
    if (!k.shift && one?.kind === "counter") {
      const buf = s.digits && s.digits.id === one.id && k.time - s.digits.time < 1000 ? (s.digits.buf + d).slice(-3) : String(d);
      const n = Number(buf);
      const before = snapOf(s.doc);
      const next = withObjects(s, replaceObj(s.doc.objects, { ...one, n }));
      return done({ ...next, digits: { id: one.id, buf, time: k.time }, hist: record(s.hist, before, `num:${one.id}`, k.time) });
    }
    if (!k.shift && d >= 1 && d <= 5) return done(setProp(s, "size", d as Size, k.time));
    return done(s, false);
  }
  if (code === "BracketLeft" || code === "BracketRight") {
    const cur = currentStyle(s);
    if (!cur) return done(s, true);
    const size = Math.max(1, Math.min(5, cur.size + (code === "BracketRight" ? 1 : -1))) as Size;
    return done(size === cur.size ? s : setProp(s, "size", size, k.time));
  }
  if (code === "Enter" || code === "NumpadEnter") {
    if (s.tool === "crop") return done(applyCrop(s, k.time));
    const one = s.sel.length === 1 ? find(s, s.sel[0]) : undefined;
    if (one?.kind === "text") return done(startTextEdit(s, one));
    return intent(s, env, "done");
  }
  if (code === "Delete" || code === "Backspace") {
    if (!acting(s).length) return done(s, false);
    return done(deleteActing(s, k.time));
  }
  if (code.startsWith("Arrow")) {
    const ids = acting(s);
    if (!ids.length) return done(s, false);
    const step = k.shift ? 10 : 1;
    const dx = code === "ArrowLeft" ? -step : code === "ArrowRight" ? step : 0;
    const dy = code === "ArrowUp" ? -step : code === "ArrowDown" ? step : 0;
    const before = snapOf(s.doc);
    const next = withObjects(s, moveObjects(s.doc.objects, new Set(ids), dx, dy));
    return done({ ...next, hist: record(s.hist, before, `nudge:${ids.join(",")}`, k.time) });
  }
  if (code === "Space") return done(s, env.mode === "window");
  if (code === "KeyF") {
    const cur = currentStyle(s);
    if (!cur || !propsFor(s).includes("fill")) return done(s, false);
    return done(setProp(s, "fill", !cur.fill, k.time));
  }
  const tool = TOOL_KEYS[code];
  if (tool) {
    if (tool === "crop" && env.mode !== "window") return done(s, false);
    if (k.shift && VARIANTS[tool]) {
      const v = VARIANTS[tool]!;
      let next = s.tool === tool ? s : setTool(s, tool, env);
      const cur = currentStyle(next) ?? next.defaults.tools[tool as StyleTool];
      next = setProp(next, v.prop, cycle(v.list, cur[v.prop] as string) as ToolStyle[StyleProp], k.time);
      return done(next);
    }
    if (k.shift) return done(s, false);
    return done(setTool(s, tool, env));
  }
  return done(s, false);
}

function doUndo(s: EdState): EdState {
  if (s.gesture) return cancelGesture(s);
  // a crop drawn but not applied is the latest thing done: it goes first
  if (pendingCrop(s)) return { ...s, crop: s.doc.crop ?? fullRect(s.doc.w, s.doc.h), hoverHandle: null };
  const r = histUndo(s.hist, snapOf(s.doc));
  if (!r) return s;
  return restore(s, r.snap, r.history);
}

function doRedo(s: EdState): EdState {
  const r = histRedo(s.hist, snapOf(s.doc));
  if (!r) return s;
  return restore(s, r.snap, r.history);
}

function restore(s: EdState, snap: Snap, hist: History): EdState {
  const ids = new Set(snap.objects.map((o) => o.id));
  return {
    ...s,
    doc: { ...s.doc, objects: snap.objects, crop: snap.crop },
    hist,
    sel: s.sel.filter((id) => ids.has(id)),
    last: null,
    hover: null,
    hoverHandle: null,
    crop: s.tool === "crop" ? (snap.crop ?? fullRect(s.doc.w, s.doc.h)) : s.crop,
  };
}

function deleteActing(s: EdState, time: number): EdState {
  const before = snapOf(s.doc);
  const next = withObjects(s, remove(s.doc.objects, new Set(acting(s))));
  return { ...next, sel: [], last: null, hover: null, hoverHandle: null, hist: record(s.hist, before, null, time) };
}

function applyCrop(s: EdState, time: number): EdState {
  const r = s.crop;
  const crop = !r || isFull(r, s.doc.w, s.doc.h) ? null : r;
  const same = !pendingCrop(s);
  let next: EdState = { ...s, tool: s.prevTool, crop: null, hover: null, hoverHandle: null };
  if (!same) next = { ...next, doc: { ...s.doc, crop }, hist: record(s.hist, snapOf(s.doc), null, time) };
  return next;
}

/** One step of the Esc ladder (SPEC §9.2): gesture → text → crop → selection → Select tool.
 *  `handled: false` — nothing left to unwind (the host decides about closing). */
export function escapeStep(s: EdState, env: Env): Result {
  if (s.gesture) return done(cancelGesture(s));
  if (s.text) return done(commitText(s, env));
  if (s.tool === "crop") return done({ ...s, tool: s.prevTool, crop: null, hoverHandle: null });
  if (s.sel.length) return done({ ...s, sel: [], last: null, digits: null });
  const cleared = { ...s, last: null };
  if (s.tool !== "select") return done({ ...cleared, tool: "select", hover: null, hoverHandle: null });
  return done(cleared, false);
}

// ── DOM helpers (pure; Editor.svelte and TextInput.svelte call them) ─────────

/**
 * A right button pressed WHILE another is held. Pointer Events fire no second `pointerdown` for
 * a chorded press — only a `pointermove` with `button === 2` and bit 2 in `buttons` — so the
 * "right click cancels the object being drawn" rule (SPEC §9.2) has to look at moves.
 */
export function secondaryPress(e: { button: number; buttons: number }): boolean {
  return e.button === 2 && (e.buttons & 2) !== 0;
}

/** What a key pressed in the text field means (rule 8, rule 12). */
export type TextKey = "ime" | "escape" | "commit" | "action" | "browser" | "type";

/**
 * Keys typed into a text object's field. `ime` — an IME is composing: the IME owns the key, Esc
 * included (it cancels the composition, not the text). `escape` — travels on to the host
 * (`escape()` finishes the text). `commit` — Ctrl+Enter. `action` — Ctrl+S / Ctrl+Shift+S /
 * Ctrl+P / Ctrl+W: finish the text, then the editor runs the shortcut as usual. `browser` — a
 * WebView2 accelerator (F5 / Ctrl+R reload the window and lose the drawing, Ctrl+P prints…):
 * swallowed. `type` — an ordinary key, it stays in the field.
 */
export function textKey(e: BrowserKeyInput & { isComposing: boolean; keyCode: number }): TextKey {
  if (e.isComposing || e.keyCode === 229) return "ime";
  if (e.code === "Escape") return "escape";
  const ctrl = (e.ctrlKey || e.metaKey) && !e.altKey;
  if (ctrl && (e.code === "Enter" || e.code === "NumpadEnter")) return "commit";
  if (ctrl && (e.code === "KeyS" || (!e.shiftKey && (e.code === "KeyP" || e.code === "KeyW")))) return "action";
  if (isBrowserShortcut(e, { find: true })) return "browser";
  return "type";
}

// ── the dispatcher ───────────────────────────────────────────────────────────

export function dispatch(s: EdState, e: EdEvent, env: Env): Result {
  switch (e.type) {
    case "down":
      return onDown(s, e, env);
    case "move":
      return onMove(s, e, env);
    case "up":
      return onUp(s, e, env);
    case "dbl":
      return onDbl(s, e, env);
    case "cancel":
      return done(cancelGesture(s));
    case "mods": {
      const next = { ...s, mods: e.mods };
      if (!s.pointer) return done(next, false);
      if (s.gesture) return onMove(next, { pt: s.pointer, button: 0, mods: e.mods, time: 0 }, env);
      return done(updateHover(next, s.pointer, e.mods, env), false);
    }
    case "key":
      return onKey(s, e, env);
    case "escape":
      return escapeStep(s, env);
    case "tool":
      return done(setTool(s, e.tool, env));
    case "prop":
      return done(s.text ? setTextProp(s, e.prop, e.value, e.recent ?? true) : setProp(s, e.prop, e.value, e.time, e.recent ?? true));
    case "undo":
      return done(doUndo(commitText(s, env)));
    case "redo":
      return done(doRedo(commitText(s, env)));
    case "text": {
      if (!s.text) return done(s, false);
      const o = find(s, s.text.id);
      if (!o || o.kind !== "text") return done(s, false);
      return done(withObjects(s, replaceObj(s.doc.objects, { ...o, text: e.value })));
    }
    case "textCommit":
      return done(commitText(s, env));
    case "settle": {
      const s1 = cancelGesture(commitText(s, env));
      return done(pendingCrop(s1) ? applyCrop(s1, 0) : s1);
    }
    case "hold": {
      const g = s.gesture;
      if (g?.kind !== "create" || !s.pointer || !!g.held === e.on) return done(s, g?.kind === "create");
      return done({ ...s, gesture: { ...g, held: e.on ? s.pointer : null } });
    }
    case "pasteObjects": {
      if (!s.board) return done(s, false);
      const s1 = setTool(s, s.tool === "crop" ? s.prevTool : s.tool, env);
      const off = 10 * s.doc.unit;
      // each paste steps further, so repeated pastes don't pile up in one spot
      const copies = s.board.objects.map((o) => ({ ...translate(o, off, off), id: newId() }) as EdObject);
      const objects = copies.reduce(insertObj, s1.doc.objects);
      return done({
        ...withObjects(s1, objects),
        sel: copies.map((o) => o.id),
        last: null,
        board: { objects: copies, time: s.board.time },
        hist: record(s1.hist, snapOf(s1.doc), null, e.time),
      });
    }
    case "restore":
      return done({ ...s, doc: { ...s.doc, objects: e.snap.objects, crop: e.snap.crop }, sel: [], last: null, hist: record(s.hist, snapOf(s.doc), null, 0) });
    case "image": {
      const s1 = cancelGesture(commitText(s, env));
      const o: ImageObj = { id: newId(), kind: "image", r: e.box, src: e.src };
      const before = snapOf(s1.doc);
      const next = withObjects(s1, insertObj(s1.doc.objects, o));
      return done({ ...next, sel: [], last: o.id, hist: record(s1.hist, before, null, e.time) });
    }
    case "selectAll":
      return done({ ...setTool(s, "select", env), sel: s.doc.objects.map((o) => o.id) });
    case "delete":
      return acting(s).length ? done(deleteActing(s, e.time)) : done(s, false);
    case "saved":
      return done({ ...s, baseline: e.doc ? { objects: e.doc.objects as EdObject[], crop: e.doc.crop } : snapOf(s.doc) });
  }
}
