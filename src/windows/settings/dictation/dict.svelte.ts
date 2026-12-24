// State behind Settings → Dictation, shared by its tabs and the first-run setup. It lives as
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
import { getLocale } from "$lib/i18n/index.svelte";
import type { SttEngineStatus, SttModel, SttModelProgress, SttModelState } from "$lib/ipc/types";
import { settings } from "../settings.svelte";

export interface ModelProgress {
  received: number;
  size: number;
  speed: number;
  error: string | null;
}

/** The first run: `chosen` is the model being set up. */
export type SetupStep = "model" | "key" | "try";

class DictationStore {
  models = $state.raw<SttModel[]>([]);
  status = $state<"loading" | "ready" | "error">("loading");
  engine = $state.raw<SttEngineStatus | null>(null);
  setup = $state<{ step: SetupStep; chosen: string } | null>(null);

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
      .catch(() => {});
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
  }

  /** The first model to arrive (or the one chosen in the setup) becomes the active one. */
  private downloaded(id: string): void {
    if (!this.activeReady || this.setup?.chosen === id) this.use(id);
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
  cancel = (id: string): Promise<void> => dictationModelCancel(id);
  async remove(id: string): Promise<void> {
    await dictationModelDelete(id);
    if (id === this.activeId) settings.set("dictation.model", "");
    await this.load(true);
  }
}

export const dict = new DictationStore();

/** Save a list built from the current settings: its rows are reactive proxies, which the
 *  settings queue (`structuredClone`) cannot take, so it gets a plain copy. */
export function saveList(field: "triggers" | "replacements" | "vocabulary", list: unknown[]): void {
  settings.set(`dictation.${field}`, $state.snapshot(list));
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
