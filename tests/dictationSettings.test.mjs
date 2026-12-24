// Settings → Dictation: pure logic (src/windows/settings/dictation/logic.ts).
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const L = await importTs("src/windows/settings/dictation/logic.ts", "src/lib/ipc/mock/dictationCatalog.ts", "src/lib/i18n/en.ts");
const S = await importTs("src/windows/settings/logic.ts");
const catalog = L.mockCatalog();
const none = () => "none";
const ids = (list) => list.map((m) => m.id);
const HK = S.HOTKEY_DEFAULTS;

test("command errors: the dictation code is found in the detail or the code", () => {
  assert.equal(L.dictErrorCode("failed: no_mic"), "no_mic");
  assert.equal(L.dictErrorCode("failed: mic_denied: 0x80070005"), "mic_denied");
  assert.equal(L.dictErrorCode("no_model"), "no_model");
  assert.equal(L.dictErrorCode(new Error("busy: a dictation is running")), "failed");
  assert.equal(L.dictErrorCode(undefined), "failed");
  assert.equal(L.claudeErrorKey("invalid: key"), "settings.dict.claude.error.key");
  assert.equal(L.claudeErrorKey("failed: network"), "settings.dict.claude.error.network");
  assert.equal(L.claudeErrorKey("failed: timeout"), "settings.dict.claude.error.timeout");
  assert.equal(L.claudeErrorKey("failed: 529"), "settings.dict.claude.error.other");
  for (const e of ["disk_full", "network", "checksum", "io", "http_404", "weird", null]) assert.ok(L.en[L.modelErrorKey(e)], String(e));
  assert.equal(L.modelErrorKey("http_503"), "settings.dict.model.error.http");
});

test("catalog filters combine; the search knows languages by name", () => {
  const name = (c) => ({ ru: "русский", kk: "казахский" })[c] ?? c;
  const f = (over, state = none) => ids(L.filterModels(catalog, { ...L.NO_FILTER, ...over }, state, name));
  assert.equal(f({}).length, 46);
  assert.deepEqual(f({ text: "казах" }), ["gigaam-multilingual"]);
  assert.ok(f({ text: "WHISPER turbo" }).every((id) => id.includes("turbo")));
  const ru = f({ language: "ru", streaming: true });
  assert.ok(ru.length > 0 && ru.every((id) => catalog.find((m) => m.id === id).streaming));
  assert.deepEqual(f({ downloaded: true }), []);
  const state = (id) => (id === "whisper-tiny" ? "paused" : id === "canary-1b-v2" ? "ready" : "none");
  assert.deepEqual(f({ downloaded: true }, state).sort(), ["canary-1b-v2", "whisper-tiny"], "an unfinished download is findable");
  assert.equal(L.filterActive({ ...L.NO_FILTER, text: "  " }), false);
  assert.equal(L.filterActive({ ...L.NO_FILTER, gpu: true }), true);
});

test("sorting is stable whatever the order of the catalog", () => {
  for (const s of L.MODEL_SORTS) assert.deepEqual(ids(L.sortModels(catalog, s)), ids(L.sortModels([...catalog].reverse(), s)), s);
  const size = L.sortModels(catalog, "size").map((m) => m.sizeBytes);
  assert.deepEqual(size, [...size].sort((a, b) => a - b));
  const best = L.sortModels(catalog, "recommended", "ru");
  assert.ok(best[0].recommended);
  const rest = best.filter((m) => !m.recommended).map((m) => m.languages.includes("ru"));
  assert.equal(rest.lastIndexOf(true) + 1, rest.filter(Boolean).length, "models that know the user's language go first");
});

test("first run: up to four, the user's language first, what is on disk before that", () => {
  const ru = L.starterModels(catalog, "ru", none);
  assert.equal(ru.length, 4);
  assert.ok(ru.every((m) => m.recommended && m.languages.includes("ru")));
  const lt = L.starterModels(catalog, "ru", (id) => (id === "parakeet-ultra" ? "ready" : "none"));
  assert.equal(lt[0].id, "parakeet-ultra");
  const own = L.starterModels(catalog, "en", (id) => (id === "whisper-tiny" ? "ready" : "none"));
  assert.equal(own[0].id, "whisper-tiny", "a downloaded model is offered even when it is not recommended");
  assert.equal(L.starterModels(catalog.map((m) => ({ ...m, recommended: false })), "en", none).length, 4);
  assert.deepEqual(L.starterModels([], "en", none), []);
});

test("languages: the own one leads, the rest is a number", () => {
  assert.deepEqual(L.languageSummary({ languages: ["en", "ru", "de"], languageCount: 25 }, "ru"), { codes: ["ru", "en"], more: 23 });
  assert.deepEqual(L.languageSummary({ languages: ["ru"], languageCount: 1 }, "ru"), { codes: ["ru"], more: 0 });
  assert.deepEqual(L.languageSummary({ languages: ["en", "fr", "de"], languageCount: 1 }, "ru"), { codes: ["en", "fr"], more: 1 });
  assert.deepEqual(L.catalogLanguages(catalog).slice(0, 2), ["ru", "en"]);
});

test("disk use leaves out the files of Liquid Tools and counts partial downloads", () => {
  const m = [{ id: "a", sizeBytes: 100 }, { id: "b", sizeBytes: 50, reused: true }, { id: "c", sizeBytes: 80 }, { id: "d", sizeBytes: 9 }];
  const st = { a: "ready", b: "ready", c: "paused", d: "none" };
  assert.deepEqual(L.diskUse(m, (id) => st[id], () => 30), { bytes: 130, count: 1 });
});

test("time left and percent", () => {
  assert.equal(L.timeLeft(0, 100, 0), null);
  assert.equal(L.timeLeft(100, 100, 5), null);
  assert.deepEqual(L.timeLeft(0, 12, 1), { key: "settings.dict.eta.seconds", n: 15 });
  assert.deepEqual(L.timeLeft(0, 58, 1), { key: "settings.dict.eta.minutes", n: 1 });
  assert.deepEqual(L.timeLeft(0, 3569, 1), { key: "settings.dict.eta.minutes", n: 59 });
  assert.deepEqual(L.timeLeft(0, 3600, 1), { key: "settings.dict.eta.hours", n: 1 });
  assert.equal(L.percent(999, 1000), 99, "never 100 before the end");
  assert.equal(L.percent(5, 0), 0);
});

test("triggers: names on the keycaps and the checks before saving", () => {
  assert.deepEqual(L.triggerParts("Ctrl + RAlt"), [{ text: "Ctrl" }, { key: "settings.dict.key.RAlt" }]);
  assert.deepEqual(L.triggerParts("Super + F13"), [{ text: "Win" }, { text: "F13" }]);
  for (const k of ["LCtrl", "RCtrl", "LAlt", "RAlt", "LShift", "RShift", "LWin", "RWin", "Mouse4", "Mouse5", "MouseMiddle"]) assert.ok(L.en[L.triggerParts(k)[0].key], k);
  const cur = [{ input: "RAlt", mode: "auto" }];
  assert.deepEqual(L.triggerIssue("ralt", cur, HK), { kind: "duplicate" });
  assert.deepEqual(L.triggerIssue("Alt + V", cur, HK), { kind: "hotkey", action: "summon" });
  assert.deepEqual(L.triggerIssue("PrtSc", cur, HK), { kind: "hotkey", action: "shotRegion" });
  for (const k of ["A", "Space", "Shift + A", "Enter", "5"]) assert.deepEqual(L.triggerIssue(k, cur, HK), { kind: "typing" }, k);
  for (const k of [...L.QUICK_TRIGGERS.slice(1), "Ctrl + Alt + LShift", "Shift + F5", "Ctrl + Space", "MouseMiddle", "Super + H", "RShift"]) assert.equal(L.triggerIssue(k, cur, HK), null, k);
  const eight = Array.from({ length: 8 }, (_, i) => ({ input: `F${i + 13}`, mode: "auto" }));
  assert.deepEqual(L.triggerIssue("RAlt", eight, HK), { kind: "limit" });
});

test("replacements and vocabulary follow the limits of settings.rs", () => {
  const list = [{ from: "Почта", to: "a@b.c" }];
  assert.equal(L.replacementIssue("  ", "x", list), "empty");
  assert.equal(L.replacementIssue("почта ", "x", list), "exists");
  assert.equal(L.replacementIssue("почта", "x", list, 0), null, "the row itself is not a duplicate");
  assert.equal(L.replacementIssue("a".repeat(201), "", list), "tooLong");
  assert.equal(L.replacementIssue("a", "b".repeat(2001), list), "tooLong");
  assert.equal(L.replacementIssue("слово", "", list), null, "an empty result removes the word");
  const r = L.addWords(["Liqlip"], "liqlip, Kubernetes;  Анна   Смирнова\nkubernetes\n" + "я".repeat(101));
  assert.deepEqual(r, { words: ["Liqlip", "Kubernetes", "Анна Смирнова"], added: 2, skipped: 1 });
  assert.equal(L.addWords(Array.from({ length: 1000 }, (_, i) => `w${i}`), "one, two").skipped, 2);
});

test("Claude: the key shape and the model name", () => {
  assert.equal(L.keyLooksValid("sk-ant-api03-" + "x".repeat(30)), true);
  assert.equal(L.keyLooksValid("sk-ant"), false);
  assert.equal(L.keyLooksValid("some words copied by accident here"), false);
  assert.equal(L.claudeModelName("claude-haiku-5-5"), "Claude Haiku 5.5");
  assert.equal(L.claudeModelName("claude-opus-5"), "Claude Opus 5");
  assert.equal(L.claudeModelName("my-proxy"), "my-proxy");
});

test("every settings.dict key built from a value exists", async () => {
  const src = await readFile(new URL("../src-tauri/src/model.rs", import.meta.url), "utf8");
  const block = src.slice(src.indexOf("enum DictationErrorCode"));
  const codes = [...block.slice(block.indexOf("{") + 1, block.indexOf("}")).matchAll(/^\s*([A-Z]\w+),/gm)].map((m) => m[1].replace(/(?!^)([A-Z])/g, "_$1").toLowerCase());
  assert.ok(codes.length >= 11, "read the codes from model.rs");
  for (const c of codes) assert.ok(L.en[`settings.dict.error.${c}`], c);
  for (const f of ["triggers", "replacements", "vocabulary", "polish.prompt"]) assert.ok(S.fieldErrorKey(`dictation.${f}`, "invalid") in L.en && S.fieldErrorKey(`dictation.${f}`, "invalid") !== "settings.error.invalid", f);
});
