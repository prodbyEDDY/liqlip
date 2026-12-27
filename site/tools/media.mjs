#!/usr/bin/env node
// Makes the pictures of site/media: the wallpapers (src/folds.ts), the desktop of the screenshot demo
// (desk.html) the first pictures of the demos and the link previews. Run after changing one of them or the look of the
// app: `node site/tools/media.mjs`, with Playwright installed.
import { readFileSync, writeFileSync, mkdtempSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const site = fileURLToPath(new URL("..", import.meta.url));
const root = join(site, "..");
const work = mkdtempSync(join(tmpdir(), "liqlip-media-"));
const { chromium } = createRequire(import.meta.url)("playwright");

const TYPES = { ".html": "text/html", ".woff2": "font/woff2", ".png": "image/png", ".js": "text/javascript", ".css": "text/css", ".webp": "image/webp" };
const server = createServer((req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  const file = path.startsWith("/work/") ? join(work, path.slice(6)) : join(root, path);
  res.setHeader("content-type", path === "/" ? "text/html" : (TYPES[extname(file)] ?? "application/octet-stream"));
  try {
    res.end(path === "/" ? "<!doctype html>" : readFileSync(file));
  } catch {
    res.writeHead(404).end();
  }
}).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const { outputFiles } = await build({ entryPoints: [join(site, "src/folds.ts")], bundle: true, write: false, format: "iife", globalName: "folds" });
const page = await browser.newPage();
await page.goto(origin);
await page.addScriptTag({ content: outputFiles[0].text });
/** A PNG of the work folder as a WebP of site/media. */
async function webp(png, out, quality) {
  const data = await page.evaluate(
    async ([src, q]) => {
      const image = Object.assign(new Image(), { src });
      await image.decode();
      const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
      canvas.getContext("2d").drawImage(image, 0, 0);
      return canvas.toDataURL("image/webp", q);
    },
    [`/work/${png}?${out}`, quality],
  );
  writeFileSync(join(site, "media", out), Buffer.from(data.split(",")[1], "base64"));
}
for (const name of ["say", "clipboard", "shots", "end"]) {
  const png = await page.evaluate((scene) => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 2560, height: 1600 });
    folds.painter(canvas, folds.SCENES[scene])(folds.SCENES[scene].shape, 0);
    return canvas.toDataURL("image/png");
  }, name);
  writeFileSync(join(work, `${name}.png`), Buffer.from(png.split(",")[1], "base64"));
  await webp(`${name}.png`, `wall-${name}.webp`, 0.8);
}

const windows = {};
for (const [scene, size, width, height] of [["desk", "large", 1280, 800], ["desk", "small", 700, 1008], ["record", "large", 1280, 800], ["record", "small", 700, 1008]]) {
  for (const lang of ["en", "ru"]) {
    const desk = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
    await desk.goto(`${origin}/site/tools/desk.html?lang=${lang}&scene=${scene}&wall=/work/${scene === "desk" ? "shots" : "clipboard"}.png`, { waitUntil: "networkidle" });
    await desk.evaluate(() => document.fonts.ready);
    await desk.screenshot({ path: join(work, "desk.png") });
    await webp("desk.png", `${scene === "desk" ? "desk" : "desk-record"}-${size}-${lang}.webp`, 0.88);
    // Topmost first, in pixels of the picture: what Windows would tell the overlay.
    (windows[scene] ??= {})[size] = await desk.evaluate(() =>
      [...document.querySelectorAll(".win")].reverse().map((el, i) => {
        const { x, y, width: w, height: h } = el.getBoundingClientRect();
        return { x: x * 2, y: y * 2, w: w * 2, h: h * 2, children: [], id: i + 1 };
      }),
    );
  }
}
writeFileSync(join(site, "demo/desk.json"), `${JSON.stringify(windows, null, 2)}\n`);

// The demos in the middle of what they show, for the time until they load.
const { buildDemos } = await import("../demo/build.mjs");
await buildDemos(join(work, "demo"));
for (const lang of ["en", "ru"]) {
  for (const [name, size, width, height, ready] of [
    ["picker", "large", 1280, 800, "[data-card='35'].is-current"],
    ["picker", "small", 500, 720, "[data-card='35'].is-current"],
    ["capture", "large", 1280, 800, ".tb__btn[aria-label*='Ctrl+Z']:not(:disabled)"],
    ["capture", "small", 700, 1008, ".tb__btn[aria-label*='Ctrl+Z']:not(:disabled)"],
    ["record", "large", 1280, 800, ".message canvas"],
    ["record", "small", 700, 1008, ".message canvas"],
  ]) {
    const demo = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: size === "small" && name === "picker" ? 2 : 1.5 });
    await demo.goto(`${origin}/work/demo/${name}.html?lang=${lang}&mock-live=0&mock-position=${size === "small" ? "right" : "center"}`);
    await demo.locator(ready).first().waitFor();
    await demo.waitForTimeout(250);
    await demo.screenshot({ path: join(work, "demo.png") });
    await webp("demo.png", `${name}-${size}-${lang}.webp`, 0.85);
    await demo.close();
  }
}

// The picture of a link to the site.
for (const lang of ["en", "ru"]) {
  const { h1, lead } = (await import(`../content/${lang}/home.mjs`)).default;
  const card = await browser.newPage({ viewport: { width: 1200, height: 630 } });
  await card.goto(`${origin}/site/tools/desk.html?lang=${lang}&wall=/work/say.png`);
  await card.evaluate(
    ([title, text]) => {
      document.querySelectorAll(".win").forEach((el) => el.remove());
      document.body.insertAdjacentHTML("beforeend", `<div style="display:grid;align-content:end;gap:26px;height:100%;padding:0 64px 60px;color:#fff"><b style="font-size:138px;font-weight:650;letter-spacing:-.045em;line-height:.95">${title}</b><span style="max-width:22em;font-size:34px;letter-spacing:-.02em;line-height:1.3;color:#dcdcdc">${text}</span><b style="position:absolute;top:54px;font-size:38px;font-weight:650;letter-spacing:-.03em">Liqlip</b></div>`);
    },
    [h1.replace(/(?<!\.) /g, "\u00a0"), lead],
  );
  await card.evaluate(() => document.fonts.ready);
  await card.waitForTimeout(300);
  await card.screenshot({ path: join(site, `media/og-${lang}.png`) });
}
await browser.close();
server.close();
