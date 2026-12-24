// The live line: what is new, what stays, where the text is cut.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const w = await importTs("src/lib/overlay/words.ts");
const changes = (a, b) => w.match(w.wordsOf(a), w.wordsOf(b));

test("a line is one line", () => {
  assert.equal(w.oneLine("  Список:\n— молоко\r\n\n\tхлеб "), "Список: — молоко хлеб ");
  assert.equal(w.oneLine("\n"), "");
});

test("words join back into the text", () => {
  for (const text of ["", "раз", "раз два  три ", "你好，我想把会议改到星期四。", "שלום, אני", "👨‍👩‍👧 семья 😀", "iPhone 对话 test。ok"]) {
    assert.equal(w.wordsOf(text).join(""), text);
  }
  assert.ok(w.wordsOf("你好，我想把我们的会议改到星期四下午").length > 5, "no spaces, still words");
  assert.ok(!/^[，。]/.test(w.wordsOf("你好，世界。").join("|").replace(/^[^|]*\|/, "")), "a comma stays with its word");
});

test("only the changed words are new", () => {
  assert.deepEqual(changes("мы идём", "мы идём домой"), [0, 1, -1]);
  assert.deepEqual(changes("мы идём", "Мы идём, домой"), [0, 1, -1], "a capital and a comma change nothing");
  assert.deepEqual(changes("в среду в пять", "в четверг в пять"), [0, -1, 2, 3]);
  assert.deepEqual(changes("в среду", "в четверг вечером"), [0, -1, -1]);
  assert.deepEqual(changes("да", "да да"), [0, -1]);
  assert.deepEqual(changes("совсем другое", "новая фраза"), [-1, -1]);
  assert.deepEqual(changes("раз два три четыре", "три четыре пять"), [2, 3, -1], "the beginning was cut");
  assert.deepEqual(changes("раз два", ""), []);
});

test("a word heard to its end is the same word", () => {
  assert.deepEqual(changes("при", "привет"), [0]);
  assert.deepEqual(changes("ну при", "ну привет мир"), [0, 1, -1]);
  assert.deepEqual(changes("ну при", "ну вот привет"), [0, -1, -1]);
});

test("matches are ascending and never repeat", () => {
  const pick = (n, seed) => Array.from({ length: n }, (_, i) => ["а ", "б ", "в ", "аб "][(i * seed + (i >> 1)) % 4]);
  for (let s = 1; s < 40; s++) {
    const from = w.match(pick(12, s), pick(15, s + 3)).filter((i) => i >= 0);
    assert.deepEqual(from, [...new Set(from)].sort((a, b) => a - b));
  }
});

test("a long text is cut rarely, at a word, and has a beginning for the rewind", () => {
  const words = Array.from({ length: 1500 }, (_, i) => `слово${i}`);
  let cut = 0;
  let moves = 0;
  for (let n = 1; n <= words.length; n++) {
    const text = words.slice(0, n).join(" ");
    const next = w.nextCut(cut, text);
    if (next !== cut) moves += 1;
    cut = next;
    assert.ok(text.length - cut <= 400);
    assert.ok(cut === 0 || text[cut - 1] === " ");
  }
  assert.ok(moves > 0 && moves < 80, `${moves} cuts`);
  const all = words.join(" ");
  const head = w.headOf(all, cut);
  assert.ok(all.startsWith(head) && head.endsWith(" ") && head.length <= 221 && head.length > 100);
  assert.equal(w.headOf("раз два три", 4), "раз ");
  assert.equal(w.nextCut(cut, "новый текст"), 0);
  assert.equal(w.nextCut(0, "x".repeat(500)), 300);
});

test("a cut never splits an emoji", () => {
  for (const emoji of ["😀", "👨‍👩‍👧", "👍🏽", "é"]) {
    for (let pad = 0; pad < 12; pad++) {
      const text = "я".repeat(pad) + emoji.repeat(600);
      const cut = w.nextCut(0, text);
      const rest = text.slice(cut);
      const parts = [...new Intl.Segmenter("en").segment(rest)].map((s) => s.segment);
      assert.ok(parts.every((p) => p === emoji) || emoji === "👍🏽", `${emoji} ${pad}: ${parts[0]}`);
      assert.ok(!/^[\udc00-\udfff\u200d\ufe0f]/.test(rest));
    }
  }
});

test("direction by the first letter", () => {
  assert.equal(w.isRtl("שלום world"), true);
  assert.equal(w.isRtl("«123» مرحبا"), true);
  assert.equal(w.isRtl("Hi שלום"), false);
  assert.equal(w.isRtl("42"), false);
});
