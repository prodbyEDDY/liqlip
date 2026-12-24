// The browser mock behaves like the real store / paste flow where the shelf depends on it
// (W1-E): AND-ed search terms with phrases and the short-term rule (ARCHITECTURE §4.4),
// id-less `clips:changed` for folder and snippet edits, `partial` for mixed pastes, the
// layout per position.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const { mockInvoke, mockListen, searchTermsOf, mockLayout, MOCK_DEFAULTS } = await importTs(
  "src/lib/ipc/mock/index.ts",
  "src/lib/ipc/mock/bus.ts",
  "src/lib/ipc/mock/clips.ts",
  "src/lib/ipc/mock/system.ts",
  "src/lib/ipc/mock/settings.ts",
);

const q = (over = {}) => ({ text: "", exclude: [], filter: {}, cursor: null, limit: 200, ...over });
const tick = () => new Promise((r) => setTimeout(r, 5));
const all = async (over) => (await mockInvoke("clips_list", { q: q(over) })).items;

test("terms: whitespace splits, quotes keep a phrase, repeats dropped", () => {
  assert.deepEqual(searchTermsOf('meeting "next week" Meeting'), ["meeting", "next week"]);
  assert.deepEqual(searchTermsOf('"unclosed phrase'), ["unclosed phrase"]);
  assert.deepEqual(searchTermsOf("   "), []);
});

test("search ANDs the terms; a phrase must match as a whole", async () => {
  const both = await all({ text: "SELECT clips" });
  assert.ok(both.length > 0);
  for (const c of both) {
    const hay = [c.title, c.preview].join(" ").toLowerCase();
    assert.ok(hay.includes("select") && hay.includes("clips"));
  }
  assert.equal((await all({ text: '"clips SELECT"' })).length, 0, "the phrase is not in that order");
  assert.equal((await all({ text: "SELECT zzzunlikely" })).length, 0);
});

test("short terms (< 3 chars) look at the preview and title only", async () => {
  const items = await all({ text: "ok" });
  assert.ok(items.length > 0);
  assert.ok(items.every((c) => [c.preview, c.title].join(" ").toLowerCase().includes("ok")));
});

test("exclusions follow the same rules", async () => {
  const withGit = await all({ text: "git" });
  const noRebase = await all({ text: "git", exclude: ["rebase"] });
  assert.ok(noRebase.length < withGit.length);
  assert.ok(noRebase.every((c) => !c.preview.toLowerCase().includes("rebase")));
});

test("folder and snippet edits emit clips:changed without ids", async () => {
  const events = [];
  const off = mockListen("clips:changed", (p) => events.push(p));
  const f = await mockInvoke("folder_create", { name: "Mock events" });
  await mockInvoke("folder_rename", { id: f.id, name: "Mock events 2" });
  await mockInvoke("snippet_save", { input: { name: "x", body: "y" } });
  await tick();
  off();
  assert.ok(events.length >= 3);
  assert.ok(events.every((e) => e.origin === "user" && e.change === "updated" && e.ids === undefined));
});

test("a joined text paste that skips images reports partial", async () => {
  const image = (await all({ filter: { kinds: ["image"] } }))[0];
  const text = (await all({ filter: { kinds: ["text"] } }))[0];
  const mixed = await mockInvoke("clip_paste", { req: { ids: [text.id, image.id], mode: "auto", separator: "\n" } });
  assert.deepEqual(mixed, { result: "pasted", reason: "partial" });
  const plain = await mockInvoke("clip_paste", { req: { ids: [text.id], mode: "auto" } });
  assert.deepEqual(plain, { result: "pasted" });
});

test("layout per position (SPEC §3.1 sizes + BLEED 72)", () => {
  const at = (position, centerRow = false) =>
    mockLayout({ ...MOCK_DEFAULTS, picker: { ...MOCK_DEFAULTS.picker, position, centerRow } });
  assert.deepEqual(at("center"), { position: "center", centerRow: false, width: 760, height: 640, bleed: 72 });
  assert.deepEqual(at("center", true), { position: "center", centerRow: true, width: 760, height: 360, bleed: 72 });
  assert.equal(at("left").height, 826);
  assert.equal(at("bottom").width, 800);
});

test("seeded file records carry meta.dir = the first file's folder (FIX-08)", async () => {
  const files = await all({ filter: { kinds: ["file"] } });
  assert.ok(files.length > 0);
  for (const c of files) {
    const d = await mockInvoke("clip_detail", { id: c.id });
    const first = d.files[0].path;
    const dir = first.slice(0, first.lastIndexOf("\\"));
    assert.equal(c.meta.dir, /^[A-Za-z]:$/.test(dir) ? `${dir}\\` : dir, first);
  }
});

// ── orders (ARCHITECTURE §4.3): the mock pages like the store ──

/** Every page through the cursor. */
async function pages(over, limit) {
  const out = [];
  let cursor = null;
  do {
    const p = await mockInvoke("clips_list", { q: q({ ...over, limit, cursor }) });
    out.push(...p.items);
    cursor = p.nextCursor;
  } while (cursor);
  return out;
}

test("each order walks every record once; a cursor of another order is refused", async () => {
  const folder = (await mockInvoke("folders_list", {}))[0].id;
  for (const over of [{}, { filter: { favorites: true } }, { filter: { folderId: folder } }, { filter: { frequent: true } }, { text: "example" }]) {
    const whole = (await pages(over, 200)).map((c) => c.id);
    assert.ok(whole.length > 1, JSON.stringify(over));
    assert.deepEqual((await pages(over, 3)).map((c) => c.id), whole, JSON.stringify(over));
    assert.equal(new Set(whole).size, whole.length);
  }
  const { nextCursor } = await mockInvoke("clips_list", { q: q({ limit: 1 }) });
  await assert.rejects(mockInvoke("clips_list", { q: q({ limit: 1, cursor: nextCursor, filter: { frequent: true } }) }), /invalid: cursor/);
});

test("frequent: three uses or more, the most used first; the counter agrees", async () => {
  const items = await pages({ filter: { frequent: true } }, 7);
  const uses = items.map((c) => c.copyCount + c.useCount);
  assert.ok(uses.every((n, i) => n >= 3 && (i === 0 || n <= uses[i - 1])), uses.join());
  assert.equal((await mockInvoke("clips_counts", {})).frequent, items.length);
});

test("a folder: new members on top in the order given, a drag stays, undo returns the place", async () => {
  const f = await mockInvoke("folder_create", { name: "Order" });
  const shown = async () => (await all({ filter: { folderId: f.id } })).map((c) => c.id);
  const [a, b, c, d] = (await all({})).slice(10, 14).map((x) => x.id);
  await mockInvoke("clip_set_folder", { ids: [c, d], folderId: f.id });
  await mockInvoke("clip_set_folder", { ids: [a, b], folderId: f.id });
  assert.deepEqual(await shown(), [a, b, c, d]);
  await mockInvoke("clip_move_in_folder", { id: d, beforeId: b });
  await mockInvoke("clip_move_in_folder", { id: a, beforeId: null });
  assert.deepEqual(await shown(), [d, b, c, a]);
  const { undoToken } = await mockInvoke("clip_set_folder", { ids: [b], folderId: null });
  assert.deepEqual(await shown(), [d, c, a]);
  await mockInvoke("clips_undo", { token: undoToken });
  assert.deepEqual(await shown(), [d, b, c, a]);
  await assert.rejects(mockInvoke("clip_move_in_folder", { id: a, beforeId: 1 }), /not_found/);
});

test("a record named by the user comes first in a search for its name", async () => {
  const found = await all({ text: "docs" });
  const last = found[found.length - 1];
  await mockInvoke("clip_rename", { id: last.id, title: "My DOCS" });
  assert.equal((await all({ text: "docs" }))[0].id, last.id);
  assert.deepEqual((await pages({ text: "docs" }, 1)).map((c) => c.id), [last.id, ...found.slice(0, -1).map((c) => c.id)]);
  await mockInvoke("clip_rename", { id: last.id, title: null });
});

test("one record copied from the shelf is the last thing copied; a paste moves nothing", async () => {
  const items = await all({});
  await mockInvoke("clip_paste", { req: { ids: [items[7].id], mode: "auto" } });
  assert.equal((await all({}))[0].id, items[0].id);
  await mockInvoke("clip_copy", { req: { ids: [items[8].id, items[9].id], mode: "auto" } });
  assert.equal((await all({}))[0].id, items[0].id, "several joined are no record");
  await mockInvoke("clip_copy", { req: { ids: [items[7].id], mode: "auto" } });
  assert.equal((await all({}))[0].id, items[7].id);
});
