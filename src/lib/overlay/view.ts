// What the dictation overlay shows (pure, tested in tests/dictationOverlay.test.mjs).
// Views: Cap.svelte, LiveText.svelte, src/windows/dictation/Dictation.svelte (docs/dictation.md §6).
import type { TranslationKey } from "$lib/i18n/en";
import type { DictationErrorCode, DictationPhase, DictationState } from "$lib/ipc/types";

/** Exit animation; Rust hides the window at 360 ms (`dictation/overlay.rs::EXIT`). */
export const EXIT_MS = 320;
/** An error or a notice stays this long (`dictation/overlay.rs::READ`). */
export const READ_MS = 2600;

export type CapState = "idle" | "listening" | "transcribing" | "polishing" | "inserting" | "error";

const CAP: Record<DictationPhase, CapState> = {
  idle: "idle",
  starting: "listening", // the cap answers the key at once, before the microphone opens
  listening: "listening",
  transcribing: "transcribing",
  polishing: "polishing",
  inserting: "inserting",
  error: "error",
};

export function capState(phase: DictationPhase): CapState {
  return CAP[phase];
}

const ERRORS = {
  no_model: "dictation.error.noModel",
  model_loading: "dictation.error.modelLoading",
  model_failed: "dictation.error.modelFailed",
  no_mic: "dictation.error.noMic",
  mic_denied: "dictation.error.micDenied",
  mic_lost: "dictation.error.micLost",
  too_short: "dictation.error.tooShort",
  no_speech: "dictation.error.noSpeech",
  insert_failed: "dictation.error.insertFailed",
  elevated: "dictation.error.elevated",
  failed: "dictation.error.failed",
} as const satisfies Record<DictationErrorCode, TranslationKey>;

const NOTICES: Record<string, TranslationKey> = {
  polish_failed: "dictation.notice.polishFailed",
  polish_timeout: "dictation.notice.polishTimeout",
  copied: "dictation.notice.copied",
};

export interface Message {
  key: TranslationKey;
  icon: "warning" | "info" | "sparkles";
}

/** The sentence next to the cap: an error, a notice, or what Claude is doing. */
export function messageOf(s: DictationState): Message | null {
  if (s.phase === "error") return { key: ERRORS[s.error ?? "failed"] ?? ERRORS.failed, icon: "warning" };
  const notice = s.notice ? NOTICES[s.notice] : undefined;
  if (notice) return { key: notice, icon: "info" };
  if (s.phase === "polishing") return { key: "dictation.polishing", icon: "sparkles" };
  return null;
}

/** On screen? An idle state is only worth showing while its notice is being read. */
export function isVisible(s: DictationState): boolean {
  return s.phase !== "idle" || (s.notice !== null && s.notice in NOTICES);
}

/** Error and notice leave by themselves; everything else follows the session. */
export function isTimed(s: DictationState): boolean {
  return s.phase === "error" || (s.phase === "idle" && isVisible(s));
}

/** Longest text kept in the DOM, and what stays after a cut. */
const TEXT_MAX = 400;
const TEXT_KEEP = 200;

/** Where the shown text starts. The cut moves rarely and by a lot (never word by word), so the
 *  line does not have to be laid out from a new beginning on every partial. */
export function nextCut(cut: number, text: string): number {
  if (cut > text.length) return nextCut(0, text); // a revised or a new text
  if (text.length - cut <= TEXT_MAX) return cut;
  const at = text.length - TEXT_KEEP;
  const space = text.indexOf(" ", at);
  return space < 0 ? at : space + 1;
}

/** Microphone RMS → 0..1 for the liquid. Follows the room: the floor learns the background noise,
 *  the ceiling the speaker's loudness, so a quiet microphone moves the cap as well as a loud one. */
export class LevelShaper {
  private floor = 0.01;
  private peak = 0.1;

  /** One step of `dt` seconds. */
  step(level: number, dt: number): number {
    const l = Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0;
    const toward = (from: number, to: number, tau: number) => from + (to - from) * (1 - Math.exp(-dt / tau));
    this.floor = toward(this.floor, l, l < this.floor ? 0.15 : 25);
    const rest = Math.max(0.05, this.floor * 2 + 0.03);
    this.peak = l > this.peak ? toward(this.peak, l, 0.06) : toward(this.peak, rest, 5);
    const gate = this.floor * 1.5 + 0.006;
    const span = Math.max(0.03, this.peak - gate);
    return Math.sqrt(Math.min(1, Math.max(0, (l - gate) / span)));
  }
}
