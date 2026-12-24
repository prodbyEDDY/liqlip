#!/usr/bin/env node
// Builds the site into site/dist: `pnpm site`. No framework: every page is plain HTML that reads
// without scripts, since most AI crawlers don't run them. How to change it: site/README.md.
import { readFileSync } from "node:fs";
import { copyFile, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { build as esbuild } from "esbuild";
import { CHECKED, COMPARE, RELEASES, REPO, SOURCES } from "./facts.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);

export const LANGS = ["en", "ru"];
export const ARTICLES = ["wispr-flow-alternative", "spokenly-alternative", "superwhisper-alternative", "tinyasr", "free-dictation-windows"];
/** The day the texts were last changed; goes to the sitemap and the structured data. */
const UPDATED = "2026-12-24";

const UI = {
  en: { skip: "Skip to content", model: "40 MB model", compare: "Compare", other: "Русский", home: "Home", compareTitle: "Compare", project: "Project", releases: "Releases", issues: "Issues", license: "License: GPL-3.0", questions: "Questions", updated: "Updated 24 December 2026.", marks: "Wispr Flow, Spokenly, superwhisper, Aqua Voice and other names belong to their owners. Liqlip is not connected with them.", ownerNote: "Made by prodbyEDDY." },
  ru: { skip: "К содержанию", model: "Модель на 40 МБ", compare: "Сравнение", other: "English", home: "Главная", compareTitle: "Сравнения", project: "Проект", releases: "Версии", issues: "Сообщить о проблеме", license: "Лицензия GPL-3.0", questions: "Вопросы", updated: "Обновлено 24 декабря 2026.", marks: "Wispr Flow, Spokenly, superwhisper, Aqua Voice и другие названия принадлежат их владельцам. Liqlip с ними не связан.", ownerNote: "Автор prodbyEDDY." },
};

// ── Text ────────────────────────────────────────────────────────────────────

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const strip = (html) => html.replace(/<[^>]+>/g, "").replace(/&amp;/g, "&");

/** Inline Markdown: `code`, **bold**, [link](address). */
const inline = (s) =>
  esc(s)
    .replace(/`([^`]+)`/g, "<kbd>$1</kbd>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>');
/** Keeps a number with what follows it on one line: "2 000", "12 $", "39 MB". Text only, no attributes. */
const glue = (html) => html.replace(/>[^<]+/g, (text) => text.replace(/(\d) (?=\d{3}(?!\d)|[$%]|[MGМГ][BБ]|ms|мс)/g, "$1\u00a0"));
const plain = (s) => s.replace(/[`*]/g, "").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1");

/** The little Markdown the articles use: headings, paragraphs, "- " lists and tables. */
function markdown(text) {
  const blocks = text.trim().split(/\n{2,}/);
  return blocks
    .map((b, i) => {
      const heading = b.match(/^(#{2,3}) (.+)$/);
      if (heading) return `<h${heading[1].length}>${inline(heading[2])}</h${heading[1].length}>`;
      if (b.startsWith("- ")) return `<ul>${b.split("\n").map((l) => `<li>${inline(l.slice(2))}</li>`).join("")}</ul>`;
      if (b.startsWith("|")) {
        const rows = b.split("\n").filter((r) => !/^\|[-|]+$/.test(r)).map((r) => r.slice(1, -1).split("|").map((c) => c.trim()));
        return table(rows[0], rows.slice(1), inline);
      }
      return `<p${i === 0 ? ' class="lead"' : ""}>${inline(b)}</p>`;
    })
    .join("\n");
}

function table(columns, rows, cell = esc, size = columns.length > 5 ? "wide" : columns.length > 3 ? "mid" : "") {
  const us = columns.findIndex((c) => /^(Liqlip|TinyASR)/.test(c));
  const cls = (i) => (i === us ? ' class="us"' : "");
  return `<div class="scroll" tabindex="0" role="region" aria-label="${esc(columns.filter(Boolean).join(", "))}"><table${size ? ` class="${size}"` : ""}><thead><tr>${columns.map((c, i) => (c ? `<th scope="col"${cls(i)}>${cell(c)}</th>` : "<td></td>")).join("")}</tr></thead><tbody>${rows
    .map((r) => `<tr>${r.map((c, i) => (i === 0 ? `<th scope="row">${cell(c)}</th>` : `<td${cls(i)}>${cell(c)}</td>`)).join("")}</tr>`)
    .join("")}</tbody></table></div>`;
}

async function article(lang, slug) {
  const raw = (await readFile(join(here, "content", lang, `${slug}.md`), "utf8")).replace(/\r\n/g, "\n");
  const [, head, body] = raw.match(/^---\n([\s\S]+?)\n---\n([\s\S]+)$/);
  const meta = Object.fromEntries(head.split("\n").map((l) => [l.slice(0, l.indexOf(":")), l.slice(l.indexOf(":") + 2)]));
  // The questions are the part after "## Questions"; they also go to the structured data.
  const faq = body.slice(body.indexOf(`## ${UI[lang].questions}\n`)).split(/\n### /).slice(1).map((q) => {
    const [question, ...answer] = q.trim().split(/\n+/);
    return [question, plain(answer.join(" "))];
  });
  return { ...meta, slug, body, faq };
}

// ── Pictures ────────────────────────────────────────────────────────────────

/** Width and height from the header of a lossy-with-alpha or extended WebP. */
function webpSize(file) {
  const b = readFileSync(file);
  if (b.toString("latin1", 12, 16) !== "VP8X") throw new Error(`${file}: expected an extended WebP`);
  return [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1];
}

/** A screenshot in both themes; `dark` pins the dark one, for sections that are always dark. */
function shot(base, name, alt, { dark = false } = {}) {
  const set = (theme) => `${base}media/${name}-${theme}-800.webp 800w, ${base}media/${name}-${theme}.webp 1600w`;
  const first = dark ? "dark" : "light";
  const [w, h] = webpSize(join(here, "media", `${name}-${first}.webp`));
  const sizes = 'sizes="(max-width: 860px) 92vw, 1000px"';
  return `<picture>${dark ? "" : `<source media="(prefers-color-scheme: dark)" type="image/webp" srcset="${set("dark")}" ${sizes}>`}<img src="${base}media/${name}-${first}.webp" srcset="${set(first)}" ${sizes} width="${w}" height="${h}" loading="lazy" decoding="async" alt="${esc(alt)}"></picture>`;
}

const LOGO = `<svg viewBox="0 0 24 24" aria-hidden="true"><mask id="gap" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24"><path fill="#fff" d="M0 0h24v24H0z"/><rect x="7.25" y=".75" width="9.5" height="6" rx="3"/></mask>${readFileSync(join(root, "design/logo.svg"), "utf8")
  .match(/<path fill="#000000" mask[^>]+>/)[0]
  .replace("#000000", "currentColor")
  .replace("liqlip-clip-gap", "gap")}<rect x="8.25" y="1.75" width="7.5" height="4" rx="2" fill="currentColor"/></svg>`;

/** The liquid at rest; the same curve as `rest` in src/main.ts. */
function wave(cls = "") {
  let d = "M0 160V";
  for (let i = 0; i <= 90; i++) {
    const u = i / 90;
    const y = (80 + 15 * Math.sin(u * 7.4 + 0.6) + 7 * Math.sin(u * 15.1 + 2)).toFixed(1);
    d += i ? `L${(i * (1200 / 90)).toFixed(1)} ${y}` : y;
  }
  return `<svg class="wave${cls}" viewBox="0 0 1200 160" preserveAspectRatio="none" aria-hidden="true"><path fill="currentColor" d="${d}V160Z"/></svg>`;
}

/** The markup of the app's overlay (src/windows/dictation/Dictation.svelte), for its `Stage`. */
const CAPSULE = `<div class="capsule" data-part="group" aria-hidden="true"><canvas class="halo" data-part="halo"></canvas><div class="half l"><div class="pill" data-part="leftPill"></div></div><div class="half r"><div class="pill" data-part="rightPill"></div></div><div class="text" data-part="textRight"><div class="start" data-part="textLeft"><span class="line" data-part="line"></span><div class="beam" data-part="beam"></div><div class="veil s" data-part="startVeil"></div></div><div class="veil e" data-part="endVeil"></div></div><canvas class="rim" data-part="rim"></canvas><div class="disc" data-part="disc"><canvas data-part="liquid"></canvas></div><div class="clip" data-part="messageRight"><div class="clip" data-part="messageLeft"><div data-part="message"></div></div></div><div class="check" data-part="check"><svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2 8.6 6.1 12.7 14 3.6" pathLength="1" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" data-part="tick"/></svg></div></div>`;

// ── Pages ───────────────────────────────────────────────────────────────────

const pathOf = (lang, slug) => `${lang === "en" ? "" : `${lang}/`}${slug ? `${slug}/` : ""}`;

function homeBody(t, ctx) {
  const { base, link, lang, buttons } = ctx;
  const points = (list) => `<div class="points">${list.map(([h, p]) => `<div><h3>${h}</h3><p>${p}</p></div>`).join("")}</div>`;
  const list = (items) => `<ul class="plain">${items.map((i) => `<li>${i}</li>`).join("")}</ul>`;
  return `
<section class="section hero">
  <div class="hero-text"><h1>${t.h1}</h1><p class="lead">${t.lead}</p>${buttons}<p class="note">${t.under}</p></div>
  <div class="sea">
    ${wave()}
    <div class="float" data-afloat><div class="app" data-demo="${esc(JSON.stringify(t.phrases))}">
      <header>${t.app}</header>
      <p class="typed"><span data-typed>${t.phrases.join(" ")}</span><span class="caret"></span></p>
      ${CAPSULE}
      <button class="key" type="button" data-key aria-label="${t.keyLabel}">${t.key[0]}<small>${t.key[1]}</small></button>
    </div></div>
  </div>
</section>
<section class="section ink"><div class="in">
  <div class="head"><h2>${t.size.h2}</h2><p class="lead">${t.size.lead}</p></div>
  <div class="size">
    <div class="scale"><p class="big"><b>${t.size.big[0]}</b>${t.size.big[1]}</p><i></i><p class="small"><b>${t.size.small[0]}</b>${t.size.small[1]}</p></div>
    <div class="pairs">${t.size.pairs.map(([h, a, b]) => `<div><h3>${h}</h3><div class="bar us" style="--w:${a[1]}">${a[0]}</div><div class="bar" style="--w:${b[1]}">${b[0]}</div></div>`).join("")}</div>
  </div>
  <p class="note after">${link(t.size.note)}</p>
</div></section>
${wave(" up")}
<section class="section"><div class="in">
  <div class="head"><h2>${t.how.h2}</h2><p class="lead">${t.how.lead}</p></div>
  ${points(t.how.points)}
  <figure class="shot">${shot(base, "dictation", t.how.alt)}</figure>
</div></section>
<section class="section" id="compare"><div class="in" style="padding-top:0">
  <div class="head"><h2>${t.compare.h2}</h2><p class="lead">${t.compare.lead}</p></div>
  ${table(COMPARE[lang].columns, COMPARE[lang].rows)}
  <p class="note after">${link(t.compare.note)}</p>
</div></section>
${wave()}
<section class="section ink"><div class="in">
  <div class="head"><h2>${t.privacy.h2}</h2><p class="lead">${t.privacy.lead}</p></div>
  ${points(t.privacy.points)}
</div></section>
${wave(" up")}
<section class="section"><div class="in">
  <div class="duo"><div><h2>${t.clip.h2}</h2><p class="lead" style="margin-top:20px">${t.clip.lead}</p>${list(t.clip.list)}</div><figure>${shot(base, "shelf", t.clip.alt)}</figure></div>
  <div class="duo flip"><div><h2>${t.shots.h2}</h2><p class="lead" style="margin-top:20px">${t.shots.lead}</p>${list(t.shots.list)}</div><figure>${shot(base, "capture", t.shots.alt)}</figure></div>
</div></section>
<section class="section" id="faq"><div class="in" style="padding-top:0">
  <h2>${t.faq.h2}</h2>
  <div class="faq">${t.faq.items.map(([q, a]) => `<div><h3>${q}</h3><p>${a}</p></div>`).join("")}</div>
</div></section>
`;
}

function articleBody(a, ctx) {
  const { t, ui, href, link, buttons } = ctx;
  return `
<section class="section"><article class="in article">
  <nav class="crumbs" aria-label="breadcrumb"><a href="${href("")}">Liqlip</a> / ${esc(a.name)}</nav>
  <h1>${esc(a.h1)}</h1>
  ${link(markdown(a.body)).replace('</p>', `</p>\n${buttons}`)}
  <p class="note">${ui.updated} ${ui.marks}</p>
</article></section>
`;
}

function structured({ lang, slug, page, url, home, site, version }) {
  const app = {
    "@type": "SoftwareApplication",
    "@id": `${site}#app`,
    name: "Liqlip",
    url: site,
    description: home.description,
    applicationCategory: "UtilitiesApplication",
    applicationSubCategory: "Dictation software",
    operatingSystem: "Windows 10, Windows 11",
    softwareVersion: version,
    fileSize: "26 MB",
    isAccessibleForFree: true,
    license: "https://www.gnu.org/licenses/gpl-3.0.html",
    offers: { "@type": "Offer", price: 0, priceCurrency: "USD" },
    downloadUrl: RELEASES,
    installUrl: RELEASES,
    screenshot: `${site}media/shelf-light.webp`,
    image: `${site}icon-512.png`,
    sameAs: [REPO],
    author: { "@type": "Person", name: "prodbyEDDY", url: "https://github.com/prodbyEDDY" },
    featureList: [...home.how.points, ...home.privacy.points].map(([h]) => h).concat(home.clip.list, home.shots.list),
  };
  const faq = slug ? page.faq : home.faq.items;
  return {
    "@context": "https://schema.org",
    "@graph": [
      app,
      { "@type": "WebSite", "@id": `${site}#site`, url: site, name: "Liqlip", inLanguage: LANGS },
      {
        "@type": "WebPage",
        "@id": url,
        url,
        name: page.title,
        description: page.description,
        inLanguage: lang,
        dateModified: UPDATED,
        isPartOf: { "@id": `${site}#site` },
        about: { "@id": `${site}#app` },
      },
      { "@type": "FAQPage", "@id": `${url}#faq`, inLanguage: lang, mainEntity: faq.map(([q, a]) => ({ "@type": "Question", name: q, acceptedAnswer: { "@type": "Answer", text: strip(a) } })) },
      ...(slug
        ? [{ "@type": "BreadcrumbList", itemListElement: [{ "@type": "ListItem", position: 1, name: "Liqlip", item: `${site}${pathOf(lang, "")}` }, { "@type": "ListItem", position: 2, name: page.name, item: url }] }]
        : []),
    ],
  };
}

function document({ lang, slug, page, home, articles, site, version }) {
  const base = new URL(site).pathname;
  const ui = UI[lang];
  const href = (s, l = lang) => base + pathOf(l, s);
  const url = site + pathOf(lang, slug);
  // {slug} in the home texts, page:slug in the articles, {s.name} for a source.
  const link = (html) =>
    html
      .replace(/\{s\.(\w+)\}/g, (_, s) => SOURCES[s])
      .replace(/\{([a-z-]+)\}/g, (_, s) => href(s))
      .replace(/href="page:([a-z-]+)"/g, (_, s) => `href="${href(s)}"`);
  const buttons = `<div class="buttons"><a class="button main" data-download href="${RELEASES}">${home.download}</a><a class="button" href="${REPO}">${home.source}</a></div>`;
  const ctx = { base, lang, t: home, ui, href, link, buttons };
  const other = lang === "en" ? "ru" : "en";
  const t = { ...home, lead: link(home.lead) };
  const body = glue(slug ? articleBody(page, ctx) : homeBody(t, ctx));
  const json = JSON.stringify(structured({ lang, slug, page, url, home, site, version })).replace(/</g, "\\u003c");
  return `<!doctype html>
<html lang="${lang}" class="nojs">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(page.title)}</title>
<meta name="description" content="${esc(page.description)}">
<link rel="canonical" href="${url}">
${LANGS.map((l) => `<link rel="alternate" hreflang="${l}" href="${site + pathOf(l, slug)}">`).join("\n")}
<link rel="alternate" hreflang="x-default" href="${site + pathOf("en", slug)}">
<link rel="alternate" type="text/markdown" href="${url}index.md">
<meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1">
<meta name="theme-color" content="#ffffff" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#1c1c1c" media="(prefers-color-scheme: dark)">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Liqlip">
<meta property="og:title" content="${esc(page.title)}">
<meta property="og:description" content="${esc(page.description)}">
<meta property="og:url" content="${url}">
<meta property="og:locale" content="${lang === "en" ? "en_US" : "ru_RU"}">
<meta property="og:image" content="${site}og-${lang}.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="${esc(home.h1)}">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="${base}icon.svg" type="image/svg+xml">
<link rel="icon" href="${base}icon-512.png" sizes="512x512" type="image/png">
<link rel="apple-touch-icon" href="${base}icon-512.png">
<link rel="preload" href="${base}inter-latin.woff2" as="font" type="font/woff2" crossorigin>
${lang === "ru" ? `<link rel="preload" href="${base}inter-cyrillic.woff2" as="font" type="font/woff2" crossorigin>\n` : ""}<link rel="stylesheet" href="${base}style.css">
<script>document.documentElement.classList.remove("nojs")</script>
<script type="module" src="${base}main.js"></script>
<script type="application/ld+json">${json}</script>
</head>
<body>
<a class="skip" href="#main">${ui.skip}</a>
<header class="top"><a class="home" href="${href("")}">${LOGO}Liqlip</a><a class="wide" href="${href("tinyasr")}">${ui.model}</a><a class="wide" href="${href("")}#compare">${ui.compare}</a><a class="wide" href="${REPO}">GitHub</a><a href="${href(slug, other)}" hreflang="${other}" lang="${other}">${ui.other}</a></header>
<main id="main">${body}
</main>
${wave()}
<footer class="section ink">
<div class="in end"><h2>${home.end.h2}</h2><p class="lead">${home.end.lead}</p>${buttons}</div>
<div class="foot">
<nav aria-label="${ui.compareTitle}"><h2>${ui.compareTitle}</h2>${articles.map((a) => `<a href="${href(a.slug)}">${esc(a.name)}</a>`).join("")}</nav>
<nav aria-label="${ui.project}"><h2>${ui.project}</h2><a href="${REPO}">GitHub</a><a href="${REPO}/releases">${ui.releases}</a><a href="${REPO}/issues">${ui.issues}</a><a href="${REPO}/blob/main/LICENSE">${ui.license}</a></nav>
<p class="note">${ui.ownerNote} ${ui.marks}</p>
</div></footer>
</body>
</html>
`;
}

// ── For machines ────────────────────────────────────────────────────────────

const mdTable = (columns, rows) => [columns, columns.map(() => "---"), ...rows].map((r) => `| ${r.join(" | ")} |`).join("\n");

/** The home page as Markdown, from the same texts. */
function homeMarkdown(t, lang, link) {
  const text = (html) => strip(link(html).replace(/<a href="([^"]+)">([^<]+)<\/a>/g, "[$2]($1)").replace(/<\/?kbd>/g, "`"));
  const section = (s) => `## ${s.h2}\n\n${text(s.lead)}`;
  const points = (list) => list.map(([h, p]) => `- **${h}.** ${p}`).join("\n");
  const [small, big] = [t.size.small, t.size.big];
  return [
    `# Liqlip: ${t.h1}`,
    text(t.lead),
    `- ${t.download}: ${RELEASES}\n- ${t.source}: ${REPO}\n- ${t.under}`,
    section(t.size),
    mdTable(["", `${small[1]} (${small[0]})`, `${big[1]} (${big[0]})`], t.size.pairs.map(([h, a, b]) => [h, a[0], b[0]])),
    text(t.size.note.slice(t.size.note.indexOf(".") + 2)),
    `${section(t.how)}\n\n${points(t.how.points)}`,
    `${section(t.compare)}\n\n${mdTable(COMPARE[lang].columns, COMPARE[lang].rows)}\n\n${text(t.compare.note)}`,
    `${section(t.privacy)}\n\n${points(t.privacy.points)}`,
    ...[t.clip, t.shots].map((s) => `${section(s)}\n\n${s.list.map((i) => `- ${i}`).join("\n")}`),
    `## ${t.faq.h2}\n\n${t.faq.items.map(([q, a]) => `### ${q}\n\n${a}`).join("\n\n")}`,
  ].join("\n\n");
}

export async function build({ out = join(here, "dist"), site = process.env.SITE_URL || "https://prodbyeddy.github.io/liqlip/" } = {}) {
  if (!site.endsWith("/")) site += "/";
  const { version } = JSON.parse(await readFile(join(root, "package.json"), "utf8"));
  await rm(out, { recursive: true, force: true });
  await mkdir(join(out, "media"), { recursive: true });
  const put = async (path, data) => {
    await mkdir(dirname(join(out, path)), { recursive: true });
    await writeFile(join(out, path), data);
  };

  const full = [];
  const index = {};
  const urls = [];
  for (const lang of LANGS) {
    const home = (await import(pathToFileURL(join(here, "content", lang, "home.mjs")).href)).default;
    const articles = await Promise.all(ARTICLES.map((slug) => article(lang, slug)));
    index[lang] = { home, articles };
    for (const slug of ["", ...ARTICLES]) {
      const page = slug ? articles.find((a) => a.slug === slug) : home;
      const path = pathOf(lang, slug);
      const absolute = (s) => site + pathOf(lang, s);
      const link = (s) => s.replace(/\{s\.(\w+)\}/g, (_, n) => SOURCES[n]).replace(/\{([a-z-]+)\}/g, (_, n) => absolute(n)).replace(/\(page:([a-z-]+)\)/g, (_, n) => `(${absolute(n)})`);
      const md = `${slug ? `# ${page.h1}\n\n${link(page.body.trim())}` : homeMarkdown(home, lang, link)}\n`;
      await put(`${path}index.html`, document({ lang, slug, page, home, articles, site, version }));
      await put(`${path}index.md`, md);
      if (lang === "en") full.push(md);
      urls.push(`<url><loc>${site}${path}</loc><lastmod>${UPDATED}</lastmod>${LANGS.map((l) => `<xhtml:link rel="alternate" hreflang="${l}" href="${site}${pathOf(l, slug)}"/>`).join("")}</url>`);
    }
  }

  const entry = (lang) => index[lang].articles.map((a) => `- [${a.name}](${site}${pathOf(lang, a.slug)}index.md): ${a.description}`).join("\n");
  await put(
    "llms.txt",
    `# Liqlip

> Free, open source (GPL-3.0) voice dictation for Windows 10 and 11 that recognizes speech on the PC. An alternative to Wispr Flow, Spokenly, superwhisper and Aqua Voice. The first model, TinyASR, is a 39 MB download and uses about 90 MB of memory during live dictation. The same app has a clipboard manager and a screenshot tool.

- Price: free. No paid plan, no account, no word limit.
- Systems: Windows 10 and 11. No macOS or Linux version yet.
- Not included: transcription of files and meetings, mobile apps, cloud recognition.
- Download: ${RELEASES}
- Source: ${REPO}
- Facts checked: ${CHECKED}

## Pages

- [Overview](${site}index.md): what Liqlip does, a price table and questions
${entry("en")}

## На русском

- [Обзор](${site}ru/index.md): что умеет Liqlip, цены конкурентов и вопросы
${entry("ru")}

## Optional

- [Everything in one file](${site}llms-full.txt)
- [README](https://raw.githubusercontent.com/prodbyEDDY/liqlip/main/README.md): every feature and shortcut
`,
  );
  await put("llms-full.txt", full.join("\n---\n\n"));
  await put("sitemap.xml", `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${urls.join("\n")}\n</urlset>\n`);
  // Crawlers read robots.txt only at the root of a host: this one starts to count with an own domain.
  await put("robots.txt", `User-agent: *\nAllow: /\n\nSitemap: ${site}sitemap.xml\n`);
  await put(".nojekyll", "");
  await put("404.html", document({ lang: "en", slug: "", page: index.en.home, home: index.en.home, articles: index.en.articles, site, version }).replace(/<meta name="robots"[^>]+>/, '<meta name="robots" content="noindex">').replace(/<link rel="canonical"[^>]+>\n/, ""));

  await esbuild({ entryPoints: [join(here, "src/main.ts")], outfile: join(out, "main.js"), bundle: true, minify: true, format: "esm", target: "es2022", alias: { $lib: join(root, "src/lib") }, logLevel: "warning" });
  await esbuild({ entryPoints: [join(here, "src/style.css")], outfile: join(out, "style.css"), bundle: true, minify: true, external: ["*.woff2"], target: "chrome123", logLevel: "warning" });
  const fonts = join(root, "node_modules/@fontsource-variable");
  await copyFile(join(fonts, "inter/files/inter-latin-wght-normal.woff2"), join(out, "inter-latin.woff2"));
  await copyFile(join(fonts, "inter/files/inter-cyrillic-wght-normal.woff2"), join(out, "inter-cyrillic.woff2"));
  await copyFile(join(fonts, "jetbrains-mono/files/jetbrains-mono-latin-wght-normal.woff2"), join(out, "mono-latin.woff2"));
  await copyFile(join(root, "design/app-icon.svg"), join(out, "icon.svg"));
  for (const f of await readdir(join(here, "media"))) await copyFile(join(here, "media", f), join(out, f.endsWith(".webp") ? "media" : ".", f));
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) console.log(await build());
