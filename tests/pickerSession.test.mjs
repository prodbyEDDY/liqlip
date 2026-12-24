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

const { shelf, feed, selection, keyboard, view, toasts, runAction, moveManual, mockEmit, mockInvoke } = await importRunes(
  "src/windows/picker/shelf.svelte.ts",
  "src/windows/picker/feed.svelte.ts",
  "src/windows/picker/selection.svelte.ts",
  "src/windows/picker/keyboard.svelte.ts",
  "src/windows/picker/view.svelte.ts",
  "src/windows/picker/toasts.svelte.ts",
  "src/windows/picker/actions.svelte.ts",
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
  // Scrolled down, and something was copied — but it is in this list only the second time.
  shelf.setPill("image");
  await until("pictures", () => !shelf.stale);
  view.offset = 500;
  const copied = await mockInvoke("clip_create_text", { text: "copied while reading" });
  mockEmit("clips:changed", { origin: "capture", change: "added", ids: [copied.id] });
  await sleep(350);
  assert.equal(shelf.pendingNew, false, "a word is no new picture");
  shelf.setPill("all");
  await until("everything", () => !shelf.stale);
  view.offset = 500;
  const next = await mockInvoke("clip_create_text", { text: "copied while reading, again" });
  mockEmit("clips:changed", { origin: "capture", change: "added", ids: [next.id] });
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

// ── order, places, undo (v1.2) ──

/** A fresh shelf on `pill`, with nothing typed. */
async function openOn(pill = "all", draft = "") {
  await open();
  shelf.clearSearch();
  shelf.setPill(pill);
  if (draft) shelf.setDraft(draft);
  await shelf.settle();
}
const shown = (n = 8) => feed.items.slice(0, n).map((c) => c.id);

test("reopened within a minute: the same tab and the card one was on", async () => {
  await openOn("link");
  press("ArrowRight");
  press("ArrowRight");
  const card = selection.current;
  assert.equal(card, feed.idAt(2));
  await close();
  await open();
  await shelf.settle();
  assert.equal(shelf.pill, "link");
  assert.equal(selection.current, card);
  // The plain feed always starts at the last copy.
  await close();
  await openOn("all");
  press("ArrowRight");
  await close();
  await open();
  await shelf.settle();
  assert.equal(selection.current, feed.idAt(0));
  await close();
});

test("something was copied meanwhile: the shelf opens on it, and Enter pastes it", async () => {
  await openOn("link", "habr");
  await close();
  const made = await mockInvoke("clip_create_text", { text: "the very last copy" });
  mockEmit("clips:changed", { origin: "capture", change: "added", ids: [made.id] });
  await sleep(10);
  await open();
  press("Enter");
  await until("ready", () => !shelf.stale && feed.status === "ready");
  await sleep(30);
  assert.equal(shelf.pill, "all");
  assert.equal(shelf.draft, "");
  assert.equal(await clipboard(), "the very last copy");
  await close();
});

test("several: pasted in the order they were picked; a range — in the order it was copied", async () => {
  await openOn("all");
  const ids = shown();
  press("ArrowRight", { ctrlKey: true });
  press("Space", { ctrlKey: true });
  press("ArrowRight", { ctrlKey: true });
  press("ArrowRight", { ctrlKey: true });
  press("Space", { ctrlKey: true });
  press("ArrowLeft", { ctrlKey: true });
  press("Space", { ctrlKey: true });
  assert.deepEqual(shelf.targets(), [ids[1], ids[3], ids[2]]);
  assert.deepEqual([...selection.places], [[ids[1], 1], [ids[3], 2], [ids[2], 3]], "the cards say so");
  press("Space", { ctrlKey: true });
  assert.deepEqual(shelf.targets(), [ids[1], ids[3]], "again — unmarked");
  press("Home");
  assert.deepEqual(shelf.targets(), [ids[0]], "a plain move lets go of the marks");
  press("ArrowRight", { shiftKey: true });
  press("ArrowRight", { shiftKey: true });
  assert.deepEqual(shelf.targets(), [ids[2], ids[1], ids[0]], "the first copied goes first");
  press("Home");
  shelf.setPill("frequent");
  await shelf.settle();
  press("ArrowRight", { shiftKey: true });
  assert.deepEqual(shelf.targets(), shown(2), "not by time: as they are shown");
  await close();
});

test("Ctrl+A is everything found, not the first page", async () => {
  await openOn("text");
  assert.equal(feed.count, 40);
  press("KeyA", { ctrlKey: true });
  const all = (await mockInvoke("clips_list", { q: { text: "", exclude: [], filter: { kinds: ["text", "contact"] }, cursor: null, limit: 200 } })).items.length;
  assert.ok(all > 40);
  await until("all selected", () => selection.ids.size === all);
  press("Escape");
  assert.equal(selection.ids.size, 0);
  await close();
});

test("Ctrl+Z takes back the last things one by one: delete, name, favorite, place", async () => {
  await openOn("favorites");
  const before = shown();
  const title = feed.clip(before[2]).title;
  await runAction("unfavorite", [before[1]]);
  assert.equal(feed.indexOf(before[1]), -1);
  assert.ok(toasts.current?.action, "a card that left the list offers a way back");
  await shelf.commitRename(before[2], "Renamed");
  await moveManual(before[0], before[4]);
  await runAction("delete", [before[3]]);
  assert.deepEqual(shown(3), [before[2], before[0], before[4]]);
  for (let i = 0; i < 4; i++) {
    assert.equal(toasts.canUndo, true, `step ${i}`);
    press("KeyZ", { ctrlKey: true });
    await until("undone", () => toasts.current?.icon === "undo");
    await sleep(40);
    if (i === 0) assert.equal(selection.current, before[3], "the cursor is on what came back");
    toasts.dismiss();
  }
  assert.deepEqual(shown(), before);
  assert.equal(feed.clip(before[2]).title, title);
  assert.equal(feed.clip(before[1]).favorite, true);
  assert.equal(toasts.canUndo, false);
  await close();
});

test("a toast's Undo takes back what the toast is about", async () => {
  await openOn("all");
  const [first, second] = shown(2);
  await runAction("delete", [first]);
  const { action } = toasts.current;
  await runAction("toggleFavorite", [second]);
  const hearted = feed.clip(second).favorite;
  action.run();
  await until("back", () => feed.indexOf(first) === 0);
  await until("answered", () => toasts.current?.icon === "undo");
  assert.equal(feed.clip(second).favorite, hearted, "the later change stays");
  press("KeyZ", { ctrlKey: true });
  await until("the heart too", () => feed.clip(second)?.favorite === !hearted);
  await close();
});

test("a folder is in the user's order: Alt+arrows move a card, the history stays by time", async () => {
  const f = await mockInvoke("folder_create", { name: "Mine" });
  await openOn("all");
  const [a, b, c] = shown(3);
  await mockInvoke("clip_set_folder", { ids: [a, b, c], folderId: f.id });
  press("ArrowRight", { altKey: true });
  assert.deepEqual(shown(3), [a, b, c], "nothing to arrange in the history");
  shelf.setPill(`folder:${f.id}`);
  await shelf.settle();
  assert.deepEqual(shown(), [a, b, c]);
  press("ArrowRight", { altKey: true });
  await sleep(20);
  assert.deepEqual(shown(), [b, a, c]);
  press("End");
  press("ArrowLeft", { altKey: true });
  await sleep(20);
  press("ArrowLeft", { altKey: true });
  await sleep(20);
  press("ArrowLeft", { altKey: true });
  await sleep(20);
  assert.deepEqual(shown(), [c, b, a], "and stops at the edge");
  await shelf.retry();
  await shelf.settle();
  assert.deepEqual(shown(), [c, b, a], "the store agrees");
  await close();
});

test("a quiet refresh keeps the rows one has scrolled through", async () => {
  await openOn("all");
  await feed.loadMore();
  await feed.loadMore();
  assert.equal(feed.count, 120);
  const deep = feed.idAt(100);
  selection.focus(deep);
  await runAction("delete", [deep]);
  press("KeyZ", { ctrlKey: true });
  await until("back", () => feed.indexOf(deep) === 100);
  assert.ok(feed.count >= 119, String(feed.count));
  assert.equal(selection.current, deep);
  await close();
});

test("nothing found here: Enter goes where it is — another tab, the snippets", async () => {
  await openOn("image", "habr");
  await until("offered", () => shelf.elsewhere !== null);
  assert.deepEqual(shelf.elsewhere, { where: "all" });
  press("Enter");
  await until("found", () => !shelf.stale && feed.count > 0);
  assert.equal(shelf.pill, "all");
  await openOnSnippet();
  await close();

  async function openOnSnippet() {
    shelf.setDraft("обращение");
    await until("offered", () => shelf.elsewhere !== null);
    assert.deepEqual(shelf.elsewhere, { where: "snippets", n: 1 });
    press("Enter");
    await until("the snippet", () => feed.mode === "snippets" && !shelf.stale);
    assert.equal(feed.count, 1);
    // …and back: the word is in no snippet but in the history.
    shelf.setDraft("habr");
    await until("offered back", () => shelf.elsewhere !== null);
    press("Enter");
    await until("found again", () => !shelf.stale && feed.mode === "clips" && feed.count > 0);
    shelf.clearSearch();
    shelf.setPill("all");
  }
});
