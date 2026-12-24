// Magnetic edges, exact size and proportions of the capture overlay (ARCHITECTURE §18.7, v1.3).
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const m = await importTs("src/windows/capture/magnet.ts");
const g = await importTs("src/windows/capture/geometry.ts");
const d = await importTs("src/windows/capture/dock.ts");

const F = { w: 1920, h: 1080 };
const top = { x: 600, y: 100, w: 400, h: 300, children: [] };
const under = { x: 200, y: 200, w: 600, h: 500, children: [{ x: 200, y: 240, w: 150, h: 460 }] };
const wins = [top, under];
const at = (x, y, reach = 5) => m.magnet(wins, { x, y }, reach, F);

test("an edge within reach catches, each axis on its own; a corner — on both", () => {
  assert.deepEqual(at(203, 500).point, { x: 200, y: 500 });
  assert.deepEqual(at(206, 500).point, { x: 206, y: 500 }, "a near miss stays where it is");
  assert.deepEqual(at(997, 403).point, { x: 1000, y: 400 }, "bottom right corner, also from just outside");
  assert.deepEqual(at(997, 250).x, { at: 1000, from: 100, to: 400 }, "the guide spans the window's side");
});

test("only what is visible catches: a border under another window does not", () => {
  assert.equal(at(801, 300).x, null, "the lower window's right side is covered there");
  assert.equal(at(801, 500).point.x, 800, "below the upper window it is in sight");
  assert.equal(at(700, 201).y, null, "its top side is covered there too");
});

test("panes inside a window and the monitor's own edges catch", () => {
  assert.equal(at(352, 500).point.x, 350);
  assert.equal(at(300, 238).point.y, 240);
  assert.deepEqual(at(3, 1078).point, { x: 0, y: 1080 });
});

test("far along the line nothing catches: the edge has to be at the pointer", () => {
  assert.equal(at(1000, 900).x, null);
});

test("a handle catches only on the axes it moves", () => {
  const c = m.magnetHandle(wins, "e", { x: 997, y: 0 }, { x: 1003, y: 398 }, 5, F);
  assert.deepEqual(c.point, { x: 1000, y: 0 });
  assert.equal(c.y, null);
  assert.deepEqual(m.magnetHandle(wins, "se", { x: 997, y: 398 }, { x: 1003, y: 405 }, 5, F).point, { x: 1000, y: 400 });
});

test("the exact size keeps the corner, steps back at the monitor's edge, never leaves it", () => {
  const r = { x: 100, y: 100, w: 50, h: 50 };
  assert.deepEqual(g.sizeTo(r, { w: 1280 }, F), { x: 100, y: 100, w: 1280, h: 50 });
  assert.deepEqual(g.sizeTo({ ...r, x: 1800 }, { w: 400 }, F), { x: 1520, y: 100, w: 400, h: 50 });
  assert.deepEqual(g.sizeTo(r, { w: 99999, h: 0 }, F), { x: 0, y: 100, w: 1920, h: 1 });
});

test("proportions: same middle, same area, no drift when switching; scaled down to fit", () => {
  const r = { x: 400, y: 300, w: 800, h: 450 };
  const sq = g.ratioTo(r, 1, F);
  assert.deepEqual(sq, { x: 500, y: 225, w: 600, h: 600 });
  assert.ok(g.hasRatio(sq, 1) && !g.hasRatio(sq, 4 / 3));
  assert.deepEqual(g.ratioTo(sq, 16 / 9, F), r, "there and back");
  const tall = g.ratioTo({ x: 0, y: 0, w: 1920, h: 1080 }, 9 / 16, F);
  assert.ok(tall.h === 1080 && tall.w === 608 && g.hasRatio(tall, 9 / 16));
});

test("the size popover: above the chip, below it without room, inside the monitor", () => {
  const box = { w: 220, h: 86 };
  assert.deepEqual(d.placeSizer({ x: 300, y: 400, w: 90, h: 24 }, box, F), { x: 300, y: 308 });
  assert.deepEqual(d.placeSizer({ x: 1850, y: 20, w: 62, h: 24 }, box, F), { x: 1692, y: 50 });
});
