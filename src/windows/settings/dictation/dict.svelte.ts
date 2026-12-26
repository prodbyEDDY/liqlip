// State behind Settings → Dictation, shared by its pages and the onboarding. It lives as
// long as the window: a download goes on (and its model becomes the active one) while another
// section is open. Facts about a model never change; its state and progress sit in per-id maps,
// so a progress event repaints one card, not the whole catalog.
import { SvelteMap } from "svelte/reactivity";
import {
  dictationEngineStatus,
  dictationModelCancel,
  dictationModelDelete,
  dictationModelDownload,
  dictationModelPause,
  dictationModels,
} from "$lib/ipc/commands";
import { onDictationEngine, onDictationModel } from "$lib/ipc/events";
import { getLocale, t } from "$lib/i18n/index.svelte";
import type { SttEngineStatus, SttModel, SttModelProgress, SttModelState } from "$lib/ipc/types";
import { settings } from "../settings.svelte";
import { toasts } from "../ui.svelte";
import { triggerParts, type Machine } from "./logic";

export interface ModelProgress {
  received: number;
  size: number;
  speed: number;
  error: string | null;
}

class DictationStore {
  models = $state.raw<SttModel[]>([]);
  status = $state<"loading" | "ready" | "error">("loading");
  engine = $state.raw<SttEngineStatus | null>(null);
  /** The engine has answered (or cannot): the video card is known or known to be unknown. */
  engineKnown = $state(false);
  /** The model of "Download and turn on": dictation turns on by itself once it is here. */
  starting = $state("");

  private states = new SvelteMap<string, SttModelState>();
  private progresses = new SvelteMap<string, ModelProgress>();
  private started = false;
  private seq = 0;

  /** Called whenever the section opens; subscribes once. */
  open(): void {
    if (!this.started) {
      this.started = true;
      void onDictationModel((p) => this.apply(p));
      void onDictationEngine((e) => {
        this.engine = e;
      });
    }
    void this.load(this.status === "ready");
    void dictationEngineStatus()
      .then((e) => {
        this.engine = e;
      })
      .catch(() => {})
      .finally(() => {
        this.engineKnown = true;
      });
  }

  async load(quiet = false): Promise<void> {
    const mine = ++this.seq;
    if (!quiet) this.status = "loading";
    try {
      const list = await dictationModels();
      if (mine !== this.seq) return;
      for (const m of list) this.apply(m);
      this.models = list;
      this.status = "ready";
    } catch {
      if (mine === this.seq && !quiet) this.status = "error";
    }
  }

  private apply(p: SttModelProgress | SttModel): void {
    const before = this.states.get(p.id);
    // Only touch `states` when the state actually changes: 5–10 Hz download progress ticks
    // keep `state === "downloading"` and must not re-filter/re-sort the whole 45-model catalog.
    if (before !== p.state) this.states.set(p.id, p.state);
    this.progresses.set(p.id, { received: p.receivedBytes, size: p.sizeBytes, speed: p.bytesPerSec, error: p.error });
    if (p.state === "ready" && before !== undefined && before !== "ready") this.downloaded(p.id);
    // Cancelled: nothing to wait for any more.
    if (p.state === "none" && before !== undefined && before !== "none" && this.starting === p.id) this.starting = "";
  }

  /** The first model to arrive (or the one dictation waits for) becomes the active one. */
  private downloaded(id: string): void {
    const awaited = this.starting === id;
    if (!this.activeReady || awaited) this.use(id);
    if (awaited) void this.turnOn();
  }

  /** One press from nothing to a working dictation: use the model if it is here, else download it
   *  and turn on when it arrives — even if the person has left for another section. */
  async begin(id: string): Promise<void> {
    if (this.stateOf(id) === "ready") {
      this.use(id);
      return this.turnOn();
    }
    this.starting = id;
    try {
      await this.download(id);
    } catch (e) {
      this.starting = "";
      throw e;
    }
  }

  private async turnOn(): Promise<void> {
    this.starting = "";
    settings.set("dictation.enabled", true);
    await settings.idle();
    const failed = settings.message("dictation.enabled");
    const key = settings.value?.dictation.triggers[0]?.input;
    toasts.show(
      failed
        ? { message: failed, icon: "warning" }
        : { message: key ? t("settings.dict.setup.doneToast", { key: triggerLabel(key) }) : t("settings.dict.setup.doneToastNoKey"), icon: "check", duration: 6000 },
    );
  }

  /** What the advice is based on. */
  get machine(): Machine {
    return { gpu: !!this.engine?.gpuName, cores: navigator.hardwareConcurrency || 8 };
  }
  /** The language people dictate in here: the hint from the settings, else the interface one. */
  get language(): string {
    const l = settings.value?.dictation.language ?? "auto";
    return l === "auto" ? getLocale() : l;
  }

  stateOf = (id: string): SttModelState => this.states.get(id) ?? "none";
  progressOf = (id: string): ModelProgress | undefined => this.progresses.get(id);
  receivedOf = (id: string): number => this.progresses.get(id)?.received ?? 0;

  get activeId(): string {
    return settings.value?.dictation.model ?? "";
  }
  get active(): SttModel | undefined {
    return this.models.find((m) => m.id === this.activeId);
  }
  /** There is a chosen model and its files are here. */
  get activeReady(): boolean {
    return this.activeId !== "" && this.stateOf(this.activeId) === "ready";
  }

  use(id: string): void {
    if (id !== this.activeId) settings.set("dictation.model", id);
  }

  // Commands reject with a string; the caller shows it.
  download = (id: string): Promise<void> => dictationModelDownload(id);
  pause = (id: string): Promise<void> => dictationModelPause(id);
  async cancel(id: string): Promise<void> {
    await dictationModelCancel(id);
    // Otherwise the small model would come by itself at the next start (`dictation/starter.rs`).
    if (id === this.activeId) settings.set("dictation.model", "");
  }
  async remove(id: string): Promise<void> {
    await dictationModelDelete(id);
    if (id === this.activeId) settings.set("dictation.model", "");
    await this.load(true);
  }
}

export const dict = new DictationStore();

/** Save a list built from the current settings: its rows are reactive proxies, which the
 *  settings queue (`structuredClone`) cannot take, so it gets a plain copy. */
export function saveList(field: "triggers" | "editTriggers" | "replacements" | "vocabulary", list: unknown[]): void {
  settings.set(`dictation.${field}`, $state.snapshot(list));
}

/** "RAlt" → "Right Alt": a dictation key in words. */
export function triggerLabel(input: string): string {
  return triggerParts(input)
    .map((p) => ("key" in p ? t(p.key) : p.text))
    .join(" + ");
}

// ── language names (Intl), cached per interface language ─────────────────────

const names = new Map<string, Intl.DisplayNames | null>();

/** "ru" → "русский" / "Russian"; a code Intl does not know stays a code. */
export function langName(code: string): string {
  const locale = getLocale();
  if (!names.has(locale)) {
    try {
      names.set(locale, new Intl.DisplayNames([locale], { type: "language" }));
    } catch {
      names.set(locale, null);
    }
  }
  try {
    return names.get(locale)?.of(code) ?? code;
  } catch {
    return code;
  }
}

/** Sentence case for a language that stands alone (a menu item, the start of a line). */
export function langTitle(code: string): string {
  const n = langName(code);
  return n.charAt(0).toLocaleUpperCase() + n.slice(1);
}
