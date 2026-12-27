// What the dictation overlay shows (pure, tested in tests/dictationOverlay.test.mjs).
// The motion is in stage.ts, the view in src/windows/dictation/Dictation.svelte (docs/dictation.md §6).
import type { TranslationKey } from "$lib/i18n/en";
import type { DictationErrorCode, DictationState } from "$lib/ipc/types";

/** Exit without a check mark; Rust hides the window at 360 ms (`dictation/overlay.rs::EXIT`). */
export const EXIT_MS = 160;
/** An open card folds back as it leaves. */
export const CARD_EXIT_MS = 240;
/** From "inserted" to an empty window, the check mark included (`EXIT_DONE` there). */
export const DONE_MS = 1345;
/** An error or a notice stays this long (`READ` there). */
export const READ_MS = 2600;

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
  no_selection: "dictation.error.noSelection",
  too_long: "dictation.error.tooLong",
  bad_key: "dictation.error.badKey",
  edit_failed: "dictation.error.editFailed",
  edit_unclear: "dictation.error.editUnclear",
} as const satisfies Record<DictationErrorCode, TranslationKey>;

const NOTICES: Record<string, TranslationKey> = {
  polish_failed: "dictation.notice.polishFailed",
  polish_timeout: "dictation.notice.polishTimeout",
  copied: "dictation.notice.copied",
};

export interface Message {
  key: TranslationKey;
  icon: "warning" | "info";
}

/** The sentence in the capsule: an error or a notice. */
export function messageOf(s: DictationState): Message | null {
  if (s.phase === "error") return { key: ERRORS[s.error ?? "failed"] ?? ERRORS.failed, icon: "warning" };
  const notice = s.notice ? NOTICES[s.notice] : undefined;
  if (notice) return { key: notice, icon: "info" };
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

/** Microphone RMS → 0..1 for the liquid. Follows the room: the floor learns the background noise,
 *  the ceiling the speaker's loudness, so a quiet microphone moves the liquid as well as a loud one. */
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
