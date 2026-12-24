// The editor's unsaved work kept through a crash (src/windows/editor/draft.ts).
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const D = await importTs("src/windows/editor/draft.ts");
const doc = (n) => ({ v: 1, w: 100, h: 100, unit: 1, crop: null, objects: Array.from({ length: n }, (_, i) => ({ id: `o${i}`, kind: "line", color: "#ff3b30", a: [0, 0], b: [i, i], size: 3 })) });
function memory() {
  const m = new Map();
  return { m, getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v), removeItem: (k) => void m.delete(k) };
}

test("a draft comes back only for its record and only over the document it was started from", () => {
  const s = memory(), from = D.fingerprint(doc(1));
  D.saveDraft(s, 7, from, doc(3));
  assert.equal(D.readDraft(s, 7, from).objects.length, 3);
  assert.equal(D.readDraft(s, 8, from), null);
  assert.equal(D.readDraft(s, 7, D.fingerprint(doc(2))), null, "the record was edited since");
  D.clearDraft(s);
  assert.equal(D.readDraft(s, 7, from), null);
});

test("a broken, oversized or refused draft never throws and never leaves a stale one", () => {
  const s = memory(), from = D.fingerprint(doc(0));
  s.setItem(D.DRAFT_KEY, "{oops");
  assert.equal(D.readDraft(s, 1, from), null);
  D.saveDraft(s, 1, from, doc(1));
  D.saveDraft(s, 1, from, { ...doc(0), objects: [{ id: "i", kind: "image", src: "x".repeat(D.DRAFT_MAX) }] });
  assert.equal(s.m.size, 0);
  D.saveDraft(s, 1, from, doc(1));
  s.setItem = () => { throw new Error("quota"); };
  D.saveDraft(s, 1, from, doc(2));
  assert.equal(s.m.size, 0);
});
