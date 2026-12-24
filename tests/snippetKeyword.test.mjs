// A snippet's keyword (SPEC §3.10); the same rule as `usable` in src-tauri/src/expand/engine.rs.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const { keywordIssue } = await importTs("src/lib/snippets/keyword.ts");
const others = [
  { id: 1, name: "Signature", keyword: "!sig" },
  { id: 2, name: "Address", keyword: null },
];
const kind = (k, id = null) => keywordIssue(k, id, others)?.kind ?? null;

test("shape: a sign first, no spaces, 2–32 characters; empty = none", () => {
  for (const good of ["", "  ", "!адрес", ";a", "//x", " !mail ", "!" + "a".repeat(31)]) assert.equal(kind(good), null, good);
  assert.equal(kind("sig"), "sign");
  assert.equal(kind("1a"), "sign");
  assert.equal(kind("ёж"), "sign");
  assert.equal(kind("!a b"), "space");
  assert.equal(kind("!"), "short");
  assert.equal(kind("!" + "a".repeat(32)), "long");
});

test("another snippet's keyword: the same or overlapping, without case; its own is fine", () => {
  assert.deepEqual(keywordIssue("!SIG", null, others), { kind: "taken", name: "Signature" });
  assert.deepEqual(keywordIssue("!sig2", null, others), { kind: "clash", keyword: "!sig", name: "Signature" });
  assert.equal(kind("!si"), "clash");
  assert.equal(kind("!sig", 1), null);
});
