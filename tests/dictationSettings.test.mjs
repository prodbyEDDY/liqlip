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
  assert.equal(L.polishErrorKey("invalid: key"), "settings.dict.claude.error.key");
  assert.equal(L.polishErrorKey("failed: network"), "settings.dict.claude.error.network");
  assert.equal(L.polishErrorKey("failed: timeout"), "settings.dict.claude.error.timeout");
  assert.equal(L.polishErrorKey("failed: forbidden"), "settings.dict.claude.error.forbidden");
  assert.equal(L.polishErrorKey("failed: credits"), "settings.dict.claude.error.credits");
  assert.equal(L.polishErrorKey("failed: 529"), "settings.dict.claude.error.other");
  for (const e of ["disk_full", "network", "checksum", "io", "http_404", "weird", null]) assert.ok(L.en[L.modelErrorKey(e)], String(e));
  assert.equal(L.modelErrorKey("http_503"), "settings.dict.model.error.http");
});

test("catalog filters combine; the search knows languages by name", () => {
  const name = (c) => ({ ru: "русский", kk: "казахский" })[c] ?? c;
  const f = (over) => ids(L.filterModels(catalog, { text: "", language: "", streaming: false, ...over }, name));
  assert.equal(f({}).length, 46);
  assert.deepEqual(f({ text: "казах" }), ["gigaam-multilingual"]);
  assert.ok(f({ text: "WHISPER turbo" }).every((id) => id.includes("turbo")));
  const ru = f({ language: "ru", streaming: true });
  assert.ok(ru.length > 0 && ru.every((id) => catalog.find((m) => m.id === id).streaming));
  assert.ok(L.onDisk("paused") && L.onDisk("ready") && !L.onDisk("none"), "an unfinished download is findable");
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

// The numbers the advice rests on, read from the real catalog.
const real = (await readFile(new URL("../src-tauri/src/dictation/engine/catalog_data.rs", import.meta.url), "utf8"))
  .split(/\n    Entry \{/)
  .slice(1)
  .map((e) => {
    const field = (k) => e.match(new RegExp(`\\b${k}: ([^\\n]*?),\\n`))[1];
    return {
      id: JSON.parse(field("id")),
      name: JSON.parse(field("name")),
      languages: [...field("languages").matchAll(/"(\w+)"/g)].map((m) => m[1]),
      languageCount: Number(field("language_count")),
      punctuation: field("punctuation") === "true",
      recommended: field("recommended") === "true",
      accuracy: Number(field("accuracy")),
      speed: Number(field("speed")),
      sizeBytes: [...e.matchAll(/\bsize: ([\d_]+)/g)].reduce((n, m) => n + Number(m[1].replaceAll("_", "")), 0),
    };
  });
const PC = { gpu: true, cores: 16 };
const advise = (models, lang, pc = PC, state = none) => L.adviseModels(models, lang, pc, state).map((a) => `${a.role}:${a.model.id}`);

test("advice: one best model and at most two others, each for its own reason", () => {
  assert.ok(real.length >= 80 && real.every((m) => m.sizeBytes > 0 && m.languages.length > 0), "the real catalog is read");
  assert.deepEqual(advise(real, "ru"), ["best:gigaam-v4-ru-en", "light:tinyasr-en-ru-uk", "wide:parakeet-ultra"]);
  assert.equal(advise(real, "en")[0], "best:parakeet-ultra");
  assert.deepEqual(advise(real, "ru", { gpu: false, cores: 4 }).sort(), advise(real, "ru").sort(), "a modest computer changes the order, not the reasons");
  for (const lang of ["de", "ja", "kk", "am", "xx"]) {
    const list = L.adviseModels(real, lang, PC, none);
    assert.equal(list[0].role, "best", lang);
    assert.equal(new Set(list.map((a) => a.model.id)).size, list.length, `${lang}: no model twice`);
    if (lang !== "xx") assert.ok(list[0].model.languages.includes(lang), `${lang}: the best one knows the language`);
  }
  assert.deepEqual(L.adviseModels([], "ru", PC, none), []);
});

test("the first run offers the light model, unless one is here or it does not know the language", () => {
  const start = (lang, state = none) => L.starterModel(real, lang, PC, state).map((a) => a.model.id);
  assert.deepEqual(start("ru"), ["tinyasr-en-ru-uk"]);
  assert.deepEqual(start("en"), ["tinyasr-en-ru-uk"]);
  assert.deepEqual(start("ru", (id) => (id === "parakeet-ultra" ? "ready" : "none")), ["parakeet-ultra"]);
  assert.notDeepEqual(start("de"), ["tinyasr-en-ru-uk"]);
});

test("advice: a model already on disk goes first — nothing to download", () => {
  assert.equal(advise(real, "ru", PC, (id) => (id === "parakeet-ultra" ? "ready" : "none"))[0], "best:parakeet-ultra");
  assert.equal(advise(catalog, "ru", PC, (id) => (id === "whisper-tiny" ? "ready" : "none"))[0], "best:whisper-tiny", "even when it is not recommended");
  assert.equal(advise(catalog, "ru", PC, (id) => (id === "whisper-tiny" ? "downloading" : "none"))[0], "best:gigaam-v3-e2e-rnnt");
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
  assert.deepEqual(L.triggerIssue("rctrl", cur, HK, [{ input: "RCtrl", mode: "hold" }]), { kind: "other" }, "one key cannot start two things");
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

test("clean-up: the key shape", () => {
  assert.equal(L.keyLooksValid("sk-ant-api03-" + "x".repeat(30)), true);
  assert.equal(L.keyLooksValid("sk-ant"), false);
  assert.equal(L.keyLooksValid("some words copied by accident here"), false);
});

test("clean-up: the page names every service and the model that Rust uses there", async () => {
  const rust = await readFile(new URL("../src-tauri/src/dictation/polish/provider.rs", import.meta.url), "utf8");
  const fn = rust.slice(rust.indexOf("pub fn default_model"), rust.indexOf("pub fn base"));
  const models = Object.fromEntries([...fn.matchAll(/PolishProvider::(\w+) => "([^"]+)"/g)].map((m) => [m[1].toLowerCase(), m[2]]));
  assert.deepEqual(Object.keys(models), Object.keys(L.SERVICES));
  const plain = (name) => name.toLowerCase().replace(/[^a-z0-9]/g, "");
  for (const [id, model] of Object.entries(models)) assert.equal(plain(model.split("/").at(-1)), plain(L.SERVICES[id].model), id);
});

test("every settings.dict key built from a value exists", async () => {
  const src = await readFile(new URL("../src-tauri/src/model.rs", import.meta.url), "utf8");
  const block = src.slice(src.indexOf("enum DictationErrorCode"));
  const codes = [...block.slice(block.indexOf("{") + 1, block.indexOf("}")).matchAll(/^\s*([A-Z]\w+),/gm)].map((m) => m[1].replace(/(?!^)([A-Z])/g, "_$1").toLowerCase());
  assert.ok(codes.length >= 11, "read the codes from model.rs");
  for (const c of codes) assert.ok(L.en[`settings.dict.error.${c}`], c);
  for (const f of ["triggers", "editTriggers", "replacements", "vocabulary", "polish.prompt"]) assert.ok(S.fieldErrorKey(`dictation.${f}`, "invalid") in L.en && S.fieldErrorKey(`dictation.${f}`, "invalid") !== "settings.error.invalid", f);
});
