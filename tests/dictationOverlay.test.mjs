// Dictation overlay logic: sentences, timing shared with Rust, the level.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const v = await importTs("src/lib/overlay/view.ts");
const { en } = await importTs("src/lib/i18n/en.ts");
const types = await readFile("src/lib/ipc/types.ts", "utf8");
const union = (name) => [...types.match(new RegExp(`export type ${name} = ([^;]+);`))[1].matchAll(/"(\w+)"/g)].map((m) => m[1]);
const state = (phase, extra = {}) => ({ phase, session: 1, error: null, target: null, triggerMode: "auto", startedAt: null, notice: null, done: false, card: null, ...extra });

test("every error and notice has a sentence", async () => {
  const seen = new Set();
  for (const error of union("DictationErrorCode")) {
    const m = v.messageOf(state("error", { error }));
    assert.ok(en[m.key], error);
    seen.add(m.key);
  }
  assert.equal(seen.size, union("DictationErrorCode").length, "no two errors share a sentence");
  assert.equal(v.messageOf(state("error")).key, "dictation.error.failed");
  for (const notice of ["polish_failed", "polish_timeout", "copied"]) assert.ok(en[v.messageOf(state("idle", { notice })).key]);
  for (const p of union("DictationPhase").filter((p) => p !== "error")) assert.equal(v.messageOf(state(p)), null, `${p}: no words, the motion says it`);
});

test("what is on screen and what leaves by itself", () => {
  assert.equal(v.isVisible(state("idle")), false);
  assert.equal(v.isVisible(state("idle", { notice: "copied" })), true);
  assert.equal(v.isVisible(state("idle", { notice: "from_the_future" })), false);
  assert.equal(v.isVisible(state("starting")), true);
  assert.equal(v.isVisible(state("card")), true);
  assert.equal(v.isTimed(state("card")), false, "Rust closes it");
  assert.equal(v.isTimed(state("error")), true);
  assert.equal(v.isTimed(state("idle", { notice: "copied" })), true);
  assert.equal(v.isTimed(state("inserting", { notice: "polish_failed" })), false);
});

test("the page is done before Rust hides the window", async () => {
  const rs = await readFile("src-tauri/src/dictation/overlay.rs", "utf8");
  const ms = (name) => Number(rs.match(new RegExp(`const ${name}: Duration = Duration::from_millis\\((\\d+)\\)`))[1]);
  assert.ok(ms("EXIT") > v.EXIT_MS && ms("EXIT") > v.CARD_EXIT_MS);
  assert.ok(ms("EXIT_DONE") > v.DONE_MS && ms("EXIT_DONE") < v.DONE_MS + 400);
  assert.equal(ms("READ"), v.READ_MS);
});

test("the level follows the voice of a loud and of a quiet microphone", () => {
  for (const gain of [1, 0.25]) {
    const s = new v.LevelShaper();
    const run = (level, seconds) => {
      let out = 0;
      let max = 0;
      for (let i = 0; i < seconds * 60; i++) {
        out = s.step(typeof level === "function" ? level(i / 60) : level, 1 / 60);
        max = Math.max(max, out);
      }
      return { out, max };
    };
    run(0.02 * gain, 1);
    const speech = run((t) => gain * (0.02 + 0.2 * Math.abs(Math.sin(t * 5))), 4);
    assert.ok(speech.max > 0.8, `gain ${gain}: speech ${speech.max}`);
    const silence = run(0.02 * gain, 1);
    assert.ok(silence.out < 0.15, `gain ${gain}: silence ${silence.out}`);
  }
  const s = new v.LevelShaper();
  assert.equal(s.step(NaN, 0.016), 0);
  assert.ok(s.step(9, 0.016) <= 1);
});
