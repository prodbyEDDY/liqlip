// The other reading of a text typed in the wrong keyboard layout (shelf search, v1.2).
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const { swapLayout } = await importTs("src/windows/picker/layoutSwap.ts");

test("the same keys in the other layout, both ways", () => {
  assert.equal(swapLayout("ghbdtn"), "привет");
  assert.equal(swapLayout("Ghbdtn vbh"), "Привет мир");
  assert.equal(swapLayout("пшергиюсщь"), "github.com");
  assert.equal(swapLayout("j,]tv 15"), "объем 15");
  assert.equal(swapLayout("Ghbdtn? rfr ltkf&"), "Привет, как дела?");
  assert.equal(swapLayout("реезыЖ..пшергиюсщь.ф"), "https://github.com/a");
  assert.equal(swapLayout(swapLayout("ёЖик")), "ёЖик");
});

test("no other reading: no letters, or both alphabets on purpose", () => {
  assert.equal(swapLayout("2024-10"), null);
  assert.equal(swapLayout(""), null);
  assert.equal(swapLayout("отчёт pdf"), null);
});
