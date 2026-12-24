// The files of "Names and terms" and "Replacements": what a chat returns goes in, the sample is
// itself a valid file.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const L = await importTs("src/windows/settings/dictation/lists.ts");

test("terms: comments, bullets, numbers and fences are taken off, repeats are not added", () => {
  const text = "# Имена\n\n```\n- Kubernetes\n2. Next.js\n* `useEffect`\nliqlip\nC#\n#hashtag\nАнна Смирнова\n```\n";
  const r = L.importVocabulary(["Liqlip"], text);
  assert.deepEqual(r.list, ["Liqlip", "Kubernetes", "Next.js", "useEffect", "C#", "#hashtag", "Анна Смирнова"]);
  assert.deepEqual([r.added, r.skipped, r.otherKind], [6, 0, false]);
});

test("replacements: every arrow, an empty right side, the last line about a phrase wins", () => {
  const now = [{ from: "Моя почта", to: "old@example.com" }, { from: "ок", to: "ОК" }];
  const text = "- клод код => Claude Code\nгит хаб → GitHub\nмоя почта -> new@example.com\nкороче =>\nклод код => Claude\nок\tОК\r\n=> пусто";
  const r = L.importReplacements(now, text);
  assert.deepEqual(r.list, [
    { from: "Моя почта", to: "new@example.com" },
    { from: "ок", to: "ОК" },
    { from: "клод код", to: "Claude" },
    { from: "гит хаб", to: "GitHub" },
    { from: "короче", to: "" },
  ]);
  assert.deepEqual([r.added, r.updated, r.skipped], [3, 1, 1]);
  assert.equal(now[0].to, "old@example.com", "the current list is not touched");
});

test("a file of the other list is recognised", () => {
  assert.equal(L.importVocabulary([], "клод код => Claude Code\nгит хаб => GitHub").otherKind, true);
  assert.equal(L.importVocabulary([], "клод код => Claude Code\nгит хаб => GitHub").added, 0);
  assert.equal(L.importReplacements([], "Kubernetes\nNext.js").otherKind, true);
});

test("limits: too long and past a thousand are counted, not imported", () => {
  const many = Array.from({ length: 1005 }, (_, i) => `term${i}`).join("\n");
  const r = L.importVocabulary([], `${"x".repeat(101)}\n${many}`);
  assert.deepEqual([r.list.length, r.skipped], [1000, 6]);
  const p = L.importReplacements([], many.replace(/$/gm, " => x"));
  assert.deepEqual([p.list.length, p.skipped], [1000, 5]);
});

test("the sample can be imported as it is; with a list it carries the list", () => {
  for (const locale of ["ru", "en"]) {
    const v = L.importVocabulary([], L.sampleFile("vocabulary", locale, []));
    assert.ok(v.added >= 3 && v.skipped === 0, locale);
    const p = L.importReplacements([], L.sampleFile("replacements", locale, []));
    assert.ok(p.added >= 3 && p.skipped === 0, locale);
    const rows = [{ from: "моя почта", to: "a@b.c" }, { from: "ну", to: "" }];
    assert.deepEqual(L.importReplacements([], L.sampleFile("replacements", locale, rows.map(L.replacementRow))).list, rows);
    assert.deepEqual(L.importVocabulary([], L.sampleFile("vocabulary", locale, ["Анна"])).list, ["Анна"]);
  }
});

test("encodings: UTF-8 with and without a mark, UTF-16, windows-1251", () => {
  const word = "Привет";
  assert.equal(L.decodeText(new TextEncoder().encode(word)), word);
  assert.equal(L.decodeText(new Uint8Array([0xef, 0xbb, 0xbf, ...new TextEncoder().encode(word)])), word);
  assert.equal(L.decodeText(new Uint8Array([0xff, 0xfe, ...new Uint8Array(new Uint16Array([...word].map((c) => c.charCodeAt(0))).buffer)])), word);
  assert.equal(L.decodeText(new Uint8Array([0xcf, 0xf0, 0xe8, 0xe2, 0xe5, 0xf2])), word);
});
