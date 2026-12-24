// Builds the signed installer and `latest.json` for a GitHub release (ARCHITECTURE §19):
//   node scripts/release.mjs notes.txt
// The installed apps look for `latest.json` in the latest release, so upload all three files that
// it prints. The private key stays on the maintainer's PC (LIQLIP_UPDATER_KEY or
// ~/.tauri/liqlip-updater.key); without it the installed apps can never be updated again.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const { version } = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8"));
const key = process.env.LIQLIP_UPDATER_KEY ?? join(homedir(), ".tauri", "liqlip-updater.key");
const notes = process.argv[2] ? readFileSync(process.argv[2], "utf8").trim() : "";
if (!existsSync(key)) throw new Error(`no signing key: ${key}`);

const dir = join(process.env.CARGO_TARGET_DIR ?? join(root, "src-tauri/target"), "release/bundle/nsis");
const name = `Liqlip_${version}_x64-setup.exe`;
for (const f of [name, `${name}.sig`]) rmSync(join(dir, f), { force: true });
const run = spawnSync("pnpm tauri build --bundles nsis --config src-tauri/tauri.release.conf.json", {
  cwd: root,
  shell: true,
  stdio: "inherit",
  env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" },
});
if (run.status !== 0) process.exit(run.status ?? 1);

const latest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature: readFileSync(join(dir, `${name}.sig`), "utf8").trim(),
      url: `https://github.com/prodbyEDDY/liqlip/releases/download/v${version}/${name}`,
    },
  },
};
writeFileSync(join(dir, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
console.log(`\nUpload to the release v${version}:\n  ${[name, `${name}.sig`, "latest.json"].map((f) => join(dir, f)).join("\n  ")}`);
