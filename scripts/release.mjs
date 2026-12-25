// Signs the installer of a draft release for updates inside the app and publishes the release
// (ARCHITECTURE §19). The draft comes from the "Release" workflow:
//   node scripts/release.mjs [--draft]        --draft: sign and upload, but leave it a draft
// The installed apps look for `latest.json` in the latest release. The private key stays on the
// maintainer's PC (LIQLIP_UPDATER_KEY or ~/.tauri/liqlip-updater.key); without it the installed
// apps can never be updated again. Needs `gh`, signed in.
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const key = process.env.LIQLIP_UPDATER_KEY ?? join(homedir(), ".tauri", "liqlip-updater.key");
if (!existsSync(key)) throw new Error(`no signing key: ${key}`);

const REPO = "prodbyEDDY/liqlip";
const tag = `v${version}`;
const name = `Liqlip_${version}_x64-setup.exe`;
const dir = mkdtempSync(join(tmpdir(), "liqlip-release-"));
const file = join(dir, name);

function run(command, args, options = {}) {
  const r = spawnSync(command, args, { stdio: ["ignore", "inherit", "inherit"], ...options });
  if (r.error) throw r.error;
  if (r.status !== 0) process.exit(r.status ?? 1);
}

run("gh", ["release", "download", tag, "--repo", REPO, "--pattern", name, "--dir", dir]);
// The key and its empty password go through the environment: Windows drops an empty argument.
run(process.execPath, [join(root, "node_modules/@tauri-apps/cli/tauri.js"), "signer", "sign", "--app-version", version, file], {
  env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY_PATH: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" },
});

// What the app shows under "Check": plain text, so the part of the notes for people who have it.
const notes = readFileSync(join(root, `docs/releases/${version}.md`), "utf8").replace(/\r\n/g, "\n");
const news = notes.match(/## What's new\n+([\s\S]*?)\n+## /)?.[1].replace(/\*\*|`/g, "").trim();
if (!news) throw new Error(`docs/releases/${version}.md has no "What's new"`);
const latest = {
  version,
  notes: news,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature: readFileSync(`${file}.sig`, "utf8").trim(),
      url: `https://github.com/${REPO}/releases/download/${tag}/${name}`,
    },
  },
};
writeFileSync(join(dir, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
run("gh", ["release", "upload", tag, `${file}.sig`, join(dir, "latest.json"), "--clobber", "--repo", REPO]);
if (process.argv.includes("--draft")) console.log(`\n${tag} is signed and still a draft.`);
else {
  run("gh", ["release", "edit", tag, "--draft=false", "--latest", "--repo", REPO]);
  console.log(`\nPublished: https://github.com/${REPO}/releases/tag/${tag}`);
}
