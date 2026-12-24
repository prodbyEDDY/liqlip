<script lang="ts">
  // The exact size of the frame (SPEC §9.2): width × height in pixels and the usual proportions,
  // opened by a click on the size chip. What is typed applies at once — the frame shows it; Enter
  // or Esc closes. ↑ / ↓ in a field — 1 px, with Shift — 10. An empty or impossible number changes
  // nothing and goes back to the real one when the field is left.
  import { onMount } from "svelte";
  import type { Rect } from "$lib/ipc/types";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { placeSizer } from "./dock";
  import { hasRatio, ratioTo, sizeTo, type Size } from "./geometry";

  interface Props {
    /** the frame, frame px, and the monitor it lives on */
    rect: Rect;
    bounds: Size;
    /** the chip it opens from, view px */
    chip: Rect;
    view: Size;
    onsize: (r: Rect) => void;
    onclose: () => void;
  }
  let { rect, bounds, chip, view, onsize, onclose }: Props = $props();

  type Side = "w" | "h";
  const FIELDS: readonly { side: Side; label: TranslationKey }[] = [
    { side: "w", label: "capture.v13.size.width" },
    { side: "h", label: "capture.v13.size.height" },
  ];
  const RATIOS: readonly [string, number][] = [
    ["1:1", 1],
    ["4:3", 4 / 3],
    ["16:9", 16 / 9],
    ["9:16", 9 / 16],
  ];

  let w = $state(0);
  let h = $state(0);
  let first = $state<HTMLInputElement[]>([]);
  /** the field being typed in keeps what was typed ("12" on the way to "1280") */
  let typed = $state<{ side: Side; text: string } | null>(null);
  const pos = $derived(placeSizer(chip, { w, h }, view));

  onMount(() => first[0]?.select());

  function type(side: Side, text: string): void {
    typed = { side, text };
    const n = Number(text);
    if (/^\d+$/.test(text) && n >= 1) onsize(sizeTo(rect, { [side]: n }, bounds));
  }

  function onkeydown(side: Side, e: KeyboardEvent): void {
    if (e.code === "Enter" || e.code === "NumpadEnter") {
      e.preventDefault();
      e.stopPropagation(); // not "Done" of the shot
      onclose();
    } else if (e.code === "ArrowUp" || e.code === "ArrowDown") {
      e.preventDefault();
      typed = null;
      onsize(sizeTo(rect, { [side]: Math.max(1, rect[side] + (e.code === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1)) }, bounds));
    }
  }
</script>

<div
  class="sizer squircle"
  class:sizer--measuring={!w}
  style="left:{pos.x}px; top:{pos.y}px"
  role="dialog"
  aria-label={t("capture.v13.size.title")}
  bind:clientWidth={w}
  bind:clientHeight={h}
>
  <div class="sizer__row">
    {#each FIELDS as f, i (f.side)}
      {#if i}<span class="sizer__x" aria-hidden="true">×</span>{/if}
      <input
        bind:this={first[i]}
        class="sizer__field"
        type="text"
        inputmode="numeric"
        maxlength="5"
        autocomplete="off"
        spellcheck="false"
        aria-label={t(f.label)}
        value={typed?.side === f.side ? typed.text : String(rect[f.side])}
        oninput={(e) => type(f.side, e.currentTarget.value.trim())}
        onfocus={(e) => e.currentTarget.select()}
        onblur={() => (typed = null)}
        onkeydown={(e) => onkeydown(f.side, e)}
      />
    {/each}
  </div>
  <div class="sizer__row" role="group" aria-label={t("capture.v13.size.ratio")}>
    {#each RATIOS as [name, ratio] (name)}
      {@const on = hasRatio(rect, ratio)}
      <button type="button" class="sizer__ratio" class:is-on={on} aria-pressed={on} onmousedown={(e) => e.preventDefault()} onclick={() => ((typed = null), onsize(ratioTo(rect, ratio, bounds)))}>{name}</button>
    {/each}
  </div>
</div>

<style>
  /* popover pair: r24 / pad 8 → 32 px capsules concentric in the corners (design-system §3.2) */
  .sizer {
    position: fixed;
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--pad-popover);
    border-radius: var(--r-popover);
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    transition:
      opacity var(--dur-pop) var(--ease-out),
      transform var(--dur-pop) var(--ease-out);
  }
  .sizer--measuring {
    opacity: 0;
    transform: translateY(4px) scale(0.97);
  }
  .sizer__row {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .sizer__x {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
  }
  .sizer__field {
    flex: 1 1 0;
    width: 0;
    min-width: 0;
    height: var(--h-md);
    padding: 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: center;
    user-select: text;
  }
  .sizer__field:hover {
    background: var(--color-hover);
  }
  .sizer__field:focus {
    outline: var(--focus-ring);
    outline-offset: -2px;
  }
  .sizer__ratio {
    height: var(--h-md);
    padding: 0 11px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
    transition: var(--tr-control);
  }
  .sizer__ratio:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .sizer__ratio:active {
    background: var(--color-hover);
    --press: 0.95;
  }
  .sizer__ratio.is-on {
    background: var(--color-selected);
    color: var(--color-ink);
  }
</style>
