// Where things are in the settings: sections, keys of merged sections, search (Ctrl+F).
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import { importTs, root } from "./helpers/bundle.mjs";

const L = await importTs("src/windows/settings/sections.ts", "src/windows/settings/search.ts", "src/lib/i18n/en.ts", "src/lib/i18n/ru.ts");
const find = (q, dict = L.ru) => L.searchPlaces(q, (k) => dict[k], (k) => dict[`${k}.desc`] ?? "");
const first = (q, dict) => find(q, dict)[0]?.label;

const walk = (dir) => readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? walk(join(dir, n)) : [join(dir, n)]));
const sources = walk(join(root, "src/windows/settings")).filter((f) => f.endsWith(".svelte"));
const ui = sources.map((f) => readFileSync(f, "utf8")).join("\n");

test("every section has a title; keys the shelf, the thumbnails and the tray use still lead somewhere", () => {
  for (const k of L.SECTION_KEYS) {
    assert.ok(L.en[L.sectionTitleKey(k)] && L.ru[L.sectionTitleKey(k)], k);
    assert.deepEqual(L.resolveTarget(k), { section: k });
    assert.ok(L.PLACES.some((p) => p.section === k && p.label === L.sectionTitleKey(k)), `${k} is found by its name`);
    if (L.parentOf(k)) assert.ok(L.SECTION_KEYS.includes(L.parentOf(k)), k);
  }
  // v1.1 keys
  for (const k of ["general", "picker", "hotkeys", "storage", "privacy", "snippets", "screenshot", "dictation", "ocr", "import", "about"]) {
    assert.ok(L.SECTION_KEYS.includes(L.resolveTarget(k)?.section), k);
  }
  assert.equal(L.resolveTarget("ocr").section, "history");
  assert.equal(L.resolveTarget("clipboard").section, "window");
  assert.equal(L.resolveTarget(" Storage ").section, "history");
  for (const bad of ["nope", "", null, undefined, "toString", "onboarding"]) assert.equal(L.resolveTarget(bad), null, String(bad));
  // what the other windows really ask for
  const asked = walk(join(root, "src")).filter((f) => /\.(ts|svelte)$/.test(f) && !f.includes("settings")).flatMap((f) => [...readFileSync(f, "utf8").matchAll(/settingsOpen\("(\w+)"\)/g)].map((m) => m[1]));
  assert.ok(asked.length >= 4);
  for (const k of asked) assert.ok(L.resolveTarget(k), k);
});

test("every place of the search exists: its title is a text the settings show, its fold is there", () => {
  const seen = new Set();
  const dynamic = [...ui.matchAll(/t\(`(settings\.[\w.]*)\$\{/g)].map((m) => m[1]);
  for (const p of [...L.PLACES, ...Object.values(L.ALIASES)]) {
    for (const key of [p.label, p.near, p.group].filter(Boolean)) {
      assert.ok(L.en[key] && L.ru[key], `${key} has a text`);
      assert.ok(ui.includes(`"${key}"`) || dynamic.some((d) => key.startsWith(d)) || key.startsWith("settings.section.") || key.startsWith("settings.hotkeys.") || key.startsWith("settings.shot.hotkey."), `${key} is shown`);
    }
    assert.ok(L.SECTION_KEYS.includes(p.section), p.section);
    if (p.fold) assert.ok(ui.includes(`<Fold id="${p.fold}"`), `fold ${p.fold}`);
  }
  for (const p of L.PLACES) {
    assert.ok(!seen.has(p.label), `${p.label} twice`);
    seen.add(p.label);
  }
});

test("search: words people use, in both languages, whatever the case and ё", () => {
  assert.equal(first("пароль"), "settings.privacy.respectMarkers");
  assert.equal(first("ТЕМНАЯ"), "settings.general.theme");
  assert.equal(first("ножницы"), "settings.shot.hotkey.shotRegion");
  assert.equal(first("автозагрузка"), "settings.general.autostart");
  assert.equal(first("видеокарта"), "settings.dict.device");
  assert.equal(first("микрофон"), "settings.dict.mic");
  assert.equal(first("скриншоты"), "settings.section.screenshot", "a page stands above its rows");
  assert.equal(first("стереть"), "settings.privacy.recent", "the group title counts too");
  assert.equal(first("папка скриншоты"), "settings.shot.folder", "words may come from the title and the section");
  assert.ok(find("startup", L.en).slice(0, 2).some((p) => p.label === "settings.general.autostart"));
  assert.equal(first("dark", L.en), "settings.general.theme");
  assert.equal(first("password", L.en), "settings.privacy.respectMarkers");
  assert.deepEqual(find("ффф"), []);
  assert.deepEqual(find("  "), []);
  assert.ok(find("с").length <= 12, "a short list");
});

test("search: the way people ask — other endings, whole phrases, the wrong keyboard layout", () => {
  const top = (q, label, dict) => assert.ok(find(q, dict).slice(0, 3).some((p) => p.label === label), `${q} → ${find(q, dict).map((p) => p.label).join(", ") || "nothing"}`);
  for (const [q, label] of [
    ["обновление", "settings.update"],
    ["горячие клавиши", "settings.section.hotkeys"],
    ["новая папка", "settings.section.folders"],
    ["создать папку", "settings.section.folders"],
    ["где сохраняются снимки", "settings.shot.folder"],
    ["освободить место", "settings.storage.maxSize"],
    ["год", "settings.storage.retention"],
    ["15 минут", "settings.privacy.recent"],
    ["новый компьютер", "settings.import.backup"],
    ["кнопка мыши", "settings.dict.trigger.record"],
    ["трей", "settings.general.autostart"],
    ["plain", "settings.picker.alwaysPlain"],
    ["звук снимка", "settings.shot.sound"],
    ["банк", "settings.privacy.ignored"],
    ["пауза истории", "settings.privacy.pause"],
    ["удалить историю", "settings.storage.clearHistory"],
    ["gfgrf", "settings.section.folders"],
    ["ключ claude", "settings.dict.claude.key"],
    ["gemini", "settings.dict.claude.provider"],
    ["поменять клавишу скриншота", "settings.shot.hotkey.shotRegion"],
    ["горячая клавиша скриншота", "settings.shot.hotkey.shotRegion"],
    ["остановить историю на час", "settings.privacy.pause"],
    ["исключить приложение", "settings.privacy.ignored"],
    ["выключать музыку", "settings.dict.muteAudio"],
    ["где открывается окно", "settings.picker.position"],
    ["сменить модель", "settings.section.models"],
    ["заменить слово", "settings.dict.replacements"],
    ["отключить обновления", "settings.update"],
    ["новый пк", "settings.import.backup"],
    ["как удалить всё", "settings.storage.clearAll"],
    ["интернет", "settings.section.privacy"],
    ["как мне сделать тёмную тему пожалуйста", "settings.general.theme"],
  ]) top(q, label);
  for (const [q, label] of [
    ["where are screenshots saved", "settings.shot.folder"],
    ["shortcuts", "settings.section.hotkeys"],
    ["mouse button", "settings.dict.trigger.record"],
    ["ыефкегз", "settings.general.autostart"],
    ["move to a new pc", "settings.import.backup"],
    ["change language", "settings.general.language"],
    ["turn off sounds", "settings.dict.sounds"],
  ]) top(q, label, L.en);
  assert.ok(find("удалить").length >= 3, "every way to erase");
});
