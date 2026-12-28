// Transcripts as text and subtitles: src/windows/settings/transcribe/text.ts.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const T = await importTs("src/windows/settings/transcribe/text.ts");
const seg = (startMs, endMs, text) => ({ startMs, endMs, text });

test("clock: minutes, then hours", () => {
  assert.equal(T.clock(0), "0:00");
  assert.equal(T.clock(65_900), "1:05");
  assert.equal(T.clock(3_661_000), "1:01:01");
});

test("pieces of one thought stay in one paragraph; a pause after a sentence begins another", () => {
  const s = [seg(0, 9000, "Мы начали с самой"), seg(12_000, 20_000, "большой таблицы."), seg(20_200, 30_000, "Не делайте так."), seg(32_000, 40_000, "Теперь про откат.")];
  assert.deepEqual(T.paragraphs(s).map((p) => p.text), ["Мы начали с самой большой таблицы. Не делайте так.", "Теперь про откат."]);
  assert.equal(T.paragraphs(s)[1].startMs, 32_000);
  assert.equal(T.plainText(s.slice(2), false), "Не делайте так.\n\nТеперь про откат.");
  assert.equal(T.plainText(s.slice(2), true), "[0:20] Не делайте так.\n[0:32] Теперь про откат.");
  assert.equal(T.plainText([seg(0, 1, "你好。"), seg(1, 2, "今天")], false), "你好。今天");
});

test("subtitles: short cues in order, all words kept, the time of the piece shared out", () => {
  const text = "До переезда запрос за месяц шёл четыре секунды, сейчас меньше ста миллисекунд, и это без единой правки в приложении. Начнём.";
  const srt = T.subtitles([seg(1000, 15_000, text), seg(3_600_500, 3_602_000, "Конец.")]);
  const cues = srt.trim().split("\n\n").map((c) => c.split("\n"));
  assert.deepEqual(cues.map((c) => c[0]), cues.map((_, i) => String(i + 1)));
  assert.ok(cues[0][1].startsWith("00:00:01,000 --> "));
  assert.ok(cues.at(-2)[1].endsWith("--> 00:00:15,000"));
  assert.equal(cues.at(-1)[1], "01:00:00,500 --> 01:00:02,000");
  for (const c of cues) assert.ok(c.length <= 4 && c.slice(2).every((l) => l.length <= 60), c.join("|"));
  assert.equal(cues.slice(0, -1).flatMap((c) => c.slice(2)).join(" "), text);
  for (let i = 1; i < cues.length - 1; i++) assert.equal(cues[i][1].split(" --> ")[0], cues[i - 1][1].split(" --> ")[1], "no gaps, no overlaps");
});

test("subtitles: text without spaces is cut, too, and never inside a character", () => {
  const srt = T.subtitles([seg(0, 20_000, "😀".repeat(100))]);
  assert.equal(srt.match(/😀/gu).length, 100);
  assert.equal(T.subtitles([]), "");
});

test("the text is named after the file", () => {
  assert.equal(T.baseName("Лекция 3.final.mp4"), "Лекция 3.final");
  assert.equal(T.baseName(".hidden"), ".hidden");
  assert.equal(T.baseName("noext"), "noext");
});

test("an agent gets the same text from Rust (src-tauri/src/mcp/text.rs reads this file, too)", async () => {
  const samples = JSON.parse(await readFile(new URL("./fixtures/transcript.json", import.meta.url), "utf8"));
  for (const { segments, plain, timed, srt } of samples) {
    assert.equal(T.plainText(segments, false), plain);
    assert.equal(T.plainText(segments, true), timed);
    assert.equal(T.subtitles(segments), srt);
  }
});
