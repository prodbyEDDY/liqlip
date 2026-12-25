#!/usr/bin/env node
// Tells Bing, Yandex and the other IndexNow engines that the published pages have changed:
// https://www.indexnow.org/documentation. Runs after the deployment (.github/workflows/site.yml).
import { readFile } from "node:fs/promises";
import { INDEXNOW_KEY } from "../build.mjs";

const sitemap = await readFile(new URL("../dist/sitemap.xml", import.meta.url), "utf8");
const urlList = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);
// The home page comes first. The key lies next to it, so it answers for everything below.
const site = urlList[0];
const answer = await fetch("https://api.indexnow.org/indexnow", {
  method: "POST",
  headers: { "Content-Type": "application/json; charset=utf-8" },
  body: JSON.stringify({ host: new URL(site).host, key: INDEXNOW_KEY, keyLocation: `${site}${INDEXNOW_KEY}.txt`, urlList }),
});
console.log(`${urlList.length} addresses: HTTP ${answer.status}`);
if (!answer.ok) throw new Error(await answer.text());
