// Card display helpers (W1-E): format badges and file families (ported from Liquid Tools
// tests/libraryPreview.test.mjs), what the meta row says, short texts and spreadsheet cells, colour re-validation, sizes, highlighting.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const m = await importTs("src/windows/picker/preview.ts", "src/windows/picker/format.ts", "src/windows/picker/highlight.ts");
const { dayName, startOfDay, entryFormat, fileFormat, pictureSize, isShortText, tableRows, fileIcon, baseName, pathTail, colorValue, formatSize, hostPath, linkHost, pluralCategory, searchTerms, segments } = m;

const clip = (over) => ({ kind: "text", preview: "", meta: {}, formats: ["text"], width: null, height: null, ...over });

test("file badge = extension of the first file; families", () => {
  assert.equal(entryFormat(clip({ kind: "file", meta: { ext: "xlsx" }, preview: "Plan.XLSX" })), "XLSX");
  assert.equal(entryFormat(clip({ kind: "file", preview: "C:\\reports\\Plan.XLSX\nC:\\report.pdf" })), "XLSX");
  assert.equal(entryFormat(clip({ kind: "file", preview: "C:\\Projects\\design" })), "FILE");
  assert.equal(fileIcon("XLSX"), "table");
  assert.equal(fileIcon("ZIP"), "archive");
  assert.equal(fileIcon("PDF"), "document");
  assert.equal(fileIcon("MP4"), "video");
  assert.equal(fileIcon("MP3"), "music");
  assert.equal(fileIcon("PNG"), "image");
  assert.equal(fileIcon("RS"), "code");
  assert.equal(fileIcon("FILE"), "folder");
  assert.equal(fileIcon("UNKNOWN"), "file");
});

test("contact, colour, link, code, image badges", () => {
  assert.equal(entryFormat(clip({ kind: "contact", preview: "person@example.com", meta: { contact: "email" } })), "EMAIL");
  assert.equal(entryFormat(clip({ kind: "contact", preview: "+84 (90) 123-4567" })), "TEL");
  assert.equal(entryFormat(clip({ kind: "color", preview: "#ffffff" })), "HEX");
  assert.equal(entryFormat(clip({ kind: "color", preview: "rgba(1, 2, 3, .5)" })), "RGB");
  assert.equal(entryFormat(clip({ kind: "color", preview: "hsl(48, 96%, 53%)" })), "HSL");
  assert.equal(entryFormat(clip({ kind: "link" })), "URL");
  assert.equal(entryFormat(clip({ kind: "code" })), "CODE");
  assert.equal(entryFormat(clip({ kind: "image", formats: ["png"] })), "PNG");
  assert.equal(entryFormat(clip({})), "TXT");
});

test("meta row: a file's format, a picture's size, nothing for what speaks for itself", () => {
  assert.equal(fileFormat(clip({ kind: "file", meta: { ext: "pdf" } })), "PDF");
  assert.equal(fileFormat(clip({ kind: "file", preview: "C:\\Projects\\design" })), null, "a folder has no format");
  assert.equal(pictureSize(clip({ kind: "image", width: 1920, height: 1080 })), "1920 × 1080");
  assert.equal(pictureSize(clip({ kind: "screenshot", width: 800, height: 600 })), "800 × 600");
  assert.equal(pictureSize(clip({ kind: "image" })), null, "unknown size");
  assert.equal(pictureSize(clip({ width: 10, height: 10 })), null, "text");
  assert.equal(baseName("C:\\Users\\me\\Report Q3.pdf"), "Report Q3.pdf");
});

test("a few words are shown larger", () => {
  assert.equal(isShortText("спасибо!"), true);
  assert.equal(isShortText("Best regards,\nAlex"), true);
  assert.equal(isShortText("a\nb\nc\nd"), false, "four lines");
  assert.equal(isShortText("x".repeat(49)), false);
});

test("spreadsheet cells become rows; other text with tabs does not", () => {
  assert.deepEqual(tableRows("Name\tQty\nTea\t2\nMilk\t6"), [["Name", "Qty"], ["Tea", "2"], ["Milk", "6"]]);
  assert.deepEqual(tableRows("a\t\tc\r\n1\t2\t3"), [["a", "", "c"], ["1", "2", "3"]], "an empty cell keeps its place");
  assert.deepEqual(tableRows("a\tb\n1\t2\n3"), [["a", "b"], ["1", "2"], ["3"]], "the preview may cut the last row");
  assert.equal(tableRows("one\trow"), null);
  assert.equal(tableRows("if x:\n\treturn 1"), null, "indentation");
  assert.equal(tableRows("no tabs\nat all"), null);
  assert.equal(tableRows(Array.from({ length: 20 }, (_, i) => `${i}\tx`).join("\n")).length, 8);
});

test("colour value is re-validated before reaching CSS", () => {
  assert.equal(colorValue(clip({ kind: "color", preview: "#FF5733" })), "#FF5733");
  assert.equal(colorValue(clip({ kind: "color", preview: "rgb(34, 197, 94)" })), "rgb(34, 197, 94)");
  assert.equal(colorValue(clip({ kind: "color", preview: "red; background:url(x)" })), null);
  assert.equal(colorValue(clip({ kind: "color", preview: "x", meta: { color: { hex: "#22C55E" } } })), "#22C55E");
  assert.equal(colorValue(clip({ kind: "text", preview: "#fff" })), null);
});

test("sizes, hosts, plurals", () => {
  assert.equal(formatSize(0), null);
  assert.deepEqual(formatSize(512), { unit: "bytes", n: "512" });
  assert.deepEqual(formatSize(1536), { unit: "kb", n: "1.5" });
  assert.deepEqual(formatSize(5 * 1024 * 1024), { unit: "mb", n: "5.0" });
  assert.equal(hostPath("https://docs.rs/rusqlite/"), "docs.rs/rusqlite");
  assert.equal(linkHost(clip({ preview: "www.example.com/pricing" })), "www.example.com");
  assert.equal(linkHost(clip({ preview: "x", meta: { host: "a.b" } })), "a.b");
  assert.equal(pluralCategory(1, "ru"), "one");
  assert.equal(pluralCategory(3, "ru"), "few");
  assert.equal(pluralCategory(5, "ru"), "many");
  assert.equal(pluralCategory(21, "ru"), "one");
  assert.equal(pluralCategory(2, "en"), "many");
});

test("highlight: case-insensitive, Cyrillic, longest term first", () => {
  assert.deepEqual(segments("Встреча в четверг", searchTerms("встреча")), [
    { text: "Встреча", hit: true },
    { text: " в четверг", hit: false },
  ]);
  const s = segments("GitHub releases on github.com", searchTerms("github"));
  assert.equal(s.filter((x) => x.hit).length, 2);
  assert.deepEqual(searchTerms('"brown fox" quick'), ["brown fox", "quick"]);
  assert.deepEqual(segments("a+b (c)", searchTerms('"+b ("')).map((x) => x.hit), [false, true, false], "regex characters are literal");
  assert.deepEqual(segments("a+b (c)", searchTerms("+b (")).map((x) => x.hit), [false, true, false, true, false], "terms highlight separately");
  assert.deepEqual(segments("plain", []), [{ text: "plain", hit: false }]);
});

test("folder tail of a file card (FIX-08, meta.dir)", () => {
  const raw = String.raw;
  assert.equal(pathTail(raw`C:\Users\me\Documents`), raw`…\me\Documents`);
  assert.equal(pathTail(raw`C:\Users\me\Pictures\Trip` + "\\"), raw`…\Pictures\Trip`);
  assert.equal(pathTail(raw`C:\Projects`), raw`C:\Projects`);
  assert.equal(pathTail("C:\\"), "C:\\");
  assert.equal(pathTail("C:"), "C:\\");
  assert.equal(pathTail(raw`\\server\share`), raw`\\server\share`);
  assert.equal(pathTail(raw`\\server\share\team\specs`), raw`…\team\specs`);
  assert.equal(pathTail("/home/me/docs"), "…/me/docs");
  assert.equal(pathTail(raw`C:\a\b\c`, 1), raw`…\c`);
  // No dir (older records, non-files) → nothing to show.
  assert.equal(pathTail(undefined), "");
  assert.equal(pathTail(null), "");
  assert.equal(pathTail("   "), "");
});

test("highlighting treats е and ё as one letter, like the search", () => {
  assert.deepEqual(segments("Ещё отчёт", searchTerms("еще")), [{ text: "Ещё", hit: true }, { text: " отчёт", hit: false }]);
  assert.deepEqual(segments("отчет", searchTerms("отчёт")), [{ text: "отчет", hit: true }]);
});

// ── days (the scroll landmark, `date:` filters) ──
// Node re-reads TZ when it is assigned, so one process can stand in several places.
function inZone(tz, run) {
  const before = process.env.TZ;
  process.env.TZ = tz;
  try {
    run();
  } finally {
    if (before === undefined) delete process.env.TZ;
    else process.env.TZ = before;
  }
}
const at = (y, mo, d, h = 0, mi = 0, s = 0, ms = 0) => new Date(y, mo - 1, d, h, mi, s, ms).getTime();

test("a day turns at local midnight, in any time zone", () => {
  for (const tz of ["Europe/Moscow", "America/New_York", "Asia/Ho_Chi_Minh", "Pacific/Kiritimati", "UTC"]) {
    inZone(tz, () => {
      const now = at(2026, 12, 24, 0, 0, 1);
      assert.equal(dayName(at(2026, 12, 24), now, "ru"), "today", tz);
      assert.equal(dayName(at(2026, 12, 23, 23, 59, 59, 999), now, "ru"), "yesterday", `${tz}: a second after midnight`);
      assert.equal(dayName(at(2026, 12, 23), now, "ru"), "yesterday", tz);
      assert.deepEqual(dayName(at(2026, 12, 22, 23, 59, 59, 999), now, "ru"), { date: "Вторник, 22 декабря" }, tz);
      assert.equal(startOfDay(now), at(2026, 12, 24));
      assert.equal(startOfDay(now, 24), at(2026, 11, 30), "across a month");
    });
  }
  // The same instant is another day elsewhere.
  const instant = Date.UTC(2026, 11, 23, 22, 0);
  inZone("Europe/Moscow", () => assert.equal(dayName(instant, Date.UTC(2026, 11, 24, 9), "en"), "today"));
  inZone("UTC", () => assert.equal(dayName(instant, Date.UTC(2026, 11, 24, 9), "en"), "yesterday"));
});

test("days with a clock change are 23 and 25 hours long", () => {
  inZone("Europe/Berlin", () => {
    // 2026-10-25 has 25 hours, 2026-03-29 has 23.
    assert.equal(startOfDay(at(2026, 10, 26, 12), 1), at(2026, 10, 25));
    assert.equal(dayName(at(2026, 10, 25, 0, 30), at(2026, 10, 26, 0, 10), "en"), "yesterday");
    assert.equal(startOfDay(at(2026, 3, 30, 0, 30), 1), at(2026, 3, 29));
    assert.equal(dayName(at(2026, 3, 28, 23, 50), at(2026, 3, 30, 0, 30), "en").date, "Saturday, March 28");
  });
});

test("older days: weekday and date; another year — with the year; a clock set back — today", () => {
  const now = at(2026, 1, 2, 15);
  assert.deepEqual(dayName(at(2025, 12, 30), now, "en"), { date: "December 30, 2025" });
  assert.equal(dayName(at(2025, 12, 30), now, "ru").date.startsWith("30 декабря 2025"), true);
  assert.equal(dayName(at(2026, 1, 1, 9), now, "en"), "yesterday", "across the new year");
  assert.equal(dayName(now + 3_600_000, now, "en"), "today");
});
