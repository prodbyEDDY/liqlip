#!/usr/bin/env node
// Native files of local dictation (docs/dictation.md §4), not kept in git:
//
//   node scripts/fetch-stt-runtime.mjs [--optional]     → src-tauri/resources/stt/
//
//   sherpa-onnx-c-api.dll, onnxruntime.dll   sherpa-onnx and its ONNX Runtime; installed next
//                                            to liqlip.exe, which imports the first one
//   directml/                                ONNX Runtime built with DirectML, for the video card
//   silero_vad.onnx                          voice activity detector
//   licenses/                                notices that go with the DLLs
//
// On a Mac (docs/macos.md) only these; a cross build takes the architecture from
// `TAURI_ENV_ARCH`, which `tauri build --target …` sets for the hook:
//
//   macos/*.dylib                            the same two libraries, → Contents/Frameworks
//   silero_vad.onnx
//
// Every download and every extracted file is checked against a pinned SHA-256. Runs before
// `tauri dev` / `tauri build`; does nothing when the files are already right. `--optional`
// (dev): without a network, warn and go on — everything but dictation works.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const OUT = join(resolve(import.meta.dirname, ".."), "src-tauri", "resources", "stt");

const VAD = {
  url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
  sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
  files: [[null, "silero_vad.onnx", "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6"]],
};

const SHERPA = "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-lib";
/** `files`: [path in the archive (null = the download itself), destination, SHA-256]. */
const WINDOWS = [
  {
    // Must be the version of the `sherpa-onnx` crate (src-tauri/Cargo.toml).
    url: `https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/${SHERPA}.tar.bz2`,
    sha256: "895a0160132486804490370626028fc97eac9c2fa3fcf6284b838ebbe4d15050",
    files: [
      [`${SHERPA}/lib/sherpa-onnx-c-api.dll`, "sherpa-onnx-c-api.dll", "31e8f5556639c8688dee865499f7684f40751bf4b7ffbc506bfdd5d1181991e4"],
      [`${SHERPA}/lib/onnxruntime.dll`, "onnxruntime.dll", "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25"],
    ],
  },
  {
    url: "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg",
    sha256: "57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681",
    files: [
      ["runtimes/win-x64/native/onnxruntime.dll", "directml/onnxruntime.dll", "e7eedec6a6f26dc39dc948276a75ef6d2bee3fff944d874ceed0bbd3b97bff40"],
      ["ThirdPartyNotices.txt", "licenses/onnxruntime-ThirdPartyNotices.txt", "fb0af774b4d7cffc5b9d046f2aaeade2f37df2f80abf8033c95dfffcc77a8866"],
    ],
  },
  {
    url: "https://api.nuget.org/v3-flatcontainer/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg",
    sha256: "4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9",
    files: [
      ["bin/x64-win/DirectML.dll", "directml/DirectML.dll", "9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1"],
      ["LICENSE.txt", "licenses/DirectML-LICENSE.txt", "a05138e3a085ff60a44881eedfa58dccb03ecc1d7b1f6ae888418e8c2fec4b8d"],
    ],
  },
  VAD,
];

/** The Mac libraries by architecture: the archive and the two files in it. */
const MAC = {
  arm64: {
    sha256: "9a4eed2cc5315d1de1edd5bba8c826605f1c2e319410c50c900f1b5df172751c",
    capi: "5668326ab575752b9a3414ac1b7a5c5be482a4ac9dc83a94d7a9badeb56e82e2",
    ort: "3567d114f7299d559993e536d605a6f46d7bc9d2542004accc80ee9bf5457f0b",
  },
  x64: {
    sha256: "eeec93f462987619adfa83799fecf81c7a919566909948f2bbfc241fba706397",
    capi: "6dc6ffc7d72b28fdb89718be382254753721a79102c2f81b76990ae7fcd61de2",
    ort: "2bf27180c09e6fd3f407c9ab25205ebf1ff95f2d53bfa35e35409b5849e0ac70",
  },
};

function macPackages() {
  const arch = { aarch64: "arm64", x86_64: "x64" }[process.env.TAURI_ENV_ARCH] ?? process.arch;
  const { sha256, capi, ort } = MAC[arch];
  const name = `sherpa-onnx-v2.0.4-osx-${arch}-shared-lib`;
  return [
    {
      url: `https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/${name}.tar.bz2`,
      sha256,
      files: [
        [`${name}/lib/libsherpa-onnx-c-api.dylib`, "macos/libsherpa-onnx-c-api.dylib", capi],
        [`${name}/lib/libonnxruntime.dylib`, "macos/libonnxruntime.dylib", ort],
      ],
    },
    VAD,
  ];
}

const PACKAGES = process.platform === "darwin" ? macPackages() : WINDOWS;

const sha256 = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const right = ([, dest, hash]) => existsSync(join(OUT, dest)) && sha256(join(OUT, dest)) === hash;

/** The whole file; a connection that fails or breaks off gets two more tries. */
async function download(url) {
  for (let left = 2; ; left--) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(10 * 60_000) });
      if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
      return Buffer.from(await res.arrayBuffer());
    } catch (e) {
      if (!left) throw e;
      console.warn(`[stt] ${e.cause?.code ?? e.message}, trying again`);
      await new Promise((r) => setTimeout(r, 5_000));
    }
  }
}

async function fetchPackage(pkg) {
  const name = pkg.url.split("/").pop();
  console.log(`[stt] downloading ${name}`);
  const body = await download(pkg.url);
  const work = mkdtempSync(join(tmpdir(), "liqlip-stt-"));
  try {
    const archive = join(work, name);
    writeFileSync(archive, body);
    if (sha256(archive) !== pkg.sha256) throw new Error(`checksum mismatch: ${name}`);
    const inside = pkg.files.map(([src]) => src).filter(Boolean);
    if (inside.length) {
      // bsdtar of Windows reads zip (a .nupkg) and tar.bz2; Git Bash puts GNU tar first on PATH.
      const tar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
      execFileSync(existsSync(tar) ? tar : "tar", ["-xf", archive, "-C", work, ...inside]);
    }
    for (const [src, dest, hash] of pkg.files) {
      const from = src ? join(work, src) : archive;
      if (sha256(from) !== hash) throw new Error(`checksum mismatch: ${src ?? name}`);
      mkdirSync(dirname(join(OUT, dest)), { recursive: true });
      copyFileSync(from, join(OUT, dest));
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

const missing = PACKAGES.filter((p) => !p.files.every(right));
try {
  await Promise.all(missing.map(fetchPackage));
  if (missing.length) console.log(`[stt] ready in ${OUT}`);
} catch (e) {
  if (!process.argv.includes("--optional")) throw e;
  console.warn(`[stt] ${e.message}: dictation will not work in this run`);
}
