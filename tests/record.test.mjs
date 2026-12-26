// Screen recording (ARCHITECTURE §21): the mock goes the way of Rust (`record/mod.rs`), and the page
// of the bar has the size of its window (`record/window.rs`).
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import test from "node:test";
import { importTs, root } from "./helpers/bundle.mjs";

const { mockInvoke, mockListen, currentSettings } = await importTs("src/lib/ipc/mock/index.ts", "src/lib/ipc/mock/bus.ts", "src/lib/ipc/mock/settings.ts");
const tick = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const phase = async () => (await mockInvoke("record_state", {})).phase;

async function start(over = {}) {
  await mockInvoke("shot_capture", { mode: "record" });
  const s = await mockInvoke("shot_session", {});
  assert.equal(s.mode, "record");
  await mockInvoke("record_start", { req: { sessionId: s.id, target: "area", rect: { x: 10, y: 10, w: 301, h: 200 }, windowId: 0, mic: true, sound: false, ...over } });
}

test("a recording: countdown, pause, stop; then its card. The switches are remembered", async () => {
  const added = [];
  const off = mockListen("shot:added", (p) => added.push(p));
  await start();
  assert.deepEqual([currentSettings().screenshot.recordMic, currentSettings().screenshot.recordSound], [true, false]);
  assert.equal(await phase(), "countdown");
  await tick();
  assert.equal(await phase(), "recording");
  await mockInvoke("record_pause", { on: true });
  const { elapsedMs } = await mockInvoke("record_state", {});
  await tick();
  assert.equal((await mockInvoke("record_state", {})).elapsedMs, elapsedMs, "a pause does not count");
  await mockInvoke("record_pause", { on: false });
  await mockInvoke("shot_capture", { mode: "record" }); // the shortcut again
  assert.equal(await phase(), "saving");
  await tick();
  off();
  assert.equal(await phase(), "idle");
  assert.equal(added.length, 1);
  assert.deepEqual([added[0].clip, added[0].video.width, added[0].video.path.endsWith(".mp4")], [null, 300, true]);
});

test("stopped in the countdown there is no film; a second recording is refused", async () => {
  const added = [];
  const off = mockListen("shot:added", (p) => added.push(p));
  await start();
  await mockInvoke("record_stop", {});
  await tick();
  assert.deepEqual([await phase(), added.length], ["idle", 0]);
  await start();
  await mockInvoke("shot_capture", { mode: "region" });
  const s = await mockInvoke("shot_session", {});
  await assert.rejects(async () => mockInvoke("record_start", { req: { sessionId: s.id, target: "screen", rect: { x: 0, y: 0, w: 10, h: 10 }, windowId: 0, mic: false, sound: true } }), /^busy/);
  await mockInvoke("record_stop", {});
  off();
});

test("the bar is as large as its window", async () => {
  const [rust, page] = await Promise.all(["src-tauri/src/record/window.rs", "src/windows/recorder/Recorder.svelte"].map((p) => readFile(join(root, p), "utf8")));
  const [, w, h] = rust.match(/const BAR: \(f64, f64\) = \((\d+)\.0, (\d+)\.0\)/);
  const [, bleed] = rust.match(/const BLEED: f64 = (\d+)\.0/);
  assert.deepEqual(["w", "h", "bleed"].map((n) => page.match(new RegExp(`--${n}: (\\d+)px`))[1]), [w, h, bleed]);
});
