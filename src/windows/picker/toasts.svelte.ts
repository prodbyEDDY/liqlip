// Shelf toasts (one at a time, newest wins) and the undo memory behind Ctrl+Z (SPEC §3.13):
// "Deleted 3 · Undo" for 6 s; Ctrl+Z takes back the last things done, one by one, for as long as
// the store can (2 minutes).
import type { IconName } from "$lib/icons";

export interface ToastAction {
  label: string;
  /** Icon of the action capsule (default: undo). */
  icon?: IconName;
  run: () => void;
}

export interface ToastState {
  id: number;
  message: string;
  action: ToastAction | null;
  error: boolean;
  icon: IconName;
}

const UNDO_TOAST_MS = 6_000;
/** The store keeps an undo token for 2 minutes (ARCHITECTURE §4.2), counted from the operation. */
const UNDO_MS = 115_000;
const UNDO_MAX = 30;

export interface UndoStep {
  /** Take it back; false = too late. */
  run: () => Promise<boolean>;
  /** The records it is about: the cursor returns to the first one. */
  ids: readonly number[];
}

class Toasts {
  current = $state<ToastState | null>(null);
  #timer: ReturnType<typeof setTimeout> | undefined;
  #seq = 0;
  /** Undoable operations, the last one at the end, and until when each can be taken back. */
  #undo: (UndoStep & { until: number })[] = [];

  show(message: string, opts: { action?: ToastAction; error?: boolean; duration?: number; icon?: IconName } = {}): void {
    clearTimeout(this.#timer);
    const id = ++this.#seq;
    const error = opts.error ?? false;
    this.current = { id, message, action: opts.action ?? null, error, icon: opts.icon ?? (error ? "warning" : "check") };
    this.#timer = setTimeout(() => {
      if (this.current?.id === id) this.current = null;
    }, opts.duration ?? (opts.action ? UNDO_TOAST_MS : 2_400));
  }

  error(message: string): void {
    this.show(message, { error: true, duration: 3_200 });
  }

  dismiss(): void {
    clearTimeout(this.#timer);
    this.current = null;
  }

  /** Remember an undoable operation (the toast itself is shown by the caller). */
  rememberUndo(step: UndoStep): UndoStep {
    const entry = { ...step, until: Date.now() + UNDO_MS };
    this.#undo = [...this.#undo, entry].slice(-UNDO_MAX);
    return entry;
  }

  /** Ctrl+Z has something to take back. */
  get canUndo(): boolean {
    const last = this.#undo.at(-1);
    return last !== undefined && Date.now() <= last.until;
  }

  /** The last step, or the given one (a toast's button takes back what that toast is about, whatever
   *  was done after it). Each is used once; null = none, too late. */
  takeUndo(which?: UndoStep): UndoStep | null {
    const now = Date.now();
    this.#undo = this.#undo.filter((s) => now <= s.until);
    const step = which ? this.#undo.find((s) => s === which) : this.#undo.at(-1);
    this.#undo = this.#undo.filter((s) => s !== step);
    return step ?? null;
  }
}

export const toasts = new Toasts();
