// Cursors that preview what a press leaves (src/lib/editor/cursors.ts).
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const { nibCursor } = await importTs("src/lib/editor/cursors.ts");
const D = await importTs("src/lib/editor/doc.ts");

const parse = (css) => {
  const m = /^url\("data:image\/svg\+xml,([^"]+)"\) (\d+) (\d+), crosshair$/.exec(css);
  assert.ok(m, css);
  const svg = decodeURIComponent(m[1]);
  return { svg, size: Number(/width="(\d+)"/.exec(svg)[1]), hot: [Number(m[2]), Number(m[3])] };
};

test("pencil and marker: the real colour and thickness, the hot spot in the middle, within Chromium's limit", () => {
  for (const kind of ["pen", "marker"]) {
    for (const width of [0.5, 5, 20, 48, 500]) {
      const { svg, size, hot } = parse(nibCursor({ kind, color: "#ffcc00", width }));
      assert.ok(svg.includes("#ffcc00"));
      assert.ok(size >= 11 && size <= 128, `${kind} ${width}: ${size}`);
      assert.ok(hot.every((h) => Math.abs(h - size / 2) <= 0.5));
    }
  }
  assert.ok(parse(nibCursor({ kind: "pen", color: "#000000", width: 12 })).svg.includes('r="6"'));
});

test("number: shows the one that comes next, readable on its colour", () => {
  const { svg } = parse(nibCursor({ kind: "number", color: "#ffffff", radius: 15, n: 12 }));
  assert.match(svg, />12<\/text>/);
  assert.match(svg, /fill="#000000"/, "dark digits on a light plate");
  const counter = (id, n = null) => ({ id, kind: "counter", color: "#ff3b30", at: [0, 0], n, size: 3 });
  assert.equal(D.nextNumber([]), 1);
  assert.equal(D.nextNumber([counter("a"), counter("b")]), 3);
  assert.equal(D.nextNumber([counter("a", 7)]), 8);
});

test("eyedropper: the hot spot is the tip", () => {
  assert.deepEqual(parse(nibCursor({ kind: "eyedropper" })).hot, [4, 20]);
});
