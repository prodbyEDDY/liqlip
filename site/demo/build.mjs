// Builds the live demos: the app's own windows, as `pnpm build` does, with their browser mock given
// the records of seed.ts and the desktop of shots.ts.
import { copyFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { build } from "vite";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../..");

/** Our file instead of a part of the mock, for the mock only: our file may import the original. */
const INSTEAD = [
  ["./seed", /ipc\/mock\/clips\.ts$/, "seed.ts"],
  ["./shots", /ipc\/mock\/index\.ts$/, "shots.ts"],
  // The card of a recording asks the app for its first picture.
  [join(root, "src/lib/platform"), /windows\/shots\/stack\.ts$/, "still.ts"],
];

export async function buildDemos(outDir) {
  await build({
    configFile: false,
    root: here,
    base: "./",
    logLevel: "warn",
    plugins: [
      {
        name: "demo-mock",
        enforce: "pre",
        resolveId(id, from = "") {
          const hit = INSTEAD.find(([name, file]) => id === name && file.test(from.replaceAll("\\", "/")));
          return hit ? join(here, hit[2]) : null;
        },
      },
      svelte({ configFile: join(root, "svelte.config.js") }),
      tailwindcss(),
    ],
    resolve: { alias: { $lib: join(root, "src/lib") } },
    define: { __TAURI_BUILD__: "false" },
    build: { outDir, emptyOutDir: true, target: "es2022", assetsInlineLimit: 0, chunkSizeWarningLimit: 2000, rollupOptions: { input: { picker: join(here, "picker.html"), capture: join(here, "capture.html"), record: join(here, "record.html") } } },
  });
  await copyFile(join(here, "boot.js"), join(outDir, "boot.js"));
}
