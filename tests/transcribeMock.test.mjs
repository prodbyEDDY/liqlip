// The mock of `transcribe` behaves like the native queue: one file at a time, to the end.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const M = await importTs("src/lib/ipc/mock/index.ts", "src/lib/ipc/mock/bus.ts");
const { mockInvoke, mockListen } = M;

test("chosen files are worked off in order; a removed one is forgotten", async () => {
  const seen = [];
  const done = new Promise((resolve) => {
    mockListen("transcribe:changed", (t) => {
      seen.push(t);
      if (seen.filter((x) => x.state === "done").length === 2) resolve();
    });
  });
  await mockInvoke("transcribe_pick", {});
  await done;
  assert.ok(seen.findIndex((t) => t.id === 11 && t.state === "running") > seen.findIndex((t) => t.id === 10 && t.state === "done"));
  const list = await mockInvoke("transcribe_list", {});
  assert.deepEqual(list.map((t) => t.state), ["done", "done"]);
  assert.ok(list.every((t) => t.segments.length > 0 && t.doneMs === t.durationMs));
  await mockInvoke("transcribe_remove", { id: 10 });
  assert.deepEqual((await mockInvoke("transcribe_list", {})).map((t) => t.id), [11]);
  await assert.rejects(() => mockInvoke("transcribe_retry", { id: 10 }), /not_found/);
});
