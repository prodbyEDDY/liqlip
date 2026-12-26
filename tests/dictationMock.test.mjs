// The dictation mock: the phases the overlay page is built on, downloads, the key, and the
// validation mirror of settings.rs::validate_dictation.
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const { mockInvoke, mockListen, validate, MOCK_DEFAULTS } = await importTs("src/lib/ipc/mock/index.ts", "src/lib/ipc/mock/bus.ts", "src/lib/ipc/mock/settings.ts");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (ok) => {
  for (let i = 0; i < 400 && !ok(); i++) await wait(5);
  assert.ok(ok(), "timed out");
};
const collect = (event) => {
  const got = [];
  return [got, mockListen(event, (p) => got.push(p))];
};
const patch = async (over) => {
  const s = await mockInvoke("settings_get", {});
  await mockInvoke("settings_set", { settings: { ...s, dictation: { ...s.dictation, ...over } } });
};
const ID = "gigaam-v3-e2e-rnnt";

test("without a model a dictation ends with no_model and returns to idle", async () => {
  const [states, off] = collect("dictation:state");
  await mockInvoke("dictation_toggle", {});
  await until(() => states.at(-1)?.phase === "idle");
  off();
  assert.deepEqual(states.map((s) => s.phase), ["starting", "error", "idle"]);
  assert.equal(states[1].error, "no_model");
  await assert.rejects(mockInvoke("dictation_try_start", {}), /^failed: no_model/);
});

test("download: progress, the check, ready; pause keeps the bytes, cancel drops them", async () => {
  const [events, off] = collect("dictation:model");
  await mockInvoke("dictation_model_download", { id: ID });
  await until(() => events.at(-1)?.state === "ready");
  off();
  assert.ok(events.every((e) => e.id === ID));
  assert.deepEqual([...new Set(events.map((e) => e.state))], ["downloading", "verifying", "ready"]);
  await mockInvoke("dictation_model_download", { id: "whisper-base" });
  await mockInvoke("dictation_model_pause", { id: "whisper-base" });
  const state = async (id) => (await mockInvoke("dictation_models", {})).find((m) => m.id === id).state;
  assert.equal(await state("whisper-base"), "paused");
  await mockInvoke("dictation_model_cancel", { id: "whisper-base" });
  assert.equal(await state("whisper-base"), "none");
  await assert.rejects(mockInvoke("dictation_model_download", { id: "nope" }), /^not_found: /);
});

test("toggle runs the whole cycle with levels and growing partials", async () => {
  await patch({ model: ID });
  const [states, off1] = collect("dictation:state");
  const [levels, off2] = collect("dictation:level");
  const [partials, off3] = collect("dictation:partial");
  await mockInvoke("dictation_toggle", {});
  await until(() => levels.length > 2 && partials.length > 1);
  await mockInvoke("dictation_toggle", {});
  await until(() => states.at(-1)?.phase === "idle");
  off1(), off2(), off3();
  assert.deepEqual(states.map((s) => s.phase), ["starting", "listening", "transcribing", "inserting", "idle"]);
  assert.equal(new Set(states.map((s) => s.session)).size, 1);
  assert.equal(states[1].target.name, "Google Chrome");
  assert.ok(states[1].startedAt > 0 && states[2].startedAt === null);
  assert.ok(levels.every((l) => l.session === states[0].session && l.level >= 0 && l.level <= 1));
  assert.ok(partials[1].committed.startsWith(partials[0].committed));
});

test("cancel stops at once and nothing follows", async () => {
  const [states, off] = collect("dictation:state");
  await mockInvoke("dictation_toggle", {});
  await until(() => states.at(-1)?.phase === "listening");
  await mockInvoke("dictation_cancel", {});
  await wait(30);
  off();
  assert.deepEqual(states.map((s) => s.phase), ["starting", "listening", "idle"]);
});

test("try it returns the text, follows the rules and uses the service only with its key", async () => {
  await patch({ removeFillers: true, polish: { ...MOCK_DEFAULTS.dictation.polish, enabled: true, preset: "notes" } });
  await mockInvoke("dictation_try_start", {});
  const local = await mockInvoke("dictation_try_stop", {});
  assert.equal(local.polishMs, 0);
  assert.ok(local.text && local.text !== local.rawText && !/\bum\b|э-э/.test(local.text));
  assert.deepEqual(await mockInvoke("dictation_key_set", { provider: "anthropic", key: "sk-ant-api03-abcdefgh1234" }), { present: true, hint: "1234" });
  await mockInvoke("dictation_try_start", {});
  const polished = await mockInvoke("dictation_try_stop", {});
  assert.ok(polished.polishMs > 0 && polished.text.startsWith("—"));
  // Another service has a key of its own.
  assert.deepEqual(await mockInvoke("dictation_key_status", { provider: "gemini" }), { present: false, hint: "" });
  await patch({ polish: { ...MOCK_DEFAULTS.dictation.polish, provider: "gemini" } });
  await mockInvoke("dictation_try_start", {});
  assert.equal((await mockInvoke("dictation_try_stop", {})).polishMs, 0);
  await mockInvoke("dictation_key_clear", { provider: "anthropic" });
  await assert.rejects(mockInvoke("dictation_key_test", { provider: "anthropic" }), /^invalid: key/);
  await assert.rejects(mockInvoke("dictation_try_stop", {}), /^invalid: /);
});

test("a model belongs to its service", () => {
  const prev = structuredClone(MOCK_DEFAULTS);
  prev.dictation.polish.model = "claude-opus-5-6";
  const next = structuredClone(prev);
  next.dictation.polish.provider = "openai";
  const r = validate(prev, next);
  assert.deepEqual([r.next.dictation.polish.model, r.errors], ["", []]);
});

test("dictation settings are validated like settings.rs", () => {
  const bad = {
    triggers: [{ input: "RAlt", mode: "auto" }, { input: "ralt", mode: "hold" }],
    editTriggers: [{ input: " ", mode: "hold" }],
    language: "r",
    threads: 65,
    unloadAfterMin: -2,
    silenceStopSec: 61,
    maxMinutes: 0,
    replacements: [{ from: " ", to: "" }],
    vocabulary: ["я".repeat(101)],
  };
  const polish = { timeoutSec: 1, prompt: "x".repeat(4001), translateTo: "", model: "x".repeat(101) };
  const input = structuredClone(MOCK_DEFAULTS);
  Object.assign(input.dictation, bad);
  Object.assign(input.dictation.polish, polish);
  const { next, errors } = validate(MOCK_DEFAULTS, input);
  assert.deepEqual(next.dictation, MOCK_DEFAULTS.dictation, "every bad field keeps its old value");
  assert.deepEqual(errors.map((e) => e.field).sort(), [...Object.keys(bad).map((k) => `dictation.${k}`), ...Object.keys(polish).map((k) => `dictation.polish.${k}`)].sort());
  const good = structuredClone(MOCK_DEFAULTS);
  Object.assign(good.dictation, { triggers: [], unloadAfterMin: -1, threads: 64, maxMinutes: 60, language: "ru", vocabulary: ["Liqlip"], replacements: [{ from: "a", to: "" }] });
  assert.deepEqual(validate(MOCK_DEFAULTS, good).errors, []);
});
