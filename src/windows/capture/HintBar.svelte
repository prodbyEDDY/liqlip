<script lang="ts">
  // Stage-1 hints with keys (SPEC §9.2). Picking: what a click and a drag do, then F · R · C · Ctrl ·
  // Esc. Drawing an area: the modifiers that work right now. The rarer keys (magnifier, area from
  // the keyboard) are in the cheat sheet in Settings. `side` — the host keeps the bar off the
  // cursor and off the area (`hintSide`); `null` hides it. Never takes the pointer. On a narrow
  // monitor the row wraps onto a second line, centred (W7-R4).
  import Kbd from "$lib/components/Kbd.svelte";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    mode: "pick" | "draw" | "keyboard";
    text: boolean;
    last: boolean;
    /** "capture on release" is on: Ctrl opens the tools instead */
    quick: boolean;
    side: "bottom" | "top" | null;
  }
  let { mode, text, last, quick, side }: Props = $props();

  type Hint = [string, string];
  const ctrl = $derived<Hint[]>(text ? [] : [["Ctrl", t(quick ? "capture.v12.hint.withTools" : "capture.v12.hint.instant")]]);
  const keys = $derived.by((): Hint[] => {
    const esc: Hint = ["Esc", t("common.cancel")];
    if (mode === "draw") {
      return [["Shift", t("capture.v12.hint.square")], ["Alt", t("capture.v12.hint.center")], ["Space", t("capture.v12.hint.move")], ...ctrl, esc];
    }
    if (mode === "keyboard") return [["←↑→↓", t("capture.v12.hint.size")], ["↵", t("capture.v12.hint.take")], esc];
    const color: Hint[] = text ? [] : [["C", t("capture.v12.hint.color")]];
    return [["F", t("capture.hint.screen")], ...(last ? ([["R", t("capture.hint.last")]] as Hint[]) : []), ...color, ...ctrl, esc];
  });
</script>

<div class="hints" class:hints--top={side === "top"} class:hints--hidden={side === null} aria-hidden={side === null}>
  {#if mode === "pick"}<span class="hints__lead">{text ? t("capture.hint.selectText") : t("capture.hint.select")}</span>{/if}
  {#each keys as [k, label] (k)}
    <span class="hint"><Kbd size="sm">{k}</Kbd><span class="hint__label">{label}</span></span>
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
    gap: 6px 14px;
    width: max-content;
    max-width: calc(100vw - 32px);
    min-height: 40px;
    box-sizing: border-box;
    padding: 4px 12px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    transform: translateX(-50%);
    pointer-events: none;
    transition: opacity var(--dur-base) var(--ease-out-soft);
    white-space: nowrap;
  }
  .hints--top {
    top: 24px;
    bottom: auto;
  }
  .hints--hidden {
    opacity: 0;
  }
  .hints__lead {
    padding-left: 4px;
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
