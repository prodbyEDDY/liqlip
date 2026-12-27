// Mock of the dictation commands (owner: dictation settings UI, docs/dictation.md §8.4): the
// catalog with simulated downloads, the engine, the microphone level, "try it", the full
// dictation cycle for the overlay page, trigger recording and the keys of the AI services.
//
// ?mock-dict=<flag,flag,…> (browser only):
//   ready        Parakeet V3 is downloaded and active, dictation is on (first load of a clean
//                profile: a choice saved in localStorage wins). Implied on /dictation.html
//   starter      a new copy: dictation is on and its small model comes by itself; on the settings
//                page the keys work like the global ones (`hotkeys:fired`, right Alt dictates into
//                the focused field) · deaf — with it, no key ever answers
//   lt           Parakeet Ultra comes from Liquid Tools (`ready`, `reused`)
//   reset        forget the saved mock models, key and `settings.dictation` first
//   slow · fast  downloads at ~3 MB/s · ~400 MB/s (default ~60 MB/s)
//   net · disk · sum · http · io    downloads stop at 40 % with network / disk_full /
//                checksum (after the check) / http_404 / io; a retry succeeds
//   nomodels     dictation_models rejects · empty — an empty catalog · hang — never answers
//   nomic · denied · lost · silent · short   recording ends with no_mic / mic_denied /
//                mic_lost (after 2 s) / no_speech / too_short
//   fallback     GPU asked for, CPU used · enginefail — the model does not load · cpu — no GPU
//   key          a key of the chosen service is saved · badkey — it is rejected · offline — no network ·
//                copyfail / replacefail — the buttons of the card fail
//                polishfail — the polish step times out (the notice `polish_timeout`)
//   auto         /dictation.html: dictations run by themselves, one after another
//
// Pages do not share a running dictation (one mock per tab); settings, ready models and the
// key hint are shared through localStorage. The key itself is never stored.
import type {
  ApiKeyStatus,
  PolishProvider,
  DictationErrorCode,
  DictationLevel,
  DictationPartial,
  DictationPhase,
  DictationResult,
  DictationState,
  MicInfo,
  Settings,
  SttEngineStatus,
  SttModel,
  SttModelProgress,
  TriggerCaptured,
} from "../types";
import { activeModifiers, isModifierCode, keyToken, modifierToken } from "$lib/hotkey";
import type { Args } from "./clips";
import { fail, flags, mockEmit, mockListen } from "./bus";
import { mockCatalog } from "./dictationCatalog";
import { currentSettings, dictFlags } from "./settings";
import { mockTarget } from "./system";

const has = (f: string) => dictFlags.has(f);
/** Node tests run without artificial waits. */
const ms = (n: number) => (flags.latency ? n : 1);
const wait = (n: number) => new Promise<void>((r) => setTimeout(r, ms(n)));
const ERROR_FLAGS = { nomic: "no_mic", denied: "mic_denied" } as const;

// ── saved between pages ──────────────────────────────────────────────────────

const STORAGE_KEY = "liqlip.mock.dictation";
interface Saved {
  ready: string[];
  /** service → the end of its key */
  hints: Partial<Record<PolishProvider, string>>;
}

function loadSaved(): Saved {
  let saved: Saved = { ready: [], hints: {} };
  try {
    const raw = typeof localStorage !== "undefined" && !has("reset") ? localStorage.getItem(STORAGE_KEY) : null;
    if (raw) saved = { ...saved, ...(JSON.parse(raw) as Partial<Saved>) };
  } catch {
    /* start clean */
  }
  if (has("ready") && !saved.ready.includes("parakeet-tdt-0.6b-v3")) saved.ready.push("parakeet-tdt-0.6b-v3");
  if (has("key") && !Object.keys(saved.hints).length) saved.hints.anthropic = "x7Qk";
  return saved;
}

const saved = loadSaved();

function persist(): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(saved));
  } catch {
    /* unavailable (node tests) */
  }
}

// ── models ───────────────────────────────────────────────────────────────────

const models: SttModel[] = has("empty")
  ? []
  : mockCatalog().map((m) => {
      const reused = has("lt") && m.id === "parakeet-ultra";
      return saved.ready.includes(m.id) || reused ? { ...m, state: "ready", receivedBytes: m.sizeBytes, reused } : m;
    });
const downloads = new Map<string, ReturnType<typeof setTimeout>>();
/** The simulated failure happens once per model, so "retry" shows the way out. */
const failed = new Set<string>();
const TICK_MS = 200;
const bytesPerTick = ((has("slow") ? 3 : has("fast") ? 400 : 60) * 1024 * 1024 * TICK_MS) / 1000;
const downloadError = has("net") ? "network" : has("disk") ? "disk_full" : has("http") ? "http_404" : has("io") ? "io" : null;

function find(id: unknown): SttModel {
  const m = models.find((x) => x.id === id);
  if (!m) throw fail("not_found", `model ${String(id)}`);
  return m;
}

function emitModel(m: SttModel): void {
  const { id, state, receivedBytes, sizeBytes, bytesPerSec, error } = m;
  mockEmit<SttModelProgress>("dictation:model", { id, state, receivedBytes, sizeBytes, bytesPerSec, error });
}

function setModel(m: SttModel, patch: Partial<SttModel>): void {
  Object.assign(m, patch);
  emitModel(m);
}

function stopDownload(id: string): void {
  clearTimeout(downloads.get(id));
  downloads.delete(id);
}

function downloadTick(m: SttModel): void {
  const speed = bytesPerTick * (0.8 + Math.random() * 0.4);
  const received = Math.min(m.sizeBytes, m.receivedBytes + (flags.latency ? speed : m.sizeBytes / 4));
  if (downloadError && !failed.has(m.id) && received >= m.sizeBytes * 0.4) {
    failed.add(m.id);
    stopDownload(m.id);
    setModel(m, { state: "error", error: downloadError, receivedBytes: received, bytesPerSec: 0 });
    return;
  }
  if (received < m.sizeBytes) {
    setModel(m, { state: "downloading", receivedBytes: received, bytesPerSec: Math.round((speed * 1000) / TICK_MS) });
    downloads.set(m.id, setTimeout(() => downloadTick(m), ms(TICK_MS)));
    return;
  }
  setModel(m, { state: "verifying", receivedBytes: m.sizeBytes, bytesPerSec: 0 });
  downloads.set(
    m.id,
    setTimeout(() => {
      downloads.delete(m.id);
      if (has("sum") && !failed.has(m.id)) {
        failed.add(m.id);
        setModel(m, { state: "error", error: "checksum", receivedBytes: 0 });
        return;
      }
      saved.ready.push(m.id);
      persist();
      setModel(m, { state: "ready", error: null });
    }, ms(900)),
  );
}

function download({ id }: Args): void {
  const m = find(id);
  if (m.state === "ready" || downloads.has(m.id)) return;
  setModel(m, { state: "downloading", error: null, bytesPerSec: 0 });
  downloads.set(m.id, setTimeout(() => downloadTick(m), ms(TICK_MS)));
}

function pauseDownload({ id }: Args): void {
  const m = find(id);
  if (m.state !== "downloading") return;
  stopDownload(m.id);
  setModel(m, { state: "paused", bytesPerSec: 0 });
}

function cancelDownload({ id }: Args): void {
  const m = find(id);
  if (m.state === "ready" || m.state === "none") return;
  stopDownload(m.id);
  setModel(m, { state: "none", receivedBytes: 0, bytesPerSec: 0, error: null });
}

function deleteModel({ id }: Args): void {
  const m = find(id);
  if (m.reused) throw fail("invalid", "reused");
  if (m.state !== "ready") return;
  if (engine.model === m.id) unload();
  saved.ready = saved.ready.filter((x) => x !== m.id);
  persist();
  setModel(m, { state: "none", receivedBytes: 0 });
}

// ── engine ───────────────────────────────────────────────────────────────────

const UNLOADED: SttEngineStatus = { state: "unloaded", model: null, device: null, gpuName: null, gpuFallback: false, loadMs: 0, error: null };
let engine: SttEngineStatus = { ...UNLOADED };
let loading: Promise<SttEngineStatus> | null = null;
/** Bumped by unload: a load that finishes later is dropped. */
let engineRun = 0;

function setEngine(next: SttEngineStatus): SttEngineStatus {
  engine = next;
  mockEmit<SttEngineStatus>("dictation:engine", engine);
  return engine;
}

function activeModel(): SttModel | undefined {
  const id = currentSettings().dictation.model;
  return models.find((m) => m.id === id && m.state === "ready");
}

function unload(): void {
  engineRun++;
  loading = null;
  if (engine.state !== "unloaded") setEngine({ ...UNLOADED });
}

function load(): Promise<SttEngineStatus> {
  const m = activeModel();
  if (!m) return Promise.reject(fail("invalid", "no_model"));
  if (engine.state === "ready" && engine.model === m.id) return Promise.resolve(engine);
  if (loading && engine.model === m.id) return loading;
  const run = ++engineRun;
  setEngine({ ...UNLOADED, state: "loading", model: m.id });
  loading = wait(1100).then(() => {
    if (run !== engineRun) return engine;
    loading = null;
    if (has("enginefail")) return setEngine({ ...UNLOADED, state: "error", model: m.id, error: "model_failed" });
    const wantsGpu = currentSettings().dictation.device !== "cpu" && m.gpu && !has("cpu");
    const gpu = wantsGpu && !has("fallback");
    return setEngine({
      state: "ready",
      model: m.id,
      device: gpu ? "gpu" : "cpu",
      gpuName: gpu ? "NVIDIA GeForce RTX 4070" : null,
      gpuFallback: wantsGpu && !gpu,
      loadMs: 1100,
      error: null,
    });
  });
  return loading;
}

let watchingSettings = false;
/** A new model or device frees the loaded engine, as the native side does. */
function watchSettings(): void {
  if (watchingSettings) return;
  watchingSettings = true;
  const key = (s: Settings) => `${s.dictation.model}|${s.dictation.device}`;
  let last = key(currentSettings());
  mockListen<Settings>("settings:changed", (s) => {
    if (key(s) === last) return;
    last = key(s);
    unload();
  });
}

// ── microphone ───────────────────────────────────────────────────────────────

const MICS: MicInfo[] = has("nomic")
  ? []
  : [
      { id: "mock-shure", name: "Microphone (Shure MV7+)", isDefault: true },
      { id: "mock-array", name: "Microphone Array (Realtek(R) Audio)", isDefault: false },
      { id: "mock-webcam", name: "Microphone (Logitech BRIO 4K Ultra HD Webcam)", isDefault: false },
    ];

/** A speech-like envelope: syllables inside phrases with short pauses. */
function levelAt(t: number): number {
  if (has("silent")) return 0.004 + Math.random() * 0.004;
  const phrase = Math.sin(t / 900) > -0.55 ? 1 : 0.06;
  const syllable = 0.55 + 0.45 * Math.sin(t / 95) * Math.sin(t / 37);
  return Math.min(1, 0.02 + phrase * syllable * (0.22 + Math.random() * 0.1));
}

let levelTimer: ReturnType<typeof setInterval> | undefined;

function startLevel(id: number): void {
  stopLevel();
  const from = Date.now();
  levelTimer = setInterval(() => mockEmit<DictationLevel>("dictation:level", { session: id, level: levelAt(Date.now() - from) }), 33);
}

function stopLevel(): void {
  clearInterval(levelTimer);
  levelTimer = undefined;
}

function micTest({ on }: Args): void {
  if (session.phase !== "idle" && session.phase !== "error") return; // the recording owns the microphone
  if (!on) return stopLevel();
  if (has("nomic")) throw fail("failed", "no_mic");
  if (has("denied")) throw fail("failed", "mic_denied");
  startLevel(0);
}

// ── a dictation ──────────────────────────────────────────────────────────────

const SAMPLES = {
  ru: ["ну в общем давайте перенесём встречу на четверг эээ на три часа и я пришлю всем новую ссылку", "Ну, в общем, давайте перенесём встречу на четверг, э-э, на три часа, и я пришлю всем новую ссылку."],
  en: ["so um let's move the meeting to thursday at three and i will send everyone the new link", "So, um, let's move the meeting to Thursday at three, and I will send everyone the new link."],
} as const;

const sampleLang = (): "ru" | "en" => {
  const g = currentSettings().general.language;
  if (g !== "system") return g;
  return typeof navigator !== "undefined" && navigator.language?.toLowerCase().startsWith("ru") ? "ru" : "en";
};

/** Raw recognition and the text after the local rules, following the switches. */
function recognised(): { raw: string; text: string } {
  const d = currentSettings().dictation;
  const [plain, full] = SAMPLES[sampleLang()];
  const raw: string = (activeModel()?.punctuation ?? true) ? full : plain;
  let text = raw;
  if (d.removeFillers) {
    text = text
      .replace(/^(Ну, в общем, |ну в общем |So, um, |so um )/, "")
      .replace(/,? ?(э-э,|эээ)/, "")
      .replace(/^./, (c) => (d.capitalization ? c.toUpperCase() : c));
  }
  if (!d.punctuation) text = text.replace(/[.,]/g, "");
  if (!d.capitalization) text = text.toLowerCase();
  for (const r of d.replacements) {
    const from = r.from.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    text = text.replace(new RegExp(`(?<![\\p{L}\\p{N}])${from}(?![\\p{L}\\p{N}])`, "giu"), () => r.to);
  }
  return { raw, text };
}

const POLISHED = {
  ru: {
    code: "Давайте перенесём встречу на четверг, на три часа. Я пришлю всем новую ссылку.",
    clean: "Давайте перенесём встречу на четверг, на три часа. Я пришлю всем новую ссылку.",
    formal: "Предлагаю перенести встречу на четверг, на 15:00. Новую ссылку направлю всем участникам.",
    message: "Давайте перенесём встречу на четверг, на три 🙂 Ссылку скину!",
    notes: "— Встреча: четверг, 15:00\n— Отправить всем новую ссылку",
    translate: "Let's move the meeting to Thursday at three. I'll send everyone the new link.",
    custom: "Встреча переносится на четверг, 15:00. Новую ссылку пришлю.",
  },
  en: {
    code: "Let's move the meeting to Thursday at three. I'll send everyone the new link.",
    clean: "Let's move the meeting to Thursday at three. I'll send everyone the new link.",
    formal: "I suggest moving the meeting to Thursday at 3:00 PM. I will send the new link to all participants.",
    message: "Let's move the meeting to Thursday at three 🙂 I'll send the link!",
    notes: "— Meeting: Thursday, 3:00 PM\n— Send everyone the new link",
    translate: "Verschieben wir das Treffen auf Donnerstag um drei. Ich schicke allen den neuen Link.",
    custom: "The meeting moves to Thursday, 3 PM. New link to follow.",
  },
} as const;

let session: DictationState = { phase: "idle", session: 0, error: null, target: null, triggerMode: "auto", startedAt: null, notice: null, done: false, card: null };
/** Bumped whenever the running flow must stop (cancel, a new session). */
let flow = 0;
let trying = false;
let tryStarted = 0;
let tryError: DictationErrorCode | null = null;
let lastText = "";
let partialTimer: ReturnType<typeof setInterval> | undefined;

function setPhase(phase: DictationPhase, patch: Partial<DictationState> = {}): void {
  session = { ...session, error: null, done: false, card: null, ...patch, phase, startedAt: phase === "listening" ? Date.now() : null };
  mockEmit<DictationState>("dictation:state", session);
}

function stopInput(): void {
  stopLevel();
  clearInterval(partialTimer);
}

/** An error stays for a moment (the overlay shows it), then the session is over. */
function endWithError(error: DictationErrorCode): void {
  stopInput();
  const mine = ++flow;
  setPhase("error", { error });
  setTimeout(() => {
    if (mine === flow) setPhase("idle");
  }, ms(2600));
}

/** Words arrive one by one; the last two are still a guess. */
function startPartials(id: number): void {
  clearInterval(partialTimer);
  if (currentSettings().dictation.live === "off" || has("silent")) return;
  const words = recognised().text.split(" ");
  let n = 0;
  partialTimer = setInterval(() => {
    n = Math.min(words.length, n + 1);
    const cut = n === words.length ? n : Math.max(0, n - 2);
    mockEmit<DictationPartial>("dictation:partial", { session: id, committed: words.slice(0, cut).join(" "), tentative: words.slice(cut, n).join(" ") });
    if (n === words.length) clearInterval(partialTimer);
  }, 260);
}

/** starting → listening. Resolves with an error code when it could not start. */
async function begin(target: DictationState["target"]): Promise<DictationErrorCode | null> {
  const mine = ++flow;
  const mode = currentSettings().dictation.triggers[0]?.mode ?? "toggle";
  setPhase("starting", { session: session.session + 1, target, triggerMode: mode, notice: null });
  await wait(220);
  if (mine !== flow) return null;
  const error: DictationErrorCode | null = !activeModel() ? "no_model" : has("nomic") ? ERROR_FLAGS.nomic : has("denied") ? ERROR_FLAGS.denied : null;
  if (error) {
    endWithError(error);
    return error;
  }
  void load().catch(() => {});
  setPhase("listening");
  startLevel(session.session);
  startPartials(session.session);
  if (has("lost")) {
    setTimeout(() => {
      if (mine !== flow) return;
      tryError = "mic_lost";
      endWithError("mic_lost");
    }, ms(2000));
  }
  return null;
}

function usesCloud(): boolean {
  const p = currentSettings().dictation.polish;
  return p.enabled && !!saved.hints[p.provider];
}

/** listening → transcribing → (polishing) → (inserting) → idle. */
async function finish(insert: boolean): Promise<DictationResult> {
  const mine = flow;
  const audioMs = Math.max(400, Date.now() - (session.startedAt ?? Date.now()));
  const none = (error: DictationErrorCode | null): DictationResult => ({ text: "", rawText: "", audioMs, recognitionMs: 0, polishMs: 0, error });
  stopInput();
  setPhase("transcribing");
  await wait(520);
  if (mine !== flow) return none(null);
  const error: DictationErrorCode | null = has("silent") ? "no_speech" : has("short") ? "too_short" : has("enginefail") ? "model_failed" : null;
  if (error) {
    endWithError(error);
    return none(error);
  }
  const { raw, text: local } = recognised();
  let text = local;
  let polishMs = 0;
  let notice: string | null = null;
  if (usesCloud()) {
    setPhase("polishing");
    await wait(900);
    if (mine !== flow) return none(null);
    if (has("polishfail")) notice = "polish_timeout";
    else {
      text = POLISHED[sampleLang()][currentSettings().dictation.polish.preset];
      polishMs = 900;
    }
  }
  lastText = text;
  if (insert) {
    setPhase("inserting", { notice });
    await wait(180);
    if (mine !== flow) return none(null);
  }
  setPhase("idle", { notice, done: insert && notice === null });
  return { text, rawText: raw, audioMs, recognitionMs: 340, polishMs, error: null };
}

async function toggle(): Promise<void> {
  if (session.phase === "idle" || session.phase === "error") {
    trying = false;
    await begin(mockTarget());
  } else if (session.phase === "listening") await finish(true);
}

function cancel(): void {
  flow++;
  trying = false;
  stopInput();
  if (session.phase !== "idle") setPhase("idle");
}

async function tryStart(): Promise<void> {
  if (session.phase !== "idle" && session.phase !== "error") throw fail("busy", "a dictation is running");
  trying = true;
  tryError = null;
  tryStarted = Date.now();
  const error = await begin(null);
  if (!error) return;
  trying = false;
  throw fail("failed", error);
}

async function tryStop(): Promise<DictationResult> {
  if (!trying) throw fail("invalid", "not recording");
  trying = false;
  if (tryError) return { text: "", rawText: "", audioMs: Date.now() - tryStarted, recognitionMs: 0, polishMs: 0, error: tryError };
  return finish(false);
}

/** `?mock-dict=auto` on the overlay page: dictations run by themselves. */
let autoStarted = false;
function autoRun(): void {
  if (autoStarted || !has("auto") || typeof location === "undefined" || !location.pathname.endsWith("dictation.html")) return;
  autoStarted = true;
  const loop = async () => {
    await wait(700);
    await toggle();
    await wait(6000);
    await toggle();
    await wait(1800);
    void loop();
  };
  void loop();
}

/** `?mock-dict=starter`: what the native side does for the onboarding. */
let starterBooted = false;
function starter(): void {
  if (starterBooted || !has("starter") || typeof window === "undefined") return;
  starterBooted = true;
  const m = models.find((x) => x.id === currentSettings().dictation.model);
  if (m && m.state !== "ready") download({ id: m.id });
  if (has("deaf")) return;
  const fire = (e: KeyboardEvent) => {
    const key = keyToken(e);
    const chord = [...activeModifiers(e), key].join(" + ");
    const hk = currentSettings().hotkeys;
    const name = key && (Object.keys(hk) as (keyof typeof hk)[]).find((k) => hk[k] === chord);
    if (name) mockEmit("hotkeys:fired", { field: `hotkeys.${name}` });
  };
  window.addEventListener("keydown", (e) => {
    if (e.code !== "PrintScreen") fire(e);
    if (e.code === "AltRight" && !e.repeat) void toggle();
  });
  window.addEventListener("keyup", (e) => {
    if (e.code === "PrintScreen") fire(e);
    if (e.code !== "AltRight" || session.phase !== "listening") return;
    void finish(true).then(({ text }) => text && document.execCommand("insertText", false, `${text} `));
  });
}

// ── trigger recording ────────────────────────────────────────────────────────

const MOUSE: Record<number, string> = { 1: "MouseMiddle", 3: "Mouse4", 4: "Mouse5" };
let stopRecording: (() => void) | null = null;

/** Keys of this page only: a lone modifier counts when released with nothing pressed after it. */
function record({ on }: Args): void {
  stopRecording?.();
  if (!on || typeof window === "undefined") return;
  let lone: string | null = null;
  const done = (input: string) => {
    stopRecording?.();
    mockEmit<TriggerCaptured>("dictation:trigger_captured", { input });
  };
  const onDown = (e: KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (isModifierCode(e.code)) {
      const token = modifierToken(e.code);
      const family = e.code.startsWith("Control") ? "Ctrl" : e.code.startsWith("Meta") ? "Super" : e.code.startsWith("Alt") ? "Alt" : "Shift";
      lone = token ? [...activeModifiers(e).filter((m) => m !== family), token].join(" + ") : null;
      return;
    }
    lone = null;
    if (e.code === "Escape" && activeModifiers(e).length === 0) return done("");
    const key = keyToken(e);
    if (key) done([...activeModifiers(e), key].join(" + "));
  };
  const onUp = (e: KeyboardEvent) => {
    e.preventDefault();
    if (lone) done(lone);
  };
  const onMouse = (e: MouseEvent) => {
    const button = MOUSE[e.button];
    if (!button) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.type === "mouseup") done([...activeModifiers(e), button].join(" + "));
  };
  window.addEventListener("keydown", onDown, true);
  window.addEventListener("keyup", onUp, true);
  window.addEventListener("mousedown", onMouse, true);
  window.addEventListener("mouseup", onMouse, true);
  stopRecording = () => {
    stopRecording = null;
    window.removeEventListener("keydown", onDown, true);
    window.removeEventListener("keyup", onUp, true);
    window.removeEventListener("mousedown", onMouse, true);
    window.removeEventListener("mouseup", onMouse, true);
  };
}

// ── keys of the AI services ────────────────────────────────────────────────────────────

const keyStatus = (p: PolishProvider): ApiKeyStatus => ({ present: !!saved.hints[p], hint: saved.hints[p] ?? "" });

async function needKey(p: PolishProvider): Promise<void> {
  if (!saved.hints[p]) throw fail("invalid", "key");
  await wait(700);
  if (has("offline")) throw fail("failed", "network");
  if (has("badkey")) throw fail("invalid", "key");
}

export const dictationHandlers: Record<string, (args: Args) => unknown> = {
  dictation_state: () => {
    autoRun();
    return session;
  },
  // Like the native command, these answer at once; the phases arrive as events.
  dictation_toggle: () => void toggle(),
  dictation_cancel: cancel,
  dictation_repeat_last: () => {
    if (!lastText) throw fail("not_found", "nothing dictated yet");
  },
  dictation_card_copy: () => {
    if (has("copyfail")) throw fail("busy", "the clipboard is held by another app");
    setPhase("idle", { done: true });
  },
  dictation_card_replace: () => {
    if (has("replacefail")) throw fail("failed", "insert_failed");
    setPhase("idle", { done: true });
  },
  dictation_card_close: () => setPhase("idle"),
  dictation_card_shown: () => {},
  dictation_try_start: tryStart,
  dictation_try_stop: tryStop,
  dictation_mics: () => MICS,
  dictation_mic_test: micTest,
  dictation_models: () => {
    if (has("hang")) return new Promise(() => {});
    if (has("nomodels")) throw fail("failed", "io");
    watchSettings();
    starter();
    return models;
  },
  dictation_model_download: download,
  dictation_model_pause: pauseDownload,
  dictation_model_cancel: cancelDownload,
  dictation_model_delete: deleteModel,
  dictation_models_folder: () => {},
  dictation_engine_status: () => engine,
  dictation_engine_load: load,
  dictation_engine_unload: unload,
  dictation_trigger_record: record,
  dictation_key_status: ({ provider }) => keyStatus(provider as PolishProvider),
  dictation_key_set: ({ provider, key }) => {
    const k = String(key ?? "").trim();
    if (!k || /\s/.test(k)) throw fail("invalid", "key");
    saved.hints[provider as PolishProvider] = k.slice(-4);
    persist();
    return keyStatus(provider as PolishProvider);
  },
  dictation_key_clear: ({ provider }) => {
    delete saved.hints[provider as PolishProvider];
    persist();
  },
  dictation_key_test: ({ provider }) => needKey(provider as PolishProvider),
  dictation_polish_test: async ({ text }) => {
    if (!String(text ?? "").trim()) throw fail("invalid", "text");
    await needKey(currentSettings().dictation.polish.provider);
    if (has("polishfail")) throw fail("failed", "timeout");
    return POLISHED[sampleLang()][currentSettings().dictation.polish.preset];
  },
};
