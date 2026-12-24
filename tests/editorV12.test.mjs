// v1.2 round of the annotation editor (SPEC §9.3): adjusting what was just drawn without leaving
// the tool, nothing silently lost (crop, text, edits during a save), no false "unsaved".
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const I = await importTs("src/lib/editor/interaction.ts", "src/lib/editor/doc.ts", "src/lib/editor/defaults.ts", "src/lib/editor/hit.ts");
const X = await importTs("src/lib/editor/render.ts");

const measure = (text, size) => (Array.from(text).length * size) / 2;
const env = (over = {}) => ({ mode: "window", scale: 1, measure, clip: null, intents: true, ...over });
const NO = { shift: false, ctrl: false, alt: false };
const CTRL = { ...NO, ctrl: true };
let clock = 10_000;
const ptr = (type, x, y, mods = {}, button = 0) => ({ type, pt: [x, y], button, mods: { ...NO, ...mods }, time: (clock += 16) });
const down = (x, y, m, b) => ptr("down", x, y, m, b);
const move = (x, y, m) => ptr("move", x, y, m);
const up = (x, y, m) => ptr("up", x, y, m);
const drag = (x0, y0, x1, y1, m = {}) => [down(x0, y0, m), move((x0 + x1) / 2, (y0 + y1) / 2, m), move(x1, y1, m), up(x1, y1, m)];
const key = (code, m = {}) => ({ type: "key", code, ctrl: false, shift: false, alt: false, repeat: false, composing: false, time: (clock += 1000), ...m });
const fresh = (tool = "rect", w = 800, h = 600) => I.createState(I.emptyDoc(w, h, 1), I.factoryDefaults(), tool);
function run(s, events, e = env()) {
  let r = { state: s, handled: false };
  for (const ev of events.flat()) r = I.dispatch(r.state, ev, e);
  return Object.assign(r.state, { $last: r });
}

test("the object just drawn: Delete, arrows and Ctrl+D act on it with the drawing tool still active", () => {
  let s = run(fresh("rect"), [drag(100, 100, 200, 200), key("ArrowRight", { shift: true })]);
  assert.equal(s.doc.objects[0].r.x, 110);
  s = run(s, [key("KeyD", { ctrl: true })]);
  assert.equal(s.doc.objects.length, 2);
  assert.deepEqual([s.tool, s.sel, s.last], ["rect", [], s.doc.objects[1].id], "the copy is now the last object; no frame appears");
  s = run(s, [key("Delete")]);
  assert.equal(s.doc.objects.length, 1, "the copy is gone, the first stays");
  assert.equal(run(s, [key("Delete")]).$last.handled, false, "nothing was drawn after it: nothing to delete");
  assert.equal(run(s, [key("KeyZ", { ctrl: true })]).doc.objects.length, 2);
});

test("Ctrl shows handles of the object just drawn; drag one, let go of Ctrl, draw on", () => {
  let s = run(fresh("rect"), drag(100, 100, 300, 300));
  assert.deepEqual(I.shownSel(s), [], "rule 3: no frame around a new object");
  s = run(s, [{ type: "mods", mods: CTRL }]);
  assert.deepEqual(I.shownSel(s), [s.doc.objects[0].id]);
  s = run(s, drag(300, 300, 340, 360, CTRL));
  assert.deepEqual(s.doc.objects[0].r, { x: 100, y: 100, w: 240, h: 260 });
  s = run(s, [{ type: "mods", mods: NO }]);
  assert.deepEqual(I.shownSel(s), [], "Ctrl released: no frame left over");
  s = run(s, drag(340, 360, 400, 400));
  assert.equal(s.doc.objects.length, 2, "rule 1 holds: the same spot without Ctrl is a new rectangle");
});

test("a shaky click selects and moves nothing: no step, not unsaved", () => {
  let s = run(fresh("rect"), [drag(100, 100, 300, 300), { type: "saved" }, { type: "tool", tool: "select" }]);
  const steps = s.hist.past.length;
  s = run(s, [down(100, 160), move(101, 161), move(102, 160), up(102, 160)]);
  assert.equal(s.sel.length, 1);
  assert.equal(s.doc.objects[0].r.x, 100);
  s = run(s, [down(300, 300), move(300, 300), up(300, 300)]); // on a handle
  assert.equal(s.hist.past.length, steps);
  assert.equal(I.isDirty(s), false);
});

test("an opened and abandoned text field is not a change; retyping the same text isn't either", () => {
  let s = run(fresh("text"), [down(100, 100), up(100, 100)]);
  assert.equal(I.isDirty(s), false, "an empty field");
  s = run(s, [{ type: "escape" }]);
  assert.equal(I.isDirty(s), false);
  s = run(s, [down(100, 100), up(100, 100), { type: "text", value: "abc" }, { type: "escape" }, { type: "saved" }]);
  const steps = s.hist.past.length;
  s = run(s, [down(105, 100), up(105, 100), { type: "text", value: "abcd" }]);
  assert.equal(I.isDirty(s), true);
  s = run(s, [{ type: "text", value: "abc" }, { type: "escape" }]);
  assert.equal(I.isDirty(s), false);
  assert.equal(s.hist.past.length, steps);
});

test("text typed past the edge slides back inside; wider than the picture — wraps", () => {
  let s = run(fresh("text", 400, 300), [down(380, 290), up(380, 290), { type: "text", value: "to the right" }, { type: "escape" }]);
  let b = I.bounds(s.doc.objects[0], { unit: 1, measure });
  assert.ok(b.x >= 0 && b.x + b.w <= 400 && b.y + b.h <= 300, JSON.stringify(b));
  s = run(fresh("text", 200, 300), [down(20, 20), up(20, 20), { type: "text", value: "a rather long line of words" }, { type: "escape" }]);
  b = I.bounds(s.doc.objects[0], { unit: 1, measure });
  assert.ok(b.x >= 0 && b.x + b.w <= 200 && s.doc.objects[0].width === 200, JSON.stringify(b));
  s = run(fresh("text"), [down(20, 20), up(20, 20), { type: "text", value: "fits" }]);
  const at = s.doc.objects[0].at;
  assert.deepEqual(run(s, [{ type: "escape" }]).doc.objects[0].at, at, "one that fits never moves");
});

test("a click outside with an EMPTY field moves the field there", () => {
  const s = run(fresh("text"), [down(100, 100), up(100, 100), down(300, 300), up(300, 300)]);
  assert.ok(s.text);
  assert.equal(s.doc.objects.length, 1);
});

test("a double click on a text edits it with a shape tool too", () => {
  let s = run(fresh("text"), [down(100, 100), up(100, 100), { type: "text", value: "label" }, { type: "escape" }, { type: "tool", tool: "arrow" }]);
  s = run(s, [down(110, 100), up(110, 100), down(110, 100), up(110, 100), ptr("dbl", 110, 100)]);
  assert.equal(s.text?.id, s.doc.objects[0].id);
  assert.equal(s.doc.objects.length, 1);
});

test("a drawn crop isn't lost without Enter: Done and a tool change apply it, Esc drops it, Ctrl+Z takes it back", () => {
  const drawn = run(fresh("arrow"), [{ type: "tool", tool: "crop" }, drag(100, 100, 300, 250)]);
  const want = { x: 100, y: 100, w: 200, h: 150 };
  assert.equal(I.isDirty(drawn), true);
  assert.deepEqual(run(drawn, [{ type: "settle" }]).doc.crop, want);
  const t = run(drawn, [{ type: "tool", tool: "text" }]);
  assert.deepEqual([t.doc.crop, t.tool], [want, "text"]);
  assert.equal(run(t, [{ type: "undo" }]).doc.crop, null);
  assert.equal(run(drawn, [{ type: "escape" }]).doc.crop, null);
  const z = run(drawn, [key("KeyZ", { ctrl: true })]);
  assert.deepEqual([z.crop, z.tool, I.isDirty(z)], [{ x: 0, y: 0, w: 800, h: 600 }, "crop", false]);
  assert.equal(I.isDirty(run(fresh("arrow"), [{ type: "tool", tool: "crop" }])), false, "just opening the tool changes nothing");
});

test("Space while drawing carries the object; letting go resumes its size", () => {
  const s = run(fresh("rect"), [down(100, 100), move(200, 200), { type: "hold", on: true }, move(250, 230), { type: "hold", on: false }, move(300, 300), up(300, 300)]);
  assert.deepEqual(s.doc.objects[0].r, { x: 150, y: 130, w: 150, h: 170 });
  assert.equal(s.hist.past.length, 1);
  assert.equal(run(fresh("rect"), [{ type: "hold", on: true }]).$last.handled, false, "at rest Space is the host's (pan)");
});

test("Ctrl+C with a selection: the picture for other apps AND the objects for Ctrl+V here", () => {
  let s = run(fresh("rect"), [drag(100, 100, 200, 200), key("KeyA", { ctrl: true }), key("KeyC", { ctrl: true })]);
  assert.equal(s.$last.intent, "copy");
  s = run(s, [{ type: "pasteObjects", time: 1 }, { type: "pasteObjects", time: 2 }]);
  assert.deepEqual(s.doc.objects.map((o) => o.r.x), [100, 110, 120]);
  assert.deepEqual(s.sel, [s.doc.objects[2].id]);
  assert.equal(new Set(s.doc.objects.map((o) => o.id)).size, 3);
  assert.equal(run(fresh("rect"), [{ type: "pasteObjects", time: 1 }]).$last.handled, false);
});

test("a save marks only what was saved: edits made while it ran stay unsaved", () => {
  let s = run(fresh("rect"), drag(100, 100, 200, 200));
  const sent = s.doc;
  s = run(s, [drag(300, 300, 400, 400), { type: "saved", doc: sent }]);
  assert.equal(I.isDirty(s), true);
  assert.equal(I.isDirty(run(s, [{ type: "undo" }])), false);
});

test("restored work is one step over the stored document", () => {
  const work = run(fresh("rect"), [drag(100, 100, 200, 200), drag(300, 300, 400, 400)]).doc;
  const s = run(fresh("rect"), [{ type: "restore", snap: { objects: work.objects, crop: null } }]);
  assert.equal(s.doc.objects.length, 2);
  assert.equal(I.isDirty(s), true);
  assert.equal(I.isDirty(run(s, [{ type: "undo" }])), false);
});

test("what a gesture can't change is painted once: everything under the live object; a spotlight reaches down to the dimming", () => {
  const o = (id, kind) => ({ id, kind });
  const list = [o("h1", "redact"), o("h2", "redact"), o("s1", "spotlight"), o("s2", "spotlight"), o("a", "arrow"), o("b", "arrow"), o("n", "counter")];
  assert.equal(X.stillCount(list, new Set(["b"])), 5);
  assert.equal(X.stillCount(list, new Set(["s2"])), 2);
  assert.equal(X.stillCount(list, new Set(["h2"])), 1);
  assert.equal(X.stillCount(list, new Set()), 7);
});
