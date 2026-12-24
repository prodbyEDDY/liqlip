// Motion tokens (design-system.md §6): one source of durations and curves, its JS mirror, the
// native delays that wait for an exit, and a guard against stray values.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const read = (p) => readFileSync(new URL(`../${p}`, import.meta.url), "utf8");
const css = read("src/app.css");
const root = css.slice(0, css.indexOf(':root[data-input="key"]'));
const token = (name) => Number(new RegExp(`--${name}: (\\d+)ms`).exec(root)?.[1]);
const rustMs = (file, name) => Number(new RegExp(`${name}[^=\\n]*= Duration::from_millis\\((\\d+)\\)`).exec(read(file))?.[1]);

test("the JS mirror equals app.css", async () => {
  const src = read("src/lib/motion/index.ts");
  const names = [...src.matchAll(/^ {2}(\w+): (\d+),$/gm)];
  assert.ok(names.length >= 3);
  for (const [, name, ms] of names) assert.equal(Number(ms), token(`dur-${name}`), name);
  assert.equal(Number(/TIP_DELAY = (\d+)/.exec(src)[1]), token("tip-delay"));
});

test("everything leaves faster than it comes, and nothing is over 300 ms", () => {
  for (const enter of ["pop", "modal", "notice", "move"]) {
    assert.ok(token("dur-exit") < token(`dur-${enter}`), enter);
    assert.ok(token(`dur-${enter}`) <= 300, enter);
  }
});

test("a key press gets its answer without an animation", () => {
  const block = css.slice(css.indexOf(':root[data-input="key"]')).split("}")[0];
  for (const name of ["press", "pop", "move", "modal"]) assert.match(block, new RegExp(`--dur-${name}: 0ms`));
});

test("native windows are hidden after the exit has finished", async () => {
  const grace = rustMs("src-tauri/src/picker/mod.rs", "HIDE_GRACE");
  assert.ok(grace >= token("dur-exit") + 40, "two frames and IPC on top of the exit");
  assert.equal(Number(/RELEASE_MS = (\d+)/.exec(read("src/windows/picker/shelf.svelte.ts"))[1]), grace);

  const hud = await importTs("src/windows/hud/toast.ts");
  const hudMs = Number(/HUD_MS: u64 = (\d+)/.exec(read("src-tauri/src/picker/hud.rs"))[1]);
  assert.ok(hud.VISIBLE_MS + token("dur-exit") + 40 <= hudMs);

  const qao = await importTs("src/windows/shots/qao.ts");
  assert.ok(qao.SHRINK_MS >= Math.max(token("dur-exit"), token("dur-move")) + 16);
});

test("components take durations and curves from the tokens", () => {
  const files = readdirSync(new URL("../src", import.meta.url), { recursive: true })
    .map((f) => `src/${f.replaceAll("\\", "/")}`)
    .filter((f) => f.endsWith(".svelte") && !f.startsWith("src/windows/dictation/"));
  assert.ok(files.length > 50);
  const known = new Set([...root.matchAll(/--(?:dur|ease|tr|tip)-[\w-]+(?=:)/g)].map((m) => m[0]));
  for (const f of files) {
    const style = read(f).split("<style>")[1] ?? "";
    for (const [decl] of style.matchAll(/(?:transition|animation)[\w-]*:[^;{}]+;/g)) {
      assert.doesNotMatch(decl, /\b\d*\.?\d+m?s\b(?!-)|cubic-bezier|\ball\b|ease-in\b(?!-out)/, `${f}: ${decl}`);
    }
    for (const [name] of read(f).matchAll(/--(?:dur|ease|tr|tip)-(?!dx|edge)[\w-]+/g)) assert.ok(known.has(name), `${f}: ${name}`);
  }
});
