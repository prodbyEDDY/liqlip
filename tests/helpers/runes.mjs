// Bundle `src/` modules that use Svelte runes (`*.svelte.ts`) for node:test — like
// `bundle.mjs::importTs`, with the rune modules compiled by Svelte's own `compileModule`
// (https://svelte.dev/docs/svelte/svelte-compiler#compileModule). State, deriveds and effects
// run for real; nothing is rendered (no DOM).
import { readFile } from "node:fs/promises";
import { build, transform } from "esbuild";
import { compileModule } from "svelte/compiler";
import { root } from "./bundle.mjs";

const runes = {
  name: "svelte-runes",
  setup(b) {
    b.onLoad({ filter: /\.svelte\.ts$/ }, async ({ path }) => {
      const ts = await readFile(path, "utf8");
      // `verbatimModuleSyntax`-free strip: type-only imports are dropped by esbuild itself.
      const { code } = await transform(ts, { loader: "ts", target: "es2022" });
      return { contents: compileModule(code, { filename: path, generate: "client" }).js.code, loader: "js" };
    });
  },
};

/** Import TS / rune modules (paths relative to the repo root) as ONE module (shared state). */
export async function importRunes(...entries) {
  const out = await build({
    stdin: { contents: entries.map((e) => `export * from ${JSON.stringify("./" + e)};`).join("\n"), resolveDir: root, loader: "ts", sourcefile: "entry.ts" },
    absWorkingDir: root,
    bundle: true,
    write: false,
    format: "esm",
    platform: "neutral",
    target: "es2022",
    mainFields: ["module", "main"],
    conditions: ["browser", "production"],
    define: { "import.meta.env.DEV": "false", __TAURI_BUILD__: "false" },
    alias: { $lib: "./src/lib" },
    plugins: [runes],
    logLevel: "silent",
  });
  return import("data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64"));
}
