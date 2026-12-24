<script lang="ts">
  // Stage-2 frame chrome (ARCHITECTURE §18.7): corner brackets and side bars OUTSIDE the frame
  // edge (so drawing inside never grabs one — LT defects A/B) and the size chip above it, which
  // also moves the frame. The move band itself is the shade around the frame (`Shade.svelte`, `hitFrame`).
  // A chip that had to move INSIDE the frame (no room above, or the panel is there) is only a
  // readout (W7-R4): it lets the pointer through to the editor — a drawing tool always draws
  // (SPEC §9.0.2), a press on the chip must not move the frame instead — and fades while any
  // gesture runs, so it never hides what is being drawn.
  import type { Rect } from "$lib/ipc/types";
  import { t } from "$lib/i18n/index.svelte";
  import { BAR_WIDTH, HANDLE_CURSOR, handlePath, handleZones, type Handle, type Size } from "./geometry";
  import { placeChip } from "./dock";

  interface Props {
    /** the frame, view px */
    frame: Rect;
    view: Size;
    /** "W × H" (frame px), `null` — sizes are off in Settings */
    size: string | null;
    /** the docked panel (view px) — the chip keeps off it */
    avoid: Rect | null;
    busy: boolean;
    /** a gesture (the host's or the editor's) is running */
    gesture: boolean;
    onhandle: (h: Handle, e: PointerEvent) => void;
    onchip: (e: PointerEvent) => void;
  }
  let { frame, view, size, avoid, busy, gesture, onhandle, onchip }: Props = $props();

  let chipW = $state(0);
  let chipH = $state(0);
  const zones = $derived(handleZones(frame, view));
  const brackets = $derived(handlePath(frame, view));
  const chip = $derived(placeChip(frame, { w: chipW, h: chipH }, view, avoid));
</script>

<svg class="brackets" width={view.w} height={view.h} viewBox="0 0 {view.w} {view.h}" fill="none" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path class="brackets__edge" d={brackets} stroke-width={BAR_WIDTH + 2} />
  <path class="brackets__line" d={brackets} stroke-width={BAR_WIDTH} />
</svg>
{#each zones as z, i (i)}
  <div
    class="handle"
    style="left:{z.box.x}px; top:{z.box.y}px; width:{z.box.w}px; height:{z.box.h}px; cursor:{busy ? 'wait' : HANDLE_CURSOR[z.handle]}"
    onpointerdown={(e) => onhandle(z.handle, e)}
    aria-hidden="true"
  ></div>
{/each}
{#if size}
  <div
    class="chip"
    class:chip--measuring={!chipW}
    class:chip--inside={chip.inside}
    class:chip--ghost={chip.inside && gesture}
    style="left:{chip.x}px; top:{chip.y}px; cursor:{busy ? 'wait' : 'move'}"
    title={chip.inside ? undefined : `${t("capture.frame.move")} · ${t("capture.frame.keys")}`}
    bind:clientWidth={chipW}
    bind:clientHeight={chipH}
    onpointerdown={(e) => !chip.inside && onchip(e)}
    aria-hidden="true"
  >
    {size}
  </div>
{/if}

<style>
  /* white with a dark edge: a marker on the user's own picture, readable on any of it */
  .brackets {
    position: fixed;
    inset: 0;
    z-index: 4;
    pointer-events: none;
  }
  .brackets__edge {
    stroke: color-mix(in srgb, var(--color-black) 45%, transparent);
  }
  .brackets__line {
    stroke: var(--color-white);
  }
  .handle {
    position: fixed;
    z-index: 4;
    touch-action: none;
  }
  .chip {
    position: fixed;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    height: var(--h-sm);
    padding: 0 10px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 500;
    white-space: nowrap;
    touch-action: none;
    user-select: none;
    transition: opacity var(--dur-press) ease;
  }
  .chip:hover {
    background: color-mix(in srgb, var(--color-ink) 6.5%, var(--color-raised));
  }
  .chip--inside {
    pointer-events: none;
  }
  .chip--ghost {
    opacity: 0.25;
  }
  .chip--measuring {
    visibility: hidden;
  }
</style>
