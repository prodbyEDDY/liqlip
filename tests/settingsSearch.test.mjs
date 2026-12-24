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
  }
  // v1.1 keys
  for (const k of ["general", "picker", "hotkeys", "storage", "privacy", "snippets", "screenshot", "dictation", "ocr", "import", "about"]) {
    assert.ok(L.SECTION_KEYS.includes(L.resolveTarget(k)?.section), k);
  }
  assert.equal(L.resolveTarget("ocr").section, "screenshot");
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
      assert.ok(ui.includes(`"${key}"`) || dynamic.some((d) => key.startsWith(d)) || key.startsWith("settings.hotkeys.") || key.startsWith("settings.shot.hotkey."), `${key} is shown`);
    }
    assert.ok(L.SECTION_KEYS.includes(p.section), p.section);
    if (p.fold) assert.ok(ui.includes(`<Fold id="${p.fold}"`), `fold ${p.fold}`);
    if (p.section === "dictation") assert.ok(p.tab, `${p.label}: dictation places name their page`);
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
  assert.equal(first("стереть"), "settings.privacy.recent", "the group title counts too");
  assert.equal(first("папка скриншоты"), "settings.shot.folder", "words may come from the title and the section");
  assert.ok(find("startup", L.en).slice(0, 2).some((p) => p.label === "settings.general.autostart"));
  assert.equal(first("dark", L.en), "settings.general.theme");
  assert.equal(first("password", L.en), "settings.privacy.respectMarkers");
  assert.deepEqual(find("ффф"), []);
  assert.deepEqual(find("  "), []);
  assert.ok(find("с").length <= 12, "a short list");
});
