// The motion primitives of the dictation overlay: timing measured on the reference, continuity.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const m = await importTs("src/lib/overlay/motion.ts");
const near = (a, b, by, what) => assert.ok(Math.abs(a - b) <= by, `${what ?? ""} ${a} ≠ ${b}`);

test("the capsule opens like the reference at any frame rate", () => {
  const at = (hz, ms) => {
    const s = new m.Spring(44, 268, 27);
    s.target = 400;
    let top = 0;
    for (let i = 0; i < Math.round((ms / 1000) * hz); i++) top = Math.max(top, s.step(1 / hz));
    return { value: s.value, top, still: s.still };
  };
  for (const hz of [30, 60, 144]) {
    near(at(hz, 100).value, 245, 10, `${hz} Hz, 100 ms`);
    near(at(hz, 200).value, 374, 5, `${hz} Hz, 200 ms`);
    const end = at(hz, 900);
    assert.ok(end.still && end.value === 400);
    assert.ok(end.top > 400.5 && end.top < 405, `overshoot ${end.top}`);
  }
});

test("a new target keeps position and speed", () => {
  const s = new m.Spring(0, 281, 33.5);
  s.target = 100;
  for (let i = 0; i < 6; i++) s.step(1 / 60);
  const { value, speed } = s;
  s.target = 160;
  assert.deepEqual([s.value, s.speed], [value, speed]);
  let last = value;
  for (let i = 0; i < 120; i++) {
    const next = s.step(1 / 60);
    assert.ok(next >= last - 1e-6 && next <= 160.05, "no way back, no overshoot");
    last = next;
  }
  assert.ok(s.still);
});

test("a tween continues from where it is", () => {
  const t = new m.Tween(0);
  t.to(1, 1000, 200, m.linear);
  near(t.at(900), 0, 0);
  near(t.at(1100), 0.5, 1e-9);
  t.to(1, 1100, 200, m.linear); // the same wish changes nothing
  near(t.at(1150), 0.75, 1e-9);
  t.to(0, 1150, 100, m.linear);
  near(t.at(1150), 0.75, 1e-9);
  assert.equal(t.done(1249), false);
  assert.equal(t.at(1250), 0);
  assert.ok(t.done(1250));
  t.to(1, 2000, 100, m.linear, 50);
  assert.equal(t.at(2049), 0);
  near(t.at(2100), 0.5, 1e-9);
});

test("easing and the breath have no jumps", () => {
  for (const ease of [m.easeOut, m.easeInOut, m.easeRewind]) {
    assert.equal(ease(0), 0);
    assert.equal(ease(1), 1);
    for (let x = 0, last = 0; x <= 1; x += 0.01) {
      assert.ok(ease(x) >= last - 1e-6);
      last = ease(x);
    }
  }
  near(m.pulse(0), 1, 1e-9);
  near(m.pulse(255), 0.6, 0.01);
  near(m.pulse(1000), 1, 1e-9);
  for (let t = 0; t < 4000; t += 5) assert.ok(Math.abs(m.pulse(t + 5) - m.pulse(t)) < 0.02);
  near(m.sweep(0), 0, 1e-9);
  near(m.sweep(m.SWEEP_MS / 2), 1, 1e-9);
});

test("the light runs evenly along the outline", () => {
  for (const width of [44, 90, 400]) {
    const length = m.outlineLength(width, 44);
    const n = 400;
    for (let i = 0; i < n; i++) {
      const [x, y] = m.outline(width, 44, i / n);
      const [x2, y2] = m.outline(width, 44, (i + 1) / n);
      assert.ok(Math.abs(x) <= width / 2 + 1e-6 && Math.abs(y) <= 22 + 1e-6);
      near(Math.hypot(x2 - x, y2 - y), length / n, 0.05, `width ${width}, ${i}`);
    }
    near(m.outline(width, 44, 0)[0], -width / 2, 1e-6);
    near(m.outline(width, 44, 0.5)[0], width / 2, 1e-6);
    assert.ok(m.outline(width, 44, 0.25)[1] < 0, "clockwise: first along the top");
    // Claude's two lights are mirrored.
    const [a, b] = [m.outline(width, 44, 0.2), m.outline(width, 44, -0.2)];
    near(a[0], b[0], 1e-6);
    near(a[1], -b[1], 1e-6);
  }
});
