#!/usr/bin/env node
// Films the dictation of the site's first screen for the top of the README and the releases:
// docs/media/dictation-live.webp. The overlay in it is the app's own code (src/lib/overlay/), so film it
// again after a change there: `node site/tools/film.mjs`, with Playwright and ffmpeg installed.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, renameSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build as esbuild } from "esbuild";
import { build } from "../build.mjs";
import en from "../content/en/home.mjs";

const { chromium } = createRequire(import.meta.url)("playwright");
const target = fileURLToPath(new URL("../../docs/media/dictation-live.webp", import.meta.url));
const work = mkdtempSync(join(tmpdir(), "liqlip-film-"));
const STEP = 25;
const SIZE = { width: 840, height: 440 };

// Only the desktop, the chat and the capsule, at the size the README shows them.
const SCENE = `
  .top, .hero > :not(.chat), main > :not(.hero), .end, .foot, body::before { display: none !important }
  html, body { padding: 0; background: none }
  .hero { display: flex; align-items: flex-end; justify-content: center; border-radius: 28px; background: var(--wall) center / cover; height: 100vh; min-height: 0 }
  .chat { width: 640px; height: 396px; padding: 0 28px 104px; border-radius: 28px 28px 0 0; font-size: 18px }
  .chat-name { display: none }
  .capsule { zoom: 1.3; bottom: 22px }
`;

const out = await build({ out: join(work, "site"), site: "http://film.test/" });
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".webp": "image/webp", ".svg": "image/svg+xml" };
const server = createServer((req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  try {
    const data = readFileSync(join(out, path.endsWith("/") ? `${path}index.html` : path));
    res.setHeader("content-type", TYPES[extname(path)] ?? "text/html");
    res.end(data);
  } catch {
    res.writeHead(404).end();
  }
}).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage({ viewport: SIZE, deviceScaleFactor: 2 });
await page.clock.install({ time: 0 });
await page.addInitScript((css) => addEventListener("DOMContentLoaded", () => document.head.append(Object.assign(document.createElement("style"), { textContent: css }))), SCENE);
await page.goto(`http://127.0.0.1:${server.address().port}/`);
await page.evaluate(() => document.fonts.ready);
// The wallpaper stands still, but drawn for this size: the picture of the site shows its compression.
const { outputFiles } = await esbuild({ entryPoints: [fileURLToPath(new URL("../src/folds.ts", import.meta.url))], bundle: true, write: false, format: "iife", globalName: "folds" });
await page.addScriptTag({ content: outputFiles[0].text });
await page.evaluate(({ width, height }) => {
  const canvas = Object.assign(document.createElement("canvas"), { width: width * 2, height: height * 2 });
  folds.painter(canvas, folds.SCENES.hero)(folds.SCENES.hero.shape, 0);
  document.documentElement.style.setProperty("--wall", `url(${canvas.toDataURL("image/png")})`);
}, SIZE);
await page.clock.pauseAt(1000);

/** One step of the page's clock. CSS animations have their own clock and are moved by hand. */
const step = async () => {
  await page.clock.runFor(STEP);
  return page.evaluate((ms) => {
    for (const a of document.getAnimations()) {
      if (a.playState !== "paused") {
        a.pause();
        a.currentTime = 0;
      } else if (a.currentTime + ms >= a.effect.getComputedTiming().endTime) a.finish();
      else a.currentTime += ms;
    }
    return document.querySelector(".lines p:last-child")?.textContent;
  }, STEP);
};

// One round of the conversation, from its first line to the same moment of the next round.
const [first, , third] = en.chat.lines.map(([, text]) => text);
while ((await step()) === first);
while ((await step()) !== first);
const frames = join(work, "frames");
mkdirSync(frames);
const file = (n) => join(frames, `${String(n).padStart(4, "0")}.png`);
let count = 0;
/** The words of the second phrase are all there: a good picture where the film doesn't play. */
let cover = 0;
for (let last = first, was = first; !(was !== first && last === first); count++) {
  was = last;
  await page.screenshot({ path: file(count), omitBackground: true });
  if (await page.evaluate((third) => document.querySelector(".lines p:last-child")?.textContent === third && /jacket/.test(document.querySelector("[data-part=line]").textContent), third)) cover ||= count + 8;
  last = await step();
}
await browser.close();
server.close();
// The film is a loop, so it can start anywhere.
for (let i = 0; i < cover; i++) renameSync(file(i), file(count + i));

const run = spawnSync("ffmpeg", ["-y", "-v", "error", "-framerate", String(1000 / STEP), "-start_number", String(cover), "-i", join(frames, "%04d.png"), "-c:v", "libwebp_anim", "-loop", "0", "-quality", "82", "-compression_level", "4", target], { stdio: "inherit" });
if (run.status !== 0) process.exit(1);
console.log(`${count} frames, ${(count * STEP) / 1000} s, ${Math.round(readFileSync(target).length / 1024)} KB: ${target}\n${frames}`);
