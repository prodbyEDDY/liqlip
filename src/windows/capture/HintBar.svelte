<script lang="ts">
  // Stage-1 hints with keys (SPEC §9.2). Picking: one sentence — what a click and a drag do — and
  // the keys a newcomer needs (the whole screen, the last area, a way out). The rest shows up where
  // it matters: C beside the colour in the magnifier, the modifiers while an area is being drawn,
  // everything in the cheat sheet in Settings. `side` — the host keeps the bar off the cursor and
  // off the area (`hintSide`); `null` hides it. Never takes the pointer. On a narrow monitor the
  // row wraps onto a second line, centred (W7-R4).
  import Kbd from "$lib/components/Kbd.svelte";
  import { keycap } from "$lib/platform";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    mode: "pick" | "draw" | "keyboard";
    text: boolean;
    /** choosing what to record: `area` — only a drag does something */
    video: "window" | "area" | null;
    /** the bar of the modes is at the top: keep under it */
    low: boolean;
    last: boolean;
    /** "capture on release" is on: Ctrl opens the tools instead */
    quick: boolean;
    side: "bottom" | "top" | null;
  }
  let { mode, text, video, low, last, quick, side }: Props = $props();

  type Hint = [string, string];
  const ctrl = $derived<Hint[]>(text || video ? [] : [["Ctrl", t(quick ? "capture.v12.hint.withTools" : "capture.v12.hint.instant")]]);
  const keys = $derived.by((): Hint[] => {
    const esc: Hint = ["Esc", t("common.cancel")];
    if (mode === "draw") {
      return [["Shift", t("capture.v12.hint.square")], ["Alt", t("capture.v12.hint.center")], ["Space", t("capture.v12.hint.move")], ...ctrl, esc];
    }
    if (mode === "keyboard") return [["←↑→↓", t("capture.v12.hint.size")], ["↵", t("capture.v12.hint.take")], esc];
    return [["F", t("capture.hint.screen")], ...(last ? ([["R", t("capture.hint.last")]] as Hint[]) : []), ...(quick ? ctrl : []), esc];
  });
</script>

<div class="hints" class:hints--top={side === "top"} class:hints--low={low} class:hints--hidden={side === null} aria-hidden={side === null}>
  {#if mode === "pick"}<span class="hints__lead">{t(text ? "capture.hint.selectText" : video === "area" ? "capture.video.hint.area" : "capture.hint.select")}</span>{/if}
  {#each keys as [k, label] (k)}
    <span class="hint"><Kbd size="sm">{keycap(k)}</Kbd><span class="hint__label">{label}</span></span>
  {/each}
</div>

<style>
  .hints {
    position: fixed;
    z-index: 6;
    left: 50%;
    bottom: 24px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 6px 16px;
    width: max-content;
    max-width: calc(100vw - 32px);
    min-height: 44px;
    box-sizing: border-box;
    padding: 4px 14px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    transform: translateX(-50%);
    pointer-events: none;
    transition: opacity var(--dur-press) ease;
    white-space: nowrap;
  }
  .hints--top {
    top: 24px;
    bottom: auto;
  }
  .hints--top.hints--low {
    top: 80px;
  }
  .hints--hidden {
    opacity: 0;
  }
  .hints__lead {
    padding: 0 4px;
    font-size: var(--text-row);
    font-weight: 600;
  }
  .hint {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--color-ink-2);
  }
  .hint:last-child {
    padding-right: 4px;
  }
</style>
