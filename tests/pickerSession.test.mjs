// The shelf session with real runes on the mock IPC (v1.2): keys pressed before the search
// answered act on what the search finds, the previous rows stay while a new query loads, the
// other keyboard layout is offered, and "New items" goes away once they are shown.
import assert from "node:assert/strict";
import test from "node:test";
import { importRunes } from "./helpers/runes.mjs";

globalThis.requestAnimationFrame ??= (f) => setTimeout(f, 0);
globalThis.HTMLElement ??= class {};
globalThis.HTMLInputElement ??= class {};
globalThis.HTMLTextAreaElement ??= class {};
globalThis.HTMLButtonElement ??= class {};
globalThis.document ??= { querySelector: () => null, documentElement: {}, body: {} };

const { shelf, feed, selection, keyboard, view, mockEmit, mockInvoke } = await importRunes(
  "src/windows/picker/shelf.svelte.ts",
  "src/windows/picker/feed.svelte.ts",
  "src/windows/picker/selection.svelte.ts",
  "src/windows/picker/keyboard.svelte.ts",
  "src/windows/picker/view.svelte.ts",
  "src/lib/ipc/mock/bus.ts",
  "src/lib/ipc/mock/index.ts",
);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, cond) {
  for (let i = 0; i < 400; i++) {
    if (cond()) return;
    await sleep(5);
  }
  assert.fail(`timed out: ${what}`);
}
const press = (code, mods = {}) =>
  keyboard.onKeydown({ code, key: code, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, repeat: false, target: null, defaultPrevented: false, preventDefault() {}, ...mods });
const open = async () => {
  mockEmit("picker:open", { mode: "summon", target: null, interactive: true });
  await until("open", () => shelf.open);
};
const close = async () => {
  mockEmit("picker:close", null);
  await until("closed", () => !shelf.open);
  await sleep(300); // rows released
};
const clipboard = () => mockInvoke("clipboard_text", {});
const settings = (picker) => (shelf.settings = { ...shelf.settings, picker: { ...shelf.settings.picker, ...picker } });

const stop = await shelf.start();
test.after(() => stop());

test("Enter right after typing pastes what the search finds, not the previous first card", async () => {
  await open();
  await until("first page", () => feed.status === "ready");
  const before = feed.items[0];
  shelf.setDraft("habr");
  press("Enter");
  await until("a paste", () => shelf.query === "habr" && !feed.pending);
  await sleep(30);
  const pasted = await clipboard();
  assert.match(pasted, /habr/);
  assert.notEqual(pasted, before.preview);
  await close();
});

test("↓ then Enter typed ahead keep their order", async () => {
  await open();
  shelf.clearSearch();
  await until("ready", () => !shelf.stale);
  shelf.setDraft("docs");
  press("ArrowDown");
  press("Enter");
  await until("answered", () => shelf.query === "docs" && !feed.pending);
  await sleep(30);
  assert.equal(selection.current, feed.idAt(1));
  assert.match(await clipboard(), /docs/);
  await close();
});

test("Enter right after the hotkey waits for the first page", async () => {
  shelf.clearSearch();
  await mockInvoke("text_copy", { text: "untouched" });
  await open();
  press("Enter");
  await until("ready", () => feed.status === "ready");
  await sleep(30);
  assert.notEqual(await clipboard(), "untouched");
  await close();
});

test("a new query keeps the previous rows until its answer arrives", async () => {
  await open();
  await until("ready", () => !shelf.stale && feed.status === "ready");
  const rows = feed.items;
  shelf.setDraft("habr");
  const done = shelf.settle();
  assert.equal(feed.status, "ready", "no skeleton");
  assert.equal(feed.items, rows);
  assert.equal(feed.pending, true);
  assert.equal(await done, true);
  assert.notEqual(feed.items, rows);
  await close();
});

test("closing while a key waits drops it", async () => {
  await open();
  shelf.setDraft("docs");
  const done = shelf.settle();
  mockEmit("picker:close", null);
  assert.equal(typeof (await done), "boolean");
  await until("closed", () => !shelf.open);
  await sleep(300);
  assert.equal(feed.pending, false);
  assert.equal(await shelf.settle(), false);
});

test("nothing found in this layout: the other one is offered, Enter takes it", async () => {
  await open();
  shelf.setDraft("dcnhtxf"); // "встреча"
  await until("the offer", () => shelf.otherLayout !== null);
  assert.equal(shelf.otherLayout, "встреча");
  press("Enter");
  await until("results", () => shelf.draft === "встреча" && !shelf.stale && feed.count > 0);
  assert.equal(shelf.otherLayout, null);
  // Nonsense in both layouts: no offer.
  shelf.setDraft("qzxqzx");
  await until("answered", () => !shelf.stale);
  await sleep(30);
  assert.equal(feed.count, 0);
  assert.equal(shelf.otherLayout, null);
  await close();
});

test("the 'New items' plaque goes away once the new rows are shown", async () => {
  shelf.clearSearch();
  settings({});
  await open();
  await until("ready", () => !shelf.stale);
  view.offset = 500;
  mockEmit("clips:changed", { origin: "capture", change: "added", ids: [1] });
  await until("the plaque", () => shelf.pendingNew);
  view.offset = 0;
  shelf.catchUp();
  await until("caught up", () => !shelf.pendingNew);
  await close();
});

test("the word is an app's name and nothing contains it: Enter shows what was copied there", async () => {
  await open();
  shelf.clearSearch();
  await until("ready", () => !shelf.stale && shelf.apps.size > 0);
  shelf.setDraft("телеграм");
  await until("nothing found", () => !shelf.stale && feed.status === "ready" && feed.count === 0);
  assert.equal(shelf.offeredFilter?.key, "app");
  shelf.setPill("image");
  assert.equal(shelf.offeredFilter?.key, "app", "an app goes with any pill");
  shelf.setDraft("ссылки");
  assert.equal(shelf.offeredFilter, null, "links on the Images pill would show nothing");
  shelf.setPill("all");
  shelf.setDraft("телеграм");
  await until("nothing found again", () => !shelf.stale && feed.status === "ready" && feed.count === 0);
  press("Enter");
  await until("the filter applied", () => shelf.chips.length === 1 && !shelf.stale && feed.count > 0);
  assert.equal(shelf.draft, "");
  const app = [...shelf.apps.values()].find((a) => a.name === "Telegram");
  assert.ok(feed.items.every((c) => c.appId === app.id));
  shelf.clearSearch();
  await close();
});
