#!/usr/bin/env node
// Speech model catalog (docs/dictation.md §4): turns the short list in `stt-models.mjs` into
// `src-tauri/src/dictation/engine/catalog_data.rs`.
//
//   node scripts/stt-catalog.mjs gen [--update]   write the Rust table. A repository keeps the
//                                                 commit it is already pinned to; `--update`
//                                                 moves every one without `rev` to its head
//   node scripts/stt-catalog.mjs check            every URL answers and its size matches
//
// File names, sizes and SHA-256 come from the Hugging Face API (the LFS oid is the SHA-256 of
// the content); small files outside LFS are downloaded at that commit and hashed here.

import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { MODELS } from "./stt-models.mjs";

const OUT = join(resolve(import.meta.dirname, ".."), "src-tauri/src/dictation/engine/catalog_data.rs");
const HF = "https://huggingface.co";
const PARALLEL = 8;

/** Files an Arch needs: [name in models/<id>/, pattern in the repository]. int8 wins. */
const TRANSDUCER = [
  ["encoder.onnx", /(^|[-/])encoder[^/]*\.onnx$/],
  ["decoder.onnx", /(^|[-/])decoder[^/]*\.onnx$/],
  ["joiner.onnx", /(^|[-/])joiner[^/]*\.onnx$/],
  ["tokens.txt", /(^|[-/])tokens\.txt$/],
];
const MODEL = [["model.onnx", /^model[^/]*\.onnx$/], ["tokens.txt", /^tokens\.txt$/]];
const ENC_DEC = [TRANSDUCER[0], TRANSDUCER[1], TRANSDUCER[3]];
const LAYOUT = {
  NemoTransducer: TRANSDUCER,
  Transducer: TRANSDUCER,
  OnlineTransducer: TRANSDUCER,
  NemoCtc: MODEL,
  SenseVoice: MODEL,
  Paraformer: MODEL,
  ZipformerCtc: MODEL,
  Omnilingual: MODEL,
  OnlineNemoCtc: MODEL,
  OnlineToneCtc: MODEL,
  Whisper: ENC_DEC,
  Canary: ENC_DEC,
  Cohere: ENC_DEC,
  OnlineParaformer: ENC_DEC,
  Moonshine: [["encoder.ort", /^encoder_model\.ort$/], ["decoder.ort", /^decoder_model_merged\.ort$/], TRANSDUCER[3]],
  Qwen3: [["conv_frontend.onnx", /^conv_frontend\.onnx$/], TRANSDUCER[0], TRANSDUCER[1]],
  OrtNemoTdt: [],
  TinyAsr: [],
};

async function mapLimit(items, fn) {
  const out = new Array(items.length);
  let next = 0;
  await Promise.all(
    Array.from({ length: PARALLEL }, async () => {
      while (next < items.length) {
        const i = next++;
        out[i] = await fn(items[i]);
      }
    }),
  );
  return out;
}

async function get(url, init) {
  for (let attempt = 1; ; attempt++) {
    try {
      const r = await fetch(url, init);
      if (r.ok || (r.status < 500 && r.status !== 429) || attempt === 5) return r;
    } catch (e) {
      if (attempt === 5) throw e;
    }
    await new Promise((done) => setTimeout(done, 1000 * 2 ** attempt));
  }
}

async function json(url) {
  const r = await get(url);
  if (!r.ok) throw new Error(`${r.status} ${url}`);
  return r.json();
}

function pinned() {
  const pins = new Map();
  try {
    for (const [, repo, sha] of readFileSync(OUT, "utf8").matchAll(/huggingface\.co\/([^/]+\/[^/]+)\/resolve\/([0-9a-f]{40})\//g)) pins.set(repo, sha);
  } catch {
    // first run
  }
  return pins;
}

/** [local name, repository path] pairs of one model. */
function pick(m, paths) {
  const one = (name, pattern) => {
    const found = paths.filter((p) => pattern.test(p) && !p.startsWith("test_wavs/"));
    const int8 = found.filter((p) => p.includes("int8"));
    const best = int8.length ? int8 : found;
    if (best.length !== 1) throw new Error(`${m.id}: ${name} matches ${JSON.stringify(best)}`);
    return [name, best[0]];
  };
  const given = Object.entries(m.files ?? {});
  const names = new Set(given.map(([name]) => name));
  const files = LAYOUT[m.arch].filter(([name]) => !names.has(name)).map(([name, pattern]) => one(name, pattern));
  files.push(...given);
  if (m.arch === "Qwen3") files.push(...paths.filter((p) => p.startsWith("tokenizer/")).map((p) => [p, p]));
  if (paths.includes("bpe.model") && m.arch.endsWith("Transducer") && m.arch !== "NemoTransducer") files.push(["bpe.model", "bpe.model"]);
  return files;
}

async function resolveModel(m, pins) {
  const rev = m.rev ?? pins.get(m.repo) ?? (await json(`${HF}/api/models/${m.repo}`)).sha;
  const tree = (await json(`${HF}/api/models/${m.repo}/tree/${rev}?recursive=true`)).filter((f) => f.type === "file");
  const byPath = new Map(tree.map((f) => [f.path, f]));
  const files = await Promise.all(
    pick(m, [...byPath.keys()]).map(async ([name, path]) => {
      const f = byPath.get(path);
      if (!f) throw new Error(`${m.id}: no ${path} in ${m.repo}`);
      const url = `${HF}/${m.repo}/resolve/${rev}/${path}`;
      let sha256 = f.lfs?.oid;
      if (!sha256) {
        const r = await get(url);
        const body = Buffer.from(await r.arrayBuffer());
        if (!r.ok || body.length !== f.size) throw new Error(`${m.id}: ${path} is ${body.length} bytes (HTTP ${r.status}), expected ${f.size}`);
        sha256 = createHash("sha256").update(body).digest("hex");
      }
      return { name, url, sha256, size: f.size };
    }),
  );
  return { ...m, files };
}

const str = (s) => JSON.stringify(s); // valid Rust for the plain text used here
const num = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, "_");

function rust(m) {
  const files = m.files.map(
    (f) => `            RemoteFile { name: ${str(f.name)}, url: ${str(f.url)}, sha256: ${str(f.sha256)}, size: ${num(f.size)} },`,
  );
  return `    Entry {
        id: ${str(m.id)},
        name: ${str(m.name)},
        family: SttFamily::${m.family},
        arch: Arch::${m.arch},
        files: &[
${files.join("\n")}
        ],
        languages: &[${m.languages.map(str).join(", ")}],
        language_count: ${m.languageCount ?? m.languages.length},
        takes_language: ${!!m.takesLanguage},
        streaming: ${m.arch.startsWith("Online") || m.arch === "TinyAsr"},
        punctuation: ${!!m.punctuation},
        recommended: ${!!m.recommended},
        accuracy: ${m.accuracy},
        speed: ${m.speed},
        license: ${str(m.license)},
        source_url: ${str(`${HF}/${m.source}`)},
        note_en: ${str(m.en)},
        note_ru: ${str(m.ru)},
    },`;
}

async function gen(update) {
  const pins = update ? new Map() : pinned();
  const models = await mapLimit(MODELS, (m) => resolveModel(m, pins));
  const text = `// @generated by \`node scripts/stt-catalog.mjs gen\` from scripts/stt-models.mjs. Do not edit.

use super::catalog::{Arch, Entry, RemoteFile};
use crate::model::SttFamily;

#[rustfmt::skip]
pub static CATALOG: &[Entry] = &[
${models.map(rust).join("\n")}
];
`;
  writeFileSync(OUT, text);
  const gb = models.flatMap((m) => m.files).reduce((sum, f) => sum + f.size, 0) / 1e9;
  console.log(`${models.length} models, ${gb.toFixed(1)} GB in all → ${OUT}`);
}

async function check() {
  const files = [...readFileSync(OUT, "utf8").matchAll(/url: "([^"]+)", sha256: "[0-9a-f]{64}", size: ([\d_]+)/g)].map(([, url, size]) => ({
    url,
    size: Number(size.replaceAll("_", "")),
  }));
  const bad = (
    await mapLimit(files, async ({ url, size }) => {
      const r = await get(url, { method: "HEAD", headers: { "Accept-Encoding": "identity" } });
      const got = Number(r.headers.get("content-length"));
      return r.ok && got === size ? null : `HTTP ${r.status}, ${got} bytes instead of ${size}: ${url}`;
    })
  ).filter(Boolean);
  bad.forEach((line) => console.error(line));
  console.log(`${files.length - bad.length} of ${files.length} files answer with the right size`);
  if (bad.length || !files.length) process.exitCode = 1;
}

const [command, flag] = process.argv.slice(2);
if (command === "gen") await gen(flag === "--update");
else if (command === "check") await check();
else {
  console.error("usage: node scripts/stt-catalog.mjs gen [--update] | check");
  process.exitCode = 2;
}
