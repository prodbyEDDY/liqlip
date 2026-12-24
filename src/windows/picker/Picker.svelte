<script lang="ts">
  // Thin root of the shelf: the stage (window minus the transparent BLEED margin that holds
  // the shadow), the panel and its parts. State lives in `*.svelte.ts` (shelf, feed,
  // selection, keyboard, overlays); see docs/picker.md.
  import { onMount } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { refuseDrop } from "$lib/dropGuard";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { isTauri } from "$lib/ipc/runtime";
  import SearchBar from "./SearchBar.svelte";
  import Pills from "./Pills.svelte";
  import Grid from "./Grid.svelte";
  import Footer from "./Footer.svelte";
  import ToastDock from "./ToastDock.svelte";
  import DragGhost from "./DragGhost.svelte";
  import OverlayHost from "./overlays/OverlayHost.svelte";
  import { registerDefaultLayers } from "./overlays/defaults";
  import { shelf } from "./shelf.svelte";
  import { keyboard } from "./keyboard.svelte";
  import { drag } from "./drag.svelte";
  import { clockTime } from "./format";

  registerDefaultLayers();

  let panel = $state<HTMLElement | null>(null);
  $effect(() => {
    shelf.panelEl = panel;
    drag.panel = panel;
  });

  onMount(() => {
    // Browser preview only: a neutral backdrop so the panel's shadow reads like on a desktop.
    // (picker.html paints the body transparent inline for the real, transparent window.)
    if (!isTauri()) document.body.style.background = "var(--color-page)";
    let stop: (() => void) | undefined;
    let disposed = false;
    void shelf.start().then((s) => {
      if (disposed) s();
      else stop = s;
    });
    return () => {
      disposed = true;
      stop?.();
      drag.cancel();
    };
  });

  // Close mid-drag (Esc, focus loss) must not leave the gesture armed.
  $effect(() => {
    if (!shelf.open) {
      drag.cancel();
      keyboard.release();
    }
  });

  // Which hand is on the shelf: a real pointer move (not the synthetic one a browser sends when
  // content appears under a resting cursor) turns hover and the mouse hints on, a key turns them off.
  let last: { x: number; y: number } | null = null;
  $effect(() => {
    if (!shelf.open) last = null;
  });
  function onPointerMove(e: PointerEvent) {
    if (last && Math.abs(e.screenX - last.x) + Math.abs(e.screenY - last.y) > 2) shelf.pointing = true;
    last ??= { x: e.screenX, y: e.screenY };
    if (shelf.pointing) last = { x: e.screenX, y: e.screenY };
  }
  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Control" && e.key !== "Shift" && e.key !== "Alt") shelf.pointing = false;
    keyboard.onKeydown(e);
  }

  // Cards, folders and the snippets have menus of their own. Everywhere else the browser's ("Back",
  // "Refresh", "Print") would show through; a text field keeps its Cut / Copy / Paste.
  function onContextMenu(e: MouseEvent) {
    if (!(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) e.preventDefault();
  }

  const pausedText = $derived.by(() => {
    const until = shelf.capture.pausedUntil;
    if (until === null) return "";
    return until === -1 ? t("picker.paused.title") : t("picker.paused.until", { time: clockTime(until, getLocale()) });
  });
</script>

<!-- nothing drops on the shelf: a card dragged out and released back over it is a cancelled drag (W7-R4) -->
<svelte:window
  onkeydown={onKeydown}
  onpointermove={onPointerMove}
  onkeyup={keyboard.onKeyup}
  onblur={keyboard.release}
  oncontextmenu={onContextMenu}
  ondragenter={refuseDrop}
  ondragover={refuseDrop}
  ondrop={refuseDrop}
/>

<!-- Closed (and before the first `picker:open`): nothing is rendered — the armed hover window
     is visible, transparent and click-through, so any pixel would show at the screen edge. -->
{#if shelf.rendered}
<div class="stage" class:stage--open={shelf.shown} class:stage--slide={shelf.mode === "hover"} data-edge={shelf.layout.position} style="--bleed:{shelf.layout.bleed}px">
  <section
    bind:this={panel}
    class="panel squircle"
    class:panel--strip={shelf.horizontal}
    style="width:{shelf.layout.width}px;height:{shelf.layout.height}px"
    aria-label={t("picker.panel.label")}
    aria-hidden={!shelf.open}
    inert={!shelf.open}
  >
    <SearchBar />
    {#if shelf.paused}
      <div class="banner reveal" role="status">
        <span class="banner__icon"><Ico name="pause" size={14} /></span>
        <span class="banner__text" title={pausedText}>{pausedText}</span>
        <button type="button" class="banner__btn" onmousedown={(e) => e.preventDefault()} onclick={() => void shelf.resume()}>
          <Ico name="play" size={12} />{t("picker.paused.resume")}
        </button>
      </div>
    {/if}
    {#if !shelf.untouched}<Pills />{/if}
    <Grid />
    {#if shelf.settings?.picker.hints ?? true}
      <Footer />
    {/if}
    <ToastDock />
    <OverlayHost />
  </section>

  <!-- The ghost lives at the stage level (outside the panel): the panel's transform would
       clip it and shift it off the cursor. -->
  {#if drag.active}
    <DragGhost />
  {/if}
</div>
{/if}

<style>
  :global(html),
  :global(body) {
    background: transparent;
  }
  :global(#app) {
    height: 100%;
  }

  /* The window is the panel + a transparent BLEED margin on the non-docked sides (all four
     for the centre) so the shadow renders inside the window. In a browser tab the viewport
     is larger: the panel keeps its size from `picker:layout` and docks to the same edge. */
  .stage {
    position: fixed;
    inset: 0;
    display: flex;
    background: transparent;
  }
  .stage[data-edge="left"] {
    align-items: center;
    justify-content: flex-start;
    padding: var(--bleed) var(--bleed) var(--bleed) 0;
  }
  .stage[data-edge="right"] {
    align-items: center;
    justify-content: flex-end;
    padding: var(--bleed) 0 var(--bleed) var(--bleed);
  }
  .stage[data-edge="top"] {
    align-items: flex-start;
    justify-content: center;
    padding: 0 var(--bleed) var(--bleed) var(--bleed);
  }
  .stage[data-edge="bottom"] {
    align-items: flex-end;
    justify-content: center;
    padding: var(--bleed) var(--bleed) 0 var(--bleed);
  }
  .stage[data-edge="center"] {
    align-items: center;
    justify-content: center;
    padding: var(--bleed);
  }

  /* Panel: one geometry for every position — radius --r-panel (28), padding --pad-panel (12)
     on all sides, so whatever sits in its corners (the settings circle, the hint-row
     capsules, a sheet) is concentric. No overflow clipping: rings, lifts and shadows of the
     content are never cut; scroll areas clip themselves. */
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    max-width: 100%;
    max-height: 100%;
    padding: var(--pad-panel);
    border-radius: var(--r-panel);
    background: var(--color-paper);
    box-shadow: var(--shadow-summoned);
    opacity: 0;
    pointer-events: none;
  }
  /* Summoned by the hotkey (hundreds of times a day) the shelf is simply there, and simply gone:
     no transition. Opened by the pointer at the screen edge it slides out of that edge, so the
     edge explains itself; it leaves faster (`--dur-exit`; HIDE_GRACE in picker/mod.rs and
     RELEASE_MS in shelf.svelte.ts wait for it). */
  .stage--open .panel {
    opacity: 1;
    pointer-events: auto;
  }
  .stage--slide .panel {
    transition:
      transform var(--dur-exit) var(--ease-out),
      opacity var(--dur-exit) var(--ease-out);
  }
  .stage--slide.stage--open .panel {
    transition:
      transform var(--dur-notice) var(--ease-drawer),
      opacity var(--dur-press) var(--ease-out);
  }
  .stage--slide[data-edge="left"]:not(.stage--open) .panel {
    transform: translateX(calc(-100% - 4px));
  }
  .stage--slide[data-edge="right"]:not(.stage--open) .panel {
    transform: translateX(calc(100% + 4px));
  }
  .stage--slide[data-edge="top"]:not(.stage--open) .panel {
    transform: translateY(calc(-100% - 4px));
  }
  .stage--slide[data-edge="bottom"]:not(.stage--open) .panel {
    transform: translateY(calc(100% + 4px));
  }

  /* "Recording is paused · Resume" under the search (SPEC §2.4.4, §3.13): a 32 px capsule
     with a 24 px capsule button inset 4 px (concentric). */
  .banner {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 8px;
    height: var(--h-md);
    margin-top: 8px;
    padding: 0 4px 0 12px;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
  }
  .banner__icon {
    display: inline-flex;
    flex: 0 0 auto;
  }
  .banner__text {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--color-ink);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .banner__btn {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 5px;
    height: var(--h-sm);
    padding: 0 10px 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    transition: var(--tr-control);
  }
  .banner__btn:hover {
    background: var(--color-ink-hover);
  }
  .banner__btn:active {
    background: var(--color-ink-active);
  }
</style>
