// The site (site/build.mjs): what search engines and AI crawlers rely on, checked on a real build.
import assert from "node:assert/strict";
import { mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test, { after } from "node:test";
import { ARTICLES, ENOUGH, LANGS, build, github } from "../site/build.mjs";

const SITE = "https://example.test/liqlip/";
const out = await mkdtemp(join(tmpdir(), "liqlip-site-"));
after(() => rm(out, { recursive: true, force: true }));
await build({ out, site: SITE, counts: { downloads: ENOUGH, stars: ENOUGH - 1 } });

const files = (await readdir(out, { recursive: true })).map((f) => f.replaceAll("\\", "/"));
const paths = LANGS.flatMap((l) => ["", ...ARTICLES].map((s) => `${l === "en" ? "" : `${l}/`}${s ? `${s}/` : ""}`));
const pages = Object.fromEntries(await Promise.all(paths.map(async (p) => [p, await readFile(join(out, p, "index.html"), "utf8")])));
const one = (html, re) => {
  const found = [...html.matchAll(re)];
  assert.equal(found.length, 1, String(re));
  return found[0][1];
};

test("every page has one h1, its own title and description, of a length a result shows whole", () => {
  const seen = new Set();
  for (const [path, html] of Object.entries(pages)) {
    one(html, /<h1>([^<]+)<\/h1>/g);
    const title = one(html, /<title>([^<]+)<\/title>/g);
    const description = one(html, /<meta name="description" content="([^"]+)">/g);
    assert.ok(title.length <= 65, `${path}: title is ${title.length}`);
    assert.ok(description.length >= 110 && description.length <= 165, `${path}: description is ${description.length}`);
    for (const s of [title, description]) assert.ok(!seen.has(s), s), seen.add(s);
  }
});

test("canonical and hreflang point at pages that exist and back", () => {
  for (const [path, html] of Object.entries(pages)) {
    assert.equal(one(html, /<link rel="canonical" href="([^"]+)">/g), SITE + path);
    const others = [...html.matchAll(/<link rel="alternate" hreflang="(\w\w)" href="([^"]+)">/g)];
    assert.deepEqual(others.map((m) => m[1]), LANGS);
    for (const [, , href] of others) assert.ok(pages[href.slice(SITE.length)].includes(`href="${SITE}${path}"`), `${href} → ${path}`);
  }
});

test("every internal link, picture and file resolves", () => {
  const base = new URL(SITE).pathname;
  for (const [path, html] of Object.entries(pages)) {
    assert.ok(!/href="(page:|\{)|\{s\./.test(html), `${path}: an address was not filled in`);
    const refs = [...html.matchAll(/(?:href|src|content)="([^"]+)"/g)].map((m) => m[1]).concat([...html.matchAll(/srcset="([^"]+)"/g)].flatMap((m) => m[1].split(", ").map((s) => s.split(" ")[0])));
    for (const ref of refs) {
      const [local, hash] = ref.replace(SITE, base).split("#");
      if (!local.startsWith(base)) continue;
      const file = local.slice(base.length);
      assert.ok(files.includes(file === "" || file.endsWith("/") ? `${file}index.html` : file), `${path}: ${ref}`);
      if (hash) assert.ok(pages[file].includes(`id="${hash}"`), `${path}: ${ref}`);
    }
  }
});

test("structured data parses and repeats what is on the page", () => {
  for (const [path, html] of Object.entries(pages)) {
    const graph = JSON.parse(one(html, /<script type="application\/ld\+json">(.+)<\/script>/g))["@graph"];
    const of = (type) => graph.find((n) => n["@type"] === type);
    assert.equal(of("SoftwareApplication").offers.price, 0);
    assert.equal(!!of("BreadcrumbList"), !LANGS.includes(path.replace("/", "")) && path !== "");
    const faq = of("FAQPage").mainEntity;
    assert.ok(faq.length >= 3, path);
    const text = html.replaceAll("\u00a0", " ");
    for (const q of faq) {
      assert.ok(text.includes(`<h3>${q.name}</h3>`), `${path}: ${q.name}`);
      assert.ok(q.acceptedAnswer.text.length > 20 && !/[<\]]/.test(q.acceptedAnswer.text), q.name);
    }
  }
});

test("both languages have the same sections and tables", () => {
  const shape = (html) => [...html.matchAll(/<(h2|h3|tr|li)\b/g)].map((m) => m[1]).join(" ");
  for (const slug of ["", ...ARTICLES.map((s) => `${s}/`)]) assert.equal(shape(pages[slug]), shape(pages[`ru/${slug}`]), slug || "home");
});

test("the sitemap and llms.txt name every page", async () => {
  const [sitemap, llms] = await Promise.all(["sitemap.xml", "llms.txt"].map((f) => readFile(join(out, f), "utf8")));
  for (const path of paths) {
    assert.ok(sitemap.includes(`<loc>${SITE}${path}</loc>`), path);
    assert.ok(llms.includes(`${SITE}${path}index.md`), path);
    assert.ok(files.includes(`${path}index.md`), path);
  }
});

test("downloads count the installers once, and a small number is not shown", async (t) => {
  const assets = (...list) => ({ assets: list.map(([name, download_count]) => ({ name, download_count })) });
  t.mock.method(globalThis, "fetch", async (url) => Response.json(String(url).includes("/releases") ? [assets(["Liqlip_1_x64-setup.exe", 5], ["Liqlip_1_x64-setup.exe.sig", 50], ["Liqlip_1_x64.dmg", 2], ["latest.json", 50]), assets(["installed.txt", 50])] : { stargazers_count: 3 }));
  assert.deepEqual(await github(), { downloads: 7, stars: 3 });
  for (const html of [pages[""], pages["ru/"]]) {
    assert.ok(html.includes(`<b class="mini big">${ENOUGH}</b>`));
    assert.ok(!html.includes("/stargazers"));
    assert.ok(html.includes(`"userInteractionCount":${ENOUGH}`));
  }
});
