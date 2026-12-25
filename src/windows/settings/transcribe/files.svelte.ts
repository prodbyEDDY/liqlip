// The files of Settings → Transcribe files. The queue itself is native and goes on when the window
// is closed; this is its picture. Lives as long as the window.
import { transcribeList, transcribeRemove } from "$lib/ipc/commands";
import { onTranscribeChanged } from "$lib/ipc/events";
import type { Transcript } from "$lib/ipc/types";

class Files {
  list = $state.raw<Transcript[]>([]);
  status = $state<"loading" | "ready" | "error">("loading");
  /** Texts with the time of every piece. */
  times = $state(false);

  private started = false;
  /** Taken off the page; the text can still come back for a moment (`remove`). */
  private hidden = new Set<number>();
  /** When a file began and how much of it was behind then: the pace. */
  private begun = new Map<number, { at: number; doneMs: number }>();

  open(): void {
    if (!this.started) {
      this.started = true;
      void onTranscribeChanged((t) => this.apply(t));
    }
    void this.load();
  }

  async load(): Promise<void> {
    try {
      for (const t of await transcribeList()) this.apply(t);
      this.status = "ready";
    } catch {
      if (this.status !== "ready") this.status = "error";
    }
  }

  private apply(t: Transcript): void {
    if (t.state !== "running") this.begun.delete(t.id);
    // The first piece includes loading the model: the pace is counted from its end.
    else if (t.doneMs > 0 && !this.begun.has(t.id)) this.begun.set(t.id, { at: Date.now(), doneMs: t.doneMs });
    if (this.hidden.has(t.id)) return;
    const at = this.list.findIndex((x) => x.id === t.id);
    this.list = at < 0 ? [...this.list, t].sort((a, b) => a.id - b.id) : this.list.with(at, t);
  }

  /** Milliseconds of sound per second of work; 0 = too early to say. */
  pace(t: Transcript): number {
    const from = this.begun.get(t.id);
    const seconds = from ? (Date.now() - from.at) / 1000 : 0;
    return from && seconds > 0 ? (t.doneMs - from.doneMs) / seconds : 0;
  }

  /** Off the page now; really forgotten by `forget`, or put back by `restore`. */
  hide(t: Transcript): void {
    this.hidden.add(t.id);
    this.list = this.list.filter((x) => x.id !== t.id);
  }
  restore(t: Transcript): void {
    this.hidden.delete(t.id);
    this.apply(t);
  }
  forget(id: number): void {
    if (this.hidden.has(id)) void transcribeRemove(id).catch(() => {});
  }
}

export const files = new Files();
