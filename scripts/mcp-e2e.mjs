// Temporary: MCP on a real Windows (removed before the merge). See .github/workflows/mcp-e2e.yml.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const { chromium } = createRequire(join(process.cwd(), "e2e", "x.js"))("playwright-core");
const DATA = join(process.env.APPDATA, "com.liqlip.app");
const DIR = join(process.env.LOCALAPPDATA, "Liqlip");
const EXE = join(DIR, "liqlip.exe");
const CLAUDE = join(homedir(), ".claude.json");
const CODEX = join(homedir(), ".codex", "config.toml");
const setup = join("setup", readdirSync("setup")[0]);
const MODEL = "tinyasr-en-ru-uk";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const text = (p) => (existsSync(p) ? readFileSync(p, "utf8") : "");
async function until(what, f, sec = 60) {
  const end = Date.now() + sec * 1000;
  for (;;) {
    const r = await f();
    if (r) return r;
    if (Date.now() > end) throw new Error(`${what}: not in ${sec} s`);
    await sleep(500);
  }
}
const ps = (script) => execFileSync("powershell", ["-NoProfile", "-Command", `[Console]::OutputEncoding=[Text.Encoding]::UTF8; ${script}`], { encoding: "utf8" }).trim();
const sh = (cmd) => {
  const r = spawnSync(cmd, { shell: true, encoding: "utf8", timeout: 90_000 });
  return `${r.stdout}${r.stderr}`.trim();
};
/** The app itself, without agents' processes and the recognition worker. */
const apps = () => {
  const out = ps(`Get-CimInstance Win32_Process -Filter "Name='liqlip.exe'" | Select-Object ProcessId,ParentProcessId,CommandLine | ConvertTo-Json -Compress`);
  const all = out ? [JSON.parse(out)].flat() : [];
  return all.filter((p) => !/--(mcp|stt-worker)/.test(p.CommandLine ?? ""));
};
const browsers = () => ps(`Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'liqlip' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine }`);
const parentName = (pid) => ps(`(Get-Process -Id ${pid} -ErrorAction SilentlyContinue).ProcessName`);

function rpc(cmd, args, opts = {}) {
  const p = spawn(cmd, args, { stdio: ["pipe", "pipe", "inherit"], ...opts });
  const waits = new Map();
  const notes = [];
  createInterface({ input: p.stdout }).on("line", (l) => {
    let m;
    try { m = JSON.parse(l); } catch { return console.log("  not JSON:", l.slice(0, 200)); }
    if (m.id !== undefined && waits.has(m.id)) waits.get(m.id)(m);
    else notes.push(m);
  });
  let last = 0;
  const send = (o) => p.stdin.write(JSON.stringify({ jsonrpc: "2.0", ...o }) + "\n");
  return {
    p, notes, send,
    call: (method, params = {}) => new Promise((ok, no) => {
      const id = ++last;
      const t = setTimeout(() => no(new Error(`${method}: no answer`)), 90_000);
      waits.set(id, (m) => { clearTimeout(t); ok(m); });
      send({ id, method, params });
    }),
  };
}
const said = (r) => r.result?.content?.[0]?.text ?? JSON.stringify(r);
async function bridge() {
  const b = rpc(EXE, ["--mcp"]);
  await b.call("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "e2e", version: "1" } });
  b.send({ method: "notifications/initialized" });
  b.tool = (name, args) => b.call("tools/call", { name, arguments: args, _meta: { progressToken: name } });
  return b;
}
// The runner is elevated: WebView2 takes the port from the policy of the machine only
// (MicrosoftEdge/WebView2Feedback#5640).
sh(String.raw`reg add HKLM\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments /v liqlip.exe /d --remote-debugging-port=9222 /f`);
const start = () => spawn(EXE, [], { detached: true, stdio: "ignore" }).unref();
const quit = async () => {
  for (const a of apps()) sh(`taskkill /F /PID ${a.ProcessId}`);
  await until("the app is gone", () => apps().length === 0, 20);
  // The next start would join the browser of this one, with its arguments.
  await until("its browser is gone", () => !browsers().length, 20);
};
const visible = () => ps(`Add-Type -Name W -Namespace X -MemberDefinition '[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);'; $ids=(Get-Process liqlip).Id; (Get-Process liqlip | Where-Object { $_.MainWindowHandle -ne 0 }).Count`);

let failed = 0;
async function step(name, f) {
  const t = Date.now();
  try {
    const r = await f();
    console.log(`PASS ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)${r ? `\n     ${String(r).replaceAll("\n", "\n     ")}` : ""}`);
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}\n     ${e.stack ?? e}`);
  }
}

// ── before Liqlip: the agents are there and have settings of their own
const media = mkdtempSync(join(tmpdir(), "медиа "));
const speech = join(media, "созвон с командой.wav");
await step("agents are installed and have been used", () => {
  console.log(sh("claude mcp add --scope user other -- node other.js"));
  // `claude mcp get` talks to servers only in a folder the user has trusted.
  const c = JSON.parse(text(CLAUDE));
  c.projects = { ...c.projects, [process.cwd().replaceAll("\\", "/")]: { hasTrustDialogAccepted: true } };
  writeFileSync(CLAUDE, JSON.stringify(c, null, 2));
  mkdirSync(join(homedir(), ".codex"), { recursive: true });
  writeFileSync(CODEX, "# mine\r\n[features]\r\nweb_search = true\r\n");
  const plain = join(tmpdir(), "speech.wav");
  ps(`Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile('${plain}'); $s.Speak('Good morning everyone. The meeting about the new website is on Friday at five. Please send the documents to the manager before Wednesday.'); $s.Dispose()`);
  renameSync(plain, speech);
  return `${sh("claude --version")} · ${sh("codex --version")} · explorer: ${ps("(Get-Process explorer -ErrorAction SilentlyContinue).Count")}`;
});
const claudeBefore = JSON.parse(text(CLAUDE));

await step("the published 1.5.1, then the update as the app does it", async () => {
  mkdirSync(DATA, { recursive: true });
  writeFileSync(join(DATA, "settings.json"), JSON.stringify({ version: 2, general: { onboardingDone: true, language: "ru" }, dictation: { enabled: true, model: MODEL } }));
  const old = join(tmpdir(), "Liqlip_1.5.1_x64-setup.exe");
  writeFileSync(old, Buffer.from(await (await fetch("https://github.com/prodbyEDDY/liqlip/releases/download/v1.5.1/Liqlip_1.5.1_x64-setup.exe")).arrayBuffer()));
  execFileSync(old, ["/S"]);
  await until("liqlip.exe", () => existsSync(EXE), 60);
  const version = () => ps(`(Get-Item '${EXE}').VersionInfo.ProductVersion`);
  const was = version();
  start();
  await sleep(10_000);
  if (apps().length !== 1) throw new Error(`apps: ${JSON.stringify(apps())}`);
  if (/liqlip/.test(text(CODEX))) throw new Error("already there?");
  await quit();
  spawn(setup, ["/P", "/R", "/UPDATE"], { detached: true, stdio: "ignore" }).unref();
  await until("the new version runs by itself", () => version() !== was && apps().length === 1, 90);
  return `${was} → ${version()}, ${apps()[0].CommandLine}`;
});

await step("the app connects both agents by itself", async () => {
  const t = Date.now();
  await until("both have it", () => text(CLAUDE).includes('"liqlip"') && text(CODEX).includes("[mcp_servers.liqlip]"), 60);
  const s = ((Date.now() - t) / 1000).toFixed(1);
  const now = JSON.parse(text(CLAUDE));
  if (now.mcpServers.liqlip.command.toLowerCase() !== EXE.toLowerCase()) throw new Error(now.mcpServers.liqlip.command);
  if (!now.mcpServers.other || Object.keys(claudeBefore).some((k) => !(k in now))) throw new Error("something of Claude Code is lost");
  if (existsSync(`${CLAUDE}.lock`)) throw new Error("the lock is still there");
  if (!text(CODEX).includes("# mine\r\n[features]\r\nweb_search = true\r\n")) throw new Error(text(CODEX));
  return `after ${s} s\n${JSON.stringify(now.mcpServers.liqlip)}\n${text(CODEX)}`;
});

await step("Claude Code sees it", () => {
  const r = sh("claude mcp get liqlip");
  if (!/Connected/.test(r)) throw new Error(r);
  return r;
});
await step("Codex sees it", () => {
  const r = sh("codex mcp get liqlip");
  if (!/enabled: true/.test(r)) throw new Error(r);
  return r;
});

await step("no model yet: the agent is told so, or it came already", async () => {
  const b = await bridge();
  const r = said(await b.tool("transcribe_file", { path: speech }));
  b.p.stdin.end();
  return r;
});
await step("the model comes by itself", () => until("the model", () => existsSync(join(DATA, "models", MODEL)), 240));

const words = /meeting[\s\S]*website[\s\S]*friday/i;
await step("Codex transcribes a file through the entry", async () => {
  const c = rpc("codex", ["app-server"], { shell: true });
  await c.call("initialize", { clientInfo: { name: "e2e", title: "e2e", version: "1" }, capabilities: { experimentalApi: true } });
  c.send({ method: "initialized" });
  const thread = await c.call("thread/start", {});
  const r = await c.call("mcpServer/tool/call", { threadId: thread.result.thread.id, server: "liqlip", tool: "transcribe_file", arguments: { path: speech } });
  c.p.stdin.end();
  if (!words.test(said(r))) throw new Error(said(r));
  return said(r);
});

let id;
await step("a second question is answered at once, other forms of the path work", async () => {
  const b = await bridge();
  const unix = "/" + speech[0].toLowerCase() + speech.slice(2).replaceAll("\\", "/");
  for (const path of [speech, unix, "file:///" + encodeURI(speech.replaceAll("\\", "/"))]) {
    const t = Date.now();
    const r = said(await b.tool("transcribe_file", { path, format: "timestamps" }));
    if (!words.test(r) || Date.now() - t > 3000) throw new Error(`${path}: ${Date.now() - t} ms\n${r}`);
    id = r.match(/id "([^"]+)"/)[1];
  }
  const srt = join(media, "созвон.srt");
  const saved = said(await b.tool("save_transcript", { id, path: srt }));
  b.p.stdin.end();
  if (!text(srt).includes(" --> ")) throw new Error(saved);
  return `${saved}\n${text(srt)}`;
});

await step("errors are clear", async () => {
  const b = await bridge();
  const out = [];
  for (const path of [join(media, "нет.mp4"), media, join(process.cwd(), "src-tauri/tests/media/mute.mp4"), join(process.cwd(), "package.json")]) {
    const r = await b.tool("transcribe_file", { path });
    if (!r.result.isError) throw new Error(said(r));
    out.push(said(r));
  }
  b.p.stdin.end();
  return out.join("\n");
});

await step("a video with a format of Windows", async () => {
  const b = await bridge();
  const r = said(await b.tool("transcribe_file", { path: join(process.cwd(), "src-tauri/tests/media/a.wma") }));
  b.p.stdin.end();
  if (!/no speech|transcript id/.test(r)) throw new Error(r); // a tone: decoded, nothing said
  return r;
});

await step("ending an agent's process tree leaves the app alone", async () => {
  const before = apps().map((a) => a.ProcessId).join();
  const b = await bridge();
  sh(`taskkill /F /T /PID ${b.p.pid}`);
  await sleep(1000);
  if (apps().map((a) => a.ProcessId).join() !== before) throw new Error("the app went with it");
});

await step("the app is closed: the agent starts it, through the desktop", async () => {
  await quit();
  const b = await bridge();
  const t = Date.now();
  const r = said(await b.tool("transcribe_file", { path: speech }));
  const [app] = apps();
  const parent = app && parentName(app.ParentProcessId);
  if (!words.test(r)) throw new Error(`${r}\napps: ${JSON.stringify(apps())}`);
  sh(`taskkill /F /T /PID ${b.p.pid}`);
  await sleep(1500);
  if (apps().length !== 1) throw new Error("the app went with the agent");
  if (parent !== "explorer") throw new Error(`parent: ${parent}`);
  const old = await bridge();
  const lost = said(await old.tool("get_transcript", { id }));
  old.p.stdin.end();
  if (!/no transcript with this id/.test(lost)) throw new Error(lost);
  return `${((Date.now() - t) / 1000).toFixed(1)} s, parent ${parent}, ${app.CommandLine}\nold id: ${lost}`;
});

// ── the page
let page;
const shot = async (name) => console.log(`SHOT ${name} ${(await page.screenshot({ type: "jpeg", quality: 70 })).toString("base64")}`);
await step("the page shows both agents", async () => {
  let why;
  await quit();
  start();
  await sleep(4000);
  spawnSync(EXE, ["--background"]);
  await sleep(1500);
  const browser = await until("the debugging port", () => chromium.connectOverCDP("http://127.0.0.1:9222").catch((e) => ((why = e), null)), 40).catch((e) => {
    throw new Error(`${e.message}\n${why}\n${browsers()}\n${text(join(DATA, "EBWebView", "DevToolsActivePort"))}`);
  });
  const find = () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("settings"));
  const hidden = find() ? await find().evaluate(() => document.visibilityState) : "no page";
  if (hidden === "visible") throw new Error("--background opened a window");
  spawnSync(EXE, []);
  page = await until("the settings window", find, 30);
  await until("visible", () => page.evaluate(() => document.visibilityState === "visible"), 20);
  await page.getByRole("button", { name: "MCP", exact: true }).first().click();
  await until("two ticks", async () => (await page.getByText("Подключён", { exact: true }).count()) === 2, 20);
  await sleep(700);
  await shot("connected");
  return `with --background: ${hidden}`;
});
await step("switched off: both entries are gone, a running agent is told", async () => {
  const b = await bridge();
  await page.getByRole("switch").click();
  await until("gone", () => !text(CLAUDE).includes('"liqlip"') && !text(CODEX).includes("liqlip"), 10);
  if (!JSON.parse(text(CLAUDE)).mcpServers.other) throw new Error("the other server is gone, too");
  const r = said(await b.tool("transcribe_file", { path: speech }));
  b.p.stdin.end();
  await sleep(500);
  await shot("off");
  if (!/switched this off/.test(r)) throw new Error(r);
  return `${r}\n${text(CODEX)}`;
});
await step("switched on: both are back", async () => {
  await page.getByRole("switch").click();
  await until("back", () => text(CLAUDE).includes('"liqlip"') && text(CODEX).includes("liqlip"), 10);
});
await step("removed in the agent: stays out until asked for", async () => {
  await sleep(1000);
  await page.evaluate(() => window.dispatchEvent(new Event("focus"))); // seen
  await sleep(1000);
  console.log(sh("claude mcp remove liqlip --scope user"));
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const button = page.getByRole("button", { name: "Подключить", exact: true });
  await until("the button", () => button.count(), 10);
  await sleep(500);
  await shot("removed");
  if (text(CLAUDE).includes('"liqlip"')) throw new Error("it came back by itself");
  await button.click();
  await until("back", () => text(CLAUDE).includes('"liqlip"'), 10);
});

await step("an update keeps the entries", async () => {
  const b = await bridge(); // an open session holds liqlip.exe
  execFileSync(setup, ["/S", "/UPDATE"]);
  await sleep(3000);
  if (b.p.exitCode === null && b.p.signalCode === null) throw new Error("the old process is still there");
  if (!text(CLAUDE).includes('"liqlip"') || !text(CODEX).includes("liqlip")) throw new Error("lost");
});
await step("uninstalled: nothing is left with the agents", async () => {
  start();
  await until("the app", () => apps().length === 1, 20);
  await sleep(8000);
  execFileSync(join(DIR, "uninstall.exe"), ["/S"]);
  await until("the program is gone", () => !existsSync(EXE), 60);
  if (text(CLAUDE).includes('"liqlip"') || text(CODEX).includes("liqlip")) throw new Error(`${text(CODEX)}`);
  return text(CODEX);
});

const log = join(DATA, "logs");
if (existsSync(log)) for (const f of readdirSync(log)) console.log(`── ${f}\n${text(join(log, f)).split("\n").slice(-40).join("\n")}`);
console.log(failed ? `${failed} FAILED` : "ALL PASSED");
process.exit(failed ? 1 : 0);
