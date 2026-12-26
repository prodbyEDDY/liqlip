#!/usr/bin/env node
// Makes the pictures of the settings window on the app's browser mock: three pages for the main README in
// both themes (docs/media) and the page of the article about files (media/transcribe-<lang>.webp). Run it
// after changing the look of the settings: `pnpm dev`, then `node site/tools/settings.mjs`, with
// Playwright installed.
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const { chromium } = createRequire(import.meta.url)("playwright");
const browser = await chromium.launch();
const page = await browser.newPage({ deviceScaleFactor: 2 });

// What the mock holds in Russian, for the English pictures.
const ENGLISH = {
  "Работа": "Work",
  "Код": "Code",
  "Созвон с командой 24 декабря.mp4": "Team call, December 24.mp4",
  "Всем привет, сегодня разбираем, как мы переехали на новую базу и что из этого вышло.": "Hi everyone, today we go through how we moved to the new database and what came of it.",
  "Начнём с цифр. До переезда запрос за месяц шёл четыре секунды, сейчас меньше ста миллисекунд, и это без единой правки в приложении.":
    "The numbers first. A query for a month took four seconds before the move. Now it takes under a hundred milliseconds, with no change in the app.",
  "Главная ошибка была в том, что мы начали с самой большой таблицы. Не делайте так.": "Our main mistake was to start with the biggest table. Don't do that.",
  "Правильный порядок такой: сначала справочники, потом история, и только потом всё, во что пишут прямо сейчас.":
    "The right order is reference tables first, then history, and only then whatever is being written to right now.",
  "Отдельно про откат. Мы держали обе базы две недели, и один раз это нас спасло.": "A word about rolling back. We kept both databases for two weeks, and once it saved us.",
  "На вопросы отвечу в конце, а пока покажу график.": "I'll take questions at the end. First, a chart.",
};

/** The settings window at `width` × `height` after a click on each of `clicks`, as a PNG. `query` — see src/lib/ipc/mock/bus.ts. */
async function shoot(query, clicks, lang, theme, width, height, scale = 2) {
  const win = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: scale, colorScheme: theme, locale: lang, reducedMotion: "reduce" });
  if (lang === "en")
    await win.route("**/ipc/mock/*.ts*", async (route) => {
      const response = await route.fetch();
      let body = await response.text();
      for (const [ru, en] of Object.entries(ENGLISH)) body = body.replaceAll(`"${ru}"`, `"${en}"`);
      await route.fulfill({ response, body });
    });
  await win.goto(`http://localhost:1430/settings.html?mock-live=0&${query}`, { waitUntil: "networkidle" });
  // The mock starts as a first launch, and says goodbye to it with a toast.
  const button = (name) => win.getByRole("button", { name, exact: true }).first();
  const skip = win.getByRole("button", { name: /^(Skip|Пропустить)$/ });
  while (await skip.isVisible()) await skip.click();
  await win.mouse.move(0, height - 1);
  const toast = win.getByText(/^(Liqlip is ready|Liqlip готов)/).first();
  await toast.waitFor();
  await toast.waitFor({ state: "hidden" });
  for (const name of clicks) await button(name).click();
  await win.mouse.move(0, height - 1);
  await win.evaluate(() => (document.activeElement?.blur(), document.fonts.ready));
  await win.waitForTimeout(800);
  const png = await win.screenshot();
  await win.close();
  return `data:image/png;base64,${png.toString("base64")}`;
}

// On a transparent ground with the corners and the shadow of a window, since GitHub has two themes too.
await page.setViewportSize({ width: 1056, height: 776 });
for (const [name, query, ...clicks] of [
  ["settings", "mock-dict=ready"],
  ["dictation", "", "Dictation", "Models"],
  ["transcribe", "mock-transcribe=done&mock-dict=ready", "Transcribe files"],
]) {
  for (const theme of ["light", "dark"]) {
    const src = await shoot(query, clicks, "en", theme, 960, 680);
    await page.setContent(`<style>body{margin:0}img{display:block;width:960px;margin:40px 48px 56px;border-radius:12px;box-shadow:0 12px 32px rgb(0 0 0/.22)}</style><img src="${src}">`);
    await page.locator("img").evaluate((img) => img.decode());
    await page.screenshot({ path: join(root, `docs/media/${name}-${theme}.png`), omitBackground: true });
  }
}

for (const lang of ["en", "ru"]) {
  const src = await shoot("mock-transcribe=done&mock-dict=ready", [lang === "ru" ? "Расшифровка файлов" : "Transcribe files"], lang, "light", 1088, 680, 1920 / 1088);
  const webp = await page.evaluate(async (data) => {
    const image = Object.assign(new Image(), { src: data });
    await image.decode();
    const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
    canvas.getContext("2d").drawImage(image, 0, 0);
    return canvas.toDataURL("image/webp", 0.9);
  }, src);
  writeFileSync(join(root, `site/media/transcribe-${lang}.webp`), Buffer.from(webp.split(",")[1], "base64"));
}
await browser.close();
