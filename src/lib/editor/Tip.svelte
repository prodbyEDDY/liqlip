<script lang="ts" module>
  /** Until when the next tooltip opens at once: one is (or has just been) on screen. */
  let warmUntil = 0;
  const WARM_MS = 300;
</script>

<script lang="ts">
  // Tooltip of a toolbar button: the name + the key (every editor button has one). Lives inside
  // the button (which is `position: relative`), shows on hover after a short delay and at once on
  // keyboard focus; never takes the pointer. The delay is for the first one only: while tooltips
  // are being read, the next one is there at once, without a delay or an animation. A raised capsule like the HUD; the key is a Kbd.
  // Centred under / over its button, it slides back inside the window when the button sits at an
  // edge (the first tool, the last action; in the overlay — the monitor edge): nothing is cut.
  import { onMount } from "svelte";
  import { keycaps } from "$lib/platform";
  import Kbd from "$lib/components/Kbd.svelte";
  import { TIP_DELAY } from "$lib/motion";
  import { tipShift } from "./ui";

  interface Props {
    label: string;
    /** quieter, after the keys */
    note?: string;
    keys?: string[];
    side?: "below" | "above";
  }
  let { label, note, keys = [], side = "below" }: Props = $props();

  let el: HTMLSpanElement;
  let dx = $state(0);
  let instant = $state(false);

  function fit(): void {
    if (!el) return;
    const r = el.getBoundingClientRect();
    // measured with the current shift applied — take it out first
    dx = tipShift(r.left - dx, r.right - dx, document.documentElement.clientWidth);
  }

  onMount(() => {
    const host = el.parentElement;
    if (!host) return;
    let shownAt = Infinity;
    const enter = (): void => {
      const now = performance.now();
      instant = now < warmUntil;
      shownAt = instant ? now : now + TIP_DELAY;
      fit();
    };
    const leave = (): void => {
      const now = performance.now();
      if (now >= shownAt) warmUntil = now + WARM_MS;
    };
    host.addEventListener("pointerenter", enter);
    host.addEventListener("pointerleave", leave);
    host.addEventListener("focusin", fit);
    return () => {
      host.removeEventListener("pointerenter", enter);
      host.removeEventListener("pointerleave", leave);
      host.removeEventListener("focusin", fit);
    };
  });
</script>

<span class="tip tip--{side}" class:tip--instant={instant} style:--tip-dx={`${dx}px`} aria-hidden="true" bind:this={el}>
  <span class="tip__label">{label}</span>
  {#each keycaps(keys) as k (k)}<Kbd size="sm">{k}</Kbd>{/each}
  {#if note}<span class="tip__note">{note}</span>{/if}
</span>

<style>
  .tip {
    position: absolute;
    left: 50%;
    z-index: 30;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 4px 0 10px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 500;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translate(calc(-50% + var(--tip-dx, 0px)), 0) scale(0.96);
    transform-origin: calc(50% - var(--tip-dx, 0px)) var(--tip-edge); /* grows from its button */
  }
  .tip:not(:has(:global(kbd))) {
    padding-right: 10px;
  }
  .tip__label {
    margin-right: 2px;
  }
  .tip__note {
    padding: 0 6px 0 2px;
    color: var(--color-ink-3);
  }
  .tip--below {
    --tip-edge: 0%;
    top: calc(100% + 8px);
  }
  .tip--above {
    --tip-edge: 100%;
    bottom: calc(100% + 8px);
  }
  /* The transition belongs to the shown state only: a tooltip leaves at once. */
  :global(:hover) > .tip,
  :global(:focus-visible) > .tip {
    opacity: 1;
    transform: translate(calc(-50% + var(--tip-dx, 0px)), 0) scale(1);
    transition:
      opacity var(--dur-pop) var(--ease-out),
      transform var(--dur-pop) var(--ease-out);
  }
  :global(:hover) > .tip {
    transition-delay: var(--tip-delay);
  }
  :global(:hover) > .tip--instant,
  :global(:active) > .tip,
  :global([aria-expanded="true"]) > .tip {
    transition: none;
  }
  :global(:active) > .tip,
  :global([aria-expanded="true"]) > .tip {
    opacity: 0; /* pressed, or its popover is open and would be covered */
  }
</style>
