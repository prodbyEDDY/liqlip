#!/usr/bin/env node
// Builds the site into site/dist: `pnpm site`. No framework: every page is plain HTML that reads
// without scripts, since most AI crawlers don't run them. How to change it: site/README.md.
import { readFileSync } from "node:fs";
import { copyFile, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { build as esbuild } from "esbuild";
import { buildDemos } from "./demo/build.mjs";
import { CHECKED, COMPARE, RELEASES, REPO, SOURCES } from "./facts.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);

export const LANGS = ["en", "ru"];
export const ARTICLES = ["features", "mac", "wispr-flow-alternative", "spokenly-alternative", "superwhisper-alternative", "handy-vs-liqlip", "tinyasr", "free-dictation-windows", "windows-voice-typing-offline", "voice-coding", "transcribe-audio-video", "clipboard-history-windows"];
/** Where "Contact the developers" leads. */
const AUTHOR = "https://prodbyeddy.com/";
/** The day the texts were last changed; goes to the sitemap and the structured data. */
const UPDATED = "2026-12-27";
/** Proves to Google Search Console that the site is ours. Without the file the access is lost. */
const GOOGLE = "google0a8d3afd8b650925.html";
/** The same for Bing Webmaster Tools, as a tag on the home page. */
const BING = "9C081B8DF5734A09822113E43A9BD419";
/** Public by design: search engines find it next to the pages (tools/indexnow.mjs). */
export const INDEXNOW_KEY = "52295908184c496f2ff5f4b72bd3146d";

/** The columns of the footer: slugs from ARTICLES, with a shorter name where the heading already says the rest, and the pages on GitHub. */
const FOOTER = {
  product: ["features", "mac", "tinyasr"],
  compare: [["wispr-flow-alternative", "Wispr Flow"], ["spokenly-alternative", "Spokenly"], ["superwhisper-alternative", "superwhisper"], ["handy-vs-liqlip", "Handy"]],
  guides: ["free-dictation-windows", "windows-voice-typing-offline", "voice-coding", "transcribe-audio-video", "clipboard-history-windows"],
};
for (const slug of ARTICLES) if (!Object.values(FOOTER).flat(2).includes(slug)) throw new Error(`${slug}: not in FOOTER`);
const UI = {
  en: { skip: "Skip to content", footer: { product: "Product", compare: "Compare", guides: "Guides", project: "Project", releases: "Releases", report: "Report a problem", license: "GPL-3.0 license" }, other: "Русский", questions: "Questions", updated: "Updated 25 December 2026.", marks: "Wispr Flow, Spokenly, superwhisper, Aqua Voice and other names belong to their owners. Liqlip is not connected with them." },
  ru: { skip: "К содержанию", footer: { product: "Продукт", compare: "Сравнения", guides: "Гайды", project: "Проект", releases: "Релизы", report: "Сообщить об ошибке", license: "Лицензия GPL-3.0" }, other: "English", questions: "Вопросы", updated: "Обновлено 25 декабря 2026.", marks: "Wispr Flow, Spokenly, superwhisper, Aqua Voice и другие названия принадлежат их владельцам. Liqlip с ними не связан." },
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

/** The little Markdown the articles use: headings, paragraphs, "- " lists, tables and ![alt](media:name) for media/name-<lang>.webp. */
function markdown(text) {
  const blocks = text.trim().split(/\n{2,}/);
  return blocks
    .map((b, i) => {
      const heading = b.match(/^(#{2,3}) (.+)$/);
      if (heading) return `<h${heading[1].length}>${inline(heading[2])}</h${heading[1].length}>`;
      const picture = b.match(/^!\[([^\]]+)\]\(media:([a-z-]+)\)$/);
      if (picture) return `<img class="shot" src="media:${picture[2]}" width="1920" height="1200" loading="lazy" alt="${esc(picture[1])}">`;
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

const LOGO = `<svg viewBox="0 0 24 24" aria-hidden="true"><mask id="gap" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24"><path fill="#fff" d="M0 0h24v24H0z"/><rect x="7.25" y=".75" width="9.5" height="6" rx="3"/></mask>${readFileSync(join(root, "design/logo.svg"), "utf8")
  .match(/<path fill="#000000" mask[^>]+>/)[0]
  .replace("#000000", "currentColor")
  .replace("liqlip-clip-gap", "gap")}<rect x="8.25" y="1.75" width="7.5" height="4" rx="2" fill="currentColor"/></svg>`;

/** The markup of the app's overlay (src/windows/dictation/Dictation.svelte), for its `Stage`. */
const CAPSULE = `<div class="capsule" data-part="group" aria-hidden="true"><canvas class="halo" data-part="halo"></canvas><div class="half l"><div class="pill" data-part="leftPill"></div></div><div class="half r"><div class="pill" data-part="rightPill"></div></div><div class="text" data-part="textRight"><div class="start" data-part="textLeft"><span class="line" data-part="line"></span><div class="beam" data-part="beam"></div><div class="veil s" data-part="startVeil"></div></div><div class="veil e" data-part="endVeil"></div></div><canvas class="rim" data-part="rim"></canvas><div class="disc" data-part="disc"><canvas data-part="liquid"></canvas></div><div class="clip" data-part="messageRight"><div class="clip" data-part="messageLeft"><div data-part="message"></div></div></div><div class="check" data-part="check"><svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2 8.6 6.1 12.7 14 3.6" pathLength="1" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" data-part="tick"/></svg></div></div>`;

/** On a card that leads to GitHub. */
const OUT = '<svg class="out" viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4.5 11.5l7-7M5.5 4.5h6v6"/></svg>';

/** The live pictures of the app's "All settings" (src/windows/settings/home/Mini.svelte), larger. */
const WAVE = Array.from({ length: 44 }, (_, i) => Math.round(14 + 62 * Math.abs(Math.sin(i * 0.9) * Math.cos(i * 0.37))));
const MINI = {
  shelf: `<span class="mini shelf" aria-hidden="true">${"<i></i>".repeat(6)}</span>`,
  frame: `<span class="mini shot" aria-hidden="true"><i></i></span>`,
  dots: `<span class="mini dots" aria-hidden="true">${"<i></i>".repeat(8)}</span>`,
  wave: `<span class="mini wave" aria-hidden="true">${WAVE.map((h, i) => `<i style="height:${h}%;--i:${i}"></i>`).join("")}</span>`,
};

// ── GitHub ──────────────────────────────────────────────────────────────────

/** Fewer than this is not shown. */
export const ENOUGH = 9;

/** Downloads of the installers and stars. Update manifests, signatures and the mark of an install (release `installs`) are not downloads of the app. */
export async function github() {
  const get = async (path) => {
    const token = process.env.GH_TOKEN;
    const r = await fetch(`https://api.github.com/repos/prodbyEDDY/liqlip${path}`, { headers: token ? { authorization: `Bearer ${token}` } : {}, signal: AbortSignal.timeout(10_000) });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };
  try {
    const { stargazers_count: stars } = await get("");
    let downloads = 0;
    for (let page = 1, list; page === 1 || list.length === 100; page++) {
      list = await get(`/releases?per_page=100&page=${page}`);
      for (const release of list) for (const { name, download_count } of release.assets) if (/\.(exe|dmg)$/.test(name)) downloads += download_count;
    }
    return { downloads, stars };
  } catch (e) {
    console.warn(`::warning::No numbers from GitHub, the site goes without them: ${e.message}`);
    return { downloads: 0, stars: 0 };
  }
}

// ── Pages ───────────────────────────────────────────────────────────────────

const pathOf = (lang, slug) => `${lang === "en" ? "" : `${lang}/`}${slug ? `${slug}/` : ""}`;

/** A window of the app at work: a picture until the live one (demo/) has loaded in its place. */
const stage = (base, lang, name, alt) => {
  const src = (size) => `${base}media/${name}-${size}-${lang}.webp`;
  return `<div class="stage" data-demo="${name}"><picture><source media="(max-width: 760px)" srcset="${src("small")}" width="1000" height="1440"><img src="${src("large")}" width="1920" height="1200" loading="lazy" decoding="async" alt="${esc(alt)}"></picture></div>`;
};

/** The film about dictation. It has words in the picture, so a language shows it once it has its own. With the script it plays by itself without sound (main.ts); without it, by the browser's controls. */
const film = (base, lang, t) => {
  const src = (size) => `${base}media/film-${size}-${lang}.mp4`;
  return `<section class="section film" data-film>
  <div class="stage"><video controls muted loop playsinline preload="none" width="1920" height="1080" poster="${base}media/film-${lang}.webp" aria-label="${esc(t.alt)}"><source media="(max-width: 760px)" src="${src("small")}" type="video/mp4"><source src="${src("large")}" type="video/mp4"></video>${t.sound ? `<button type="button" hidden data-off="${esc(t.mute)}">${t.sound}</button>` : ""}</div>
</section>
`;
};

/** The first model against Parakeet Ultra: 39 MB of 668 is one tile of seventeen. */
const TILES = `<div class="tiles" aria-hidden="true">${"<i></i>".repeat(17)}</div>`;

/** A card of the first screen: a click grows it into its section (main.ts). */
const card = (name, to, picture, cls = "") => `<a class="card link${cls}" href="#${to}" data-grow>${picture}<span class="name">${name}</span></a>`;

function homeBody(t, ctx) {
  const { base, lang, href, buttons, articles, counts } = ctx;
  const compared = articles.filter((a) => a.slug.endsWith("-alternative"));
  const number = (n, name, to) => (n < ENOUGH ? "" : `<a class="card link" href="${to}"><b class="mini big">${n.toLocaleString(lang)}</b><span class="name">${name}${OUT}</span></a>`);
  return `
<section class="grid hero">
  <div class="card cap say">
    <canvas class="folds" data-folds="say" aria-hidden="true"></canvas>
    <div class="hero-text"><h1>${t.h1.replace(/(?<!\.) /g, "\u00a0")}</h1><p class="lead">${t.lead}</p>${buttons}</div>
  </div>
  <div class="card chat" data-chat>
    <p class="chat-name">${t.chat.name}</p>
    <div class="lines">${t.chat.lines.map(([who, text]) => `<p class="${who}">${text}</p>`).join("")}</div>
    <p class="field"><span data-typed></span><span class="caret"></span><span class="hint">${t.chat.field}</span></p>
    ${CAPSULE}
  </div>
  ${card(t.cards.model, "model", `<b class="mini big">${t.cards.size}</b>`)}
  ${card(t.cards.clipboard, "clipboard", MINI.shelf)}
  ${card(t.cards.screenshots, "screenshots", MINI.frame, " photo")}
  ${card(t.cards.privacy, "privacy", MINI.dots)}
</section>
<section class="grid talk" id="dictation">
  <div class="card how" data-keys="dictation"><p>${t.how}</p></div>
  <div class="card clean"><p class="mini words" aria-hidden="true">${t.clean.sample}</p><h3 class="name">${t.clean.name}</h3></div>
  <a class="card link files" href="${href("transcribe-audio-video")}">${MINI.wave}<span class="name">${t.files}</span></a>
  <div class="card model" id="model" tabindex="-1">
    <h2>${t.model.h2}</h2>
    ${TILES}
    <p class="lead">${t.model.lead}</p><a class="more" href="${href("tinyasr")}">${t.model.more}</a>
  </div>
</section>
<section class="card show edit" id="edit" tabindex="-1" data-keys="edit" data-edit>
  <div class="head"><h2>${t.edit.h2}</h2><p class="lead">${t.edit.lead}</p></div>
  <div class="paper">
    <div class="texts">${t.edit.steps.map(([text, request]) => `<p><span>${text}</span></p>${request ? `<q>${request}</q>` : ""}`).join("")}</div>
    ${CAPSULE}
  </div>
</section>
${t.film ? film(base, lang, t.film) : ""}<section class="card show" id="clipboard" tabindex="-1" data-keys="picker">
  <div class="head"><h2>${t.clip.h2}</h2><p class="lead">${t.clip.lead}</p></div>
  ${stage(base, lang, "picker", t.clip.alt)}
</section>
<section class="card show" id="screenshots" tabindex="-1" data-keys="capture">
  <div class="head"><h2>${t.shots.h2}</h2><p class="lead">${t.shots.lead}</p></div>
  ${stage(base, lang, "capture", t.shots.alt)}
</section>
<section class="card show" id="recording" tabindex="-1" data-keys="record">
  <div class="head"><h2>${t.record.h2}</h2><p class="lead">${t.record.lead}</p></div>
  ${stage(base, lang, "record", t.record.alt)}
</section>
<section class="card cap privacy" id="privacy" tabindex="-1">
  <h2>${t.privacy.h2}</h2>
  <p class="lead">${t.privacy.lead}</p>
</section>
<div class="row">
  ${number(counts.downloads, t.numbers.downloads, `${REPO}/releases`)}${number(counts.stars, t.numbers.stars, `${REPO}/stargazers`)}
  <a class="card link" href="${REPO}"><b class="mini big">GPL-3.0</b><span class="name">${t.privacy.more}${OUT}</span></a>
  <div class="card themes" role="group" aria-label="${t.theme.name}"><button type="button" data-theme-set="light" aria-label="${t.theme.light}">Aa</button><button type="button" data-theme-set="dark" aria-label="${t.theme.dark}">Aa</button></div>
</div>
<section class="card" id="compare">
  <div class="head"><h2>${t.compare.h2}</h2><p class="lead">${t.compare.lead}</p></div>
  ${table(COMPARE[lang].columns, COMPARE[lang].rows)}
  <p class="links">${t.compare.more} ${compared.map((a) => `<a href="${href(a.slug)}">${esc(COMPARE[lang].columns.find((c) => a.slug.startsWith(c.toLowerCase().replace(" ", "-")) && c))}</a>`).join(", ")}</p>
</section>
<section class="grid faq" id="faq">
  <div class="card"><h2>${t.faq.h2}</h2></div>
  <div class="answers">${t.faq.items.map(([q, a]) => `<details class="card"><summary><h3>${q}</h3></summary><p>${a}</p></details>`).join("")}</div>
</section>
`;
}

function articleBody(a, ctx) {
  const { ui, href, link, buttons } = ctx;
  return `
<article class="card article">
  <h1>${esc(a.h1)}</h1>
  ${link(markdown(a.body)).replace('</p>', `</p>\n${buttons}`)}
  <p class="note">${ui.updated} ${ui.marks}</p>
</article>
`;
}

function structured({ lang, slug, page, url, home, articles, site, version, counts }) {
  const features = [...articles.find((a) => a.slug === "features").body.matchAll(/^- \*\*(.+?)\.?\*\*/gm)].map((m) => m[1]);
  const app = {
    "@type": "SoftwareApplication",
    "@id": `${site}#app`,
    name: "Liqlip",
    url: site,
    description: home.description,
    applicationCategory: "UtilitiesApplication",
    applicationSubCategory: "Dictation software",
    operatingSystem: "Windows 10, Windows 11, macOS 14",
    softwareVersion: version,
    fileSize: "26 MB",
    isAccessibleForFree: true,
    license: "https://www.gnu.org/licenses/gpl-3.0.html",
    offers: { "@type": "Offer", price: 0, priceCurrency: "USD" },
    downloadUrl: RELEASES,
    installUrl: RELEASES,
    screenshot: [`${site}media/picker-large-${lang}.webp`, `${site}media/capture-large-${lang}.webp`, `${site}media/record-large-${lang}.webp`],
    image: `${site}icon-512.png`,
    sameAs: [REPO],
    author: { "@type": "Person", name: "prodbyEDDY", url: AUTHOR, sameAs: "https://github.com/prodbyEDDY" },
    featureList: features,
    ...(counts.downloads < ENOUGH ? {} : { interactionStatistic: { "@type": "InteractionCounter", interactionType: "https://schema.org/DownloadAction", userInteractionCount: counts.downloads } }),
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
      ...(!slug && home.film
        ? [{ "@type": "VideoObject", name: home.film.name, description: home.film.alt, thumbnailUrl: `${site}media/film-${lang}.webp`, contentUrl: `${site}media/film-large-${lang}.mp4`, uploadDate: "2026-12-26T16:00:00+00:00", duration: "PT20S", inLanguage: lang }]
        : []),
      { "@type": "FAQPage", "@id": `${url}#faq`, inLanguage: lang, mainEntity: faq.map(([q, a]) => ({ "@type": "Question", name: q, acceptedAnswer: { "@type": "Answer", text: strip(a) } })) },
      ...(slug
        ? [{ "@type": "BreadcrumbList", itemListElement: [{ "@type": "ListItem", position: 1, name: "Liqlip", item: `${site}${pathOf(lang, "")}` }, { "@type": "ListItem", position: 2, name: page.name, item: url }] }]
        : []),
    ],
  };
}

function document({ lang, slug, page, home, articles, site, version, counts }) {
  const base = new URL(site).pathname;
  const ui = UI[lang];
  const href = (s, l = lang) => base + pathOf(l, s);
  const url = site + pathOf(lang, slug);
  // page:slug in the articles.
  const link = (html) => html.replace(/href="page:([a-z-]+)"/g, (_, s) => `href="${href(s)}"`).replace(/src="media:([a-z-]+)"/g, (_, s) => `src="${base}media/${s}-${lang}.webp"`);
  const column = (title, links) => `<div><h3>${title}</h3><ul>${links.map(([to, name]) => `<li><a href="${to}">${esc(name)}</a></li>`).join("")}</ul></div>`;
  const columns =
    Object.entries(FOOTER)
      .map(([key, list]) => column(ui.footer[key], list.map((item) => [item].flat()).map(([to, name]) => [href(to), name ?? articles.find((a) => a.slug === to).name])))
      .join("") + column(ui.footer.project, [[REPO, "GitHub"], [`${REPO}/releases`, ui.footer.releases], [`${REPO}/issues`, ui.footer.report], [`${REPO}/blob/main/LICENSE`, ui.footer.license]]);
  // On the Mac page the two files; elsewhere the installer and the way to that page. main.ts turns the links into direct downloads.
  const buttons = `<div class="buttons">${
    slug === "mac"
      ? `<a class="button" data-download="_aarch64.dmg" href="${RELEASES}">${home.dmg.arm}</a><a class="button second" data-download="_x64.dmg" href="${RELEASES}">${home.dmg.intel}</a>`
      : `<a class="button" data-download="-setup.exe" href="${RELEASES}">${home.download}</a><a class="button second" data-to-mac href="${href("mac")}">${home.mac}</a>`
  }</div>`;
  const ctx = { base, lang, ui, href, link, buttons, articles, counts };
  const tabs = [["dictation", home.tabs.dictation], ["clipboard", home.tabs.clipboard], ["screenshots", home.tabs.screenshots], ["recording", home.tabs.recording], ["compare", home.tabs.compare], ["faq", home.faq.h2]];
  const other = lang === "en" ? "ru" : "en";
  const body = glue(slug ? articleBody(page, ctx) : homeBody(home, ctx));
  const json = JSON.stringify(structured({ lang, slug, page, url, home, articles, site, version, counts })).replace(/</g, "\\u003c");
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
${slug ? "" : `<meta name="msvalidate.01" content="${BING}">\n`}<meta name="theme-color" content="#ebebea">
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
<script>(e=>{e.classList.remove("nojs");let t;try{t=localStorage.theme}catch{}e.dataset.theme=t||(matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light")})(document.documentElement)</script>
<script type="module" src="${base}main.js"></script>
<script type="application/ld+json">${json}</script>
</head>
<body>
<a class="skip" href="#main">${ui.skip}</a>
<header class="top">
<a class="float home" href="${href("")}">${LOGO}Liqlip</a>
<nav class="float tabs" data-tabs aria-label="Liqlip"><i class="mark"></i>${tabs.map(([to, name]) => `<a href="${slug ? href("") : ""}#${to}">${name}</a>`).join("")}</nav>
<nav class="float" aria-label="${ui.footer.project}"><a href="${href("features")}"${slug === "features" ? ' aria-current="page"' : ""}>${articles.find((a) => a.slug === "features").name}</a><a href="${REPO}">GitHub</a><a href="${href(slug, other)}" hreflang="${other}" lang="${other}" aria-label="${ui.other}">${other.toUpperCase()}</a></nav>
</header>
<main id="main">${body}</main>
<section class="card cap end">
<canvas class="folds" data-folds="end" aria-hidden="true"></canvas>
<div class="last"><h2>${home.end}</h2>${buttons}</div>
</section>
<footer class="card foot">
<div class="brand"><a class="home" href="${href("")}">${LOGO}Liqlip</a><a class="channel" href="https://t.me/slopsterz"><span class="face" data-face aria-hidden="true"><i></i><i></i></span><span><b>${home.channel}</b> ${home.subscribe}</span></a><a class="button second" href="${AUTHOR}">${home.contact}</a></div>
<nav aria-label="Liqlip">${columns}</nav>${slug ? "" : `
<a class="listed" href="https://www.opensourcealternatives.to"><img src="${base}badge-osa.svg" width="270" height="20" loading="lazy" alt="As seen on Open Source Alternatives"></a>`}
</footer>
</body>
</html>
`;
}

// ── For machines ────────────────────────────────────────────────────────────

const mdTable = (columns, rows) => [columns, columns.map(() => "---"), ...rows].map((r) => `| ${r.join(" | ")} |`).join("\n");

/** The home page as Markdown, from the same texts. */
function homeMarkdown(t, lang) {
  const text = (html) => strip(html.replace(/<\/?kbd[^>]*>/g, "`"));
  return [
    `# Liqlip: ${t.h1}`,
    text(t.lead),
    text(t.how),
    `- ${t.download}: ${RELEASES}\n- ${t.mac}: ${RELEASES}\n- GitHub: ${REPO}`,
    ...[t.model, t.edit, t.clip, t.shots, t.record, t.privacy].map((s) => `## ${s.h2}\n\n${text(s.lead)}`),
    `## ${t.compare.h2}\n\n${t.compare.lead}\n\n${mdTable(COMPARE[lang].columns, COMPARE[lang].rows)}\n\n${Object.values(SOURCES).map((s) => `- ${s}`).join("\n")}`,
    `## ${t.faq.h2}\n\n${t.faq.items.map(([q, a]) => `### ${q}\n\n${a}`).join("\n\n")}`,
  ].join("\n\n");
}

export async function build({ out = join(here, "dist"), site = process.env.SITE_URL || "https://prodbyeddy.github.io/liqlip/", counts } = {}) {
  counts ??= await github();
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
      const link = (s) => s.replace(/\(page:([a-z-]+)\)/g, (_, n) => `(${absolute(n)})`).replace(/\(media:([a-z-]+)\)/g, (_, n) => `(${site}media/${n}-${lang}.webp)`);
      const md = `${slug ? `# ${page.h1}\n\n${link(page.body.trim())}` : homeMarkdown(home, lang)}\n`;
      await put(`${path}index.html`, document({ lang, slug, page, home, articles, site, version, counts }));
      await put(`${path}index.md`, md);
      if (lang === "en") full.push(md);
      urls.push(`<url><loc>${site}${path}</loc><lastmod>${UPDATED}</lastmod>${LANGS.map((l) => `<xhtml:link rel="alternate" hreflang="${l}" href="${site}${pathOf(l, slug)}"/>`).join("")}</url>`);
    }
  }

  const entry = (lang) => index[lang].articles.map((a) => `- [${a.name}](${site}${pathOf(lang, a.slug)}index.md): ${a.description}`).join("\n");
  await put(
    "llms.txt",
    `# Liqlip

> Free, open source (GPL-3.0) voice dictation for Windows and macOS that recognizes speech on the computer. A free alternative to Wispr Flow, Spokenly, superwhisper and Aqua Voice. The first model, TinyASR, is a 39 MB download and uses about 90 MB of memory during live dictation. The same app has a clipboard manager and a screenshot tool.

- Price: free. No paid plan, no account, no word limit.
- Systems: Windows 10 and 11. macOS 14 or later on Apple silicon and Intel, new since 1.3.0. No Linux version.
- Also turns audio and video files into text or SRT subtitles, on the computer.
- Changes selected text by voice and cleans up dictation with the person's own key for Claude, OpenAI, Gemini, DeepSeek or OpenRouter. Off without a key.
- Records the screen, a window or an area to MP4 at 60 frames a second, on Windows only.
- Not included: recording of meetings, mobile apps, cloud recognition.
- Download: ${RELEASES} (Windows: -setup.exe; Mac: _aarch64.dmg for Apple silicon, _x64.dmg for Intel)
- Developer: ${AUTHOR}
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
  await put(GOOGLE, `google-site-verification: ${GOOGLE}`);
  await put(`${INDEXNOW_KEY}.txt`, INDEXNOW_KEY);
  await put(".nojekyll", "");
  await put("404.html", document({ lang: "en", slug: "", page: index.en.home, home: index.en.home, articles: index.en.articles, site, version, counts }).replace(/<meta name="robots"[^>]+>/, '<meta name="robots" content="noindex">').replace(/<link rel="canonical"[^>]+>\n/, ""));

  await esbuild({ entryPoints: [join(here, "src/main.ts")], outfile: join(out, "main.js"), bundle: true, minify: true, format: "esm", target: "es2022", alias: { $lib: join(root, "src/lib") }, logLevel: "warning" });
  await esbuild({ entryPoints: [join(here, "src/style.css")], outfile: join(out, "style.css"), bundle: true, minify: true, external: ["*.woff2", "*.webp"], target: "chrome123", logLevel: "warning" });
  const fonts = join(root, "node_modules/@fontsource-variable");
  await copyFile(join(fonts, "inter/files/inter-latin-opsz-normal.woff2"), join(out, "inter-latin.woff2"));
  await copyFile(join(fonts, "inter/files/inter-cyrillic-opsz-normal.woff2"), join(out, "inter-cyrillic.woff2"));
  await copyFile(join(fonts, "jetbrains-mono/files/jetbrains-mono-latin-wght-normal.woff2"), join(out, "mono-latin.woff2"));
  await copyFile(join(root, "design/app-icon.svg"), join(out, "icon.svg"));
  for (const f of await readdir(join(here, "media"))) await copyFile(join(here, "media", f), join(out, /\.(webp|mp4)$/.test(f) ? "media" : ".", f));
  await buildDemos(join(out, "demo"));
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) console.log(await build());
