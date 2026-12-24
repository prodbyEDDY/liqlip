<script lang="ts">
  // The one bar of the screenshot experience (SPEC §9.3): the capture overlay docks it to the
  // frame, the editor window has it on top — the same buttons in the same places, so what is
  // learned in one works in the other. One raised surface (r24 / pad 8, 32 px controls), no cards
  // inside it, two rows:
  //
  //   tools · undo / redo                          Copy · Save · Done ↵
  //   properties of the tool                 the rare actions as icons
  //
  // What finishes the shot is a word; what is rare is an icon with its name in the hint. The bar
  // keeps its size whatever tool is chosen: nothing in it moves under the pointer. Hints open away
  // from the bar (the first row up, the second down), never over its other row. On a window
  // narrower than the first row the actions take a row of their own.
  // Buttons never keep the focus after a click, so Enter / Space go to the drawing, not back to
  // the last button (LT defect П-25); keyboard focus works.
  import type { Snippet } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import PropsBar from "./PropsBar.svelte";
  import Tip from "./Tip.svelte";
  import Toolbar from "./Toolbar.svelte";
  import type { EditorState } from "./state.svelte";
  import type { BarAction, TipSide } from "./ui";

  interface Props {
    /** `null` — nothing to draw on (the frame's picture failed to load): actions only */
    state: EditorState | null;
    /** words, left to right; the last one is primary */
    main: readonly BarAction[];
    /** icons */
    more: readonly BarAction[];
    onaction: (id: string) => void;
    /** where the hints of the first / second row open */
    tips?: [TipSide, TipSide];
    /** tools and properties wait (no picture yet) */
    idle?: boolean;
    /** after the icons: the window's zoom */
    extra?: Snippet;
  }
  let { state: st, main, more, onaction, tips = ["below", "below"], idle = false, extra }: Props = $props();

  let vw = $state(0);
  /** Two rows need this much window: the first — tools and words (~800 px), with the window's zoom
   *  the second — properties, icons and zoom (~830 px); plus the margins. */
  const narrow = $derived(vw > 0 && vw < (extra ? 868 : 840));

  const keep = (e: MouseEvent) => e.preventDefault();
  const aria = (a: BarAction) => a.label + (a.keys ? ` (${a.keys.join("+")})` : "");
</script>

<svelte:window bind:innerWidth={vw} />

<div class="eb" class:eb--narrow={narrow}>
  <div class="eb__row">
    {#if st}<div class="eb__tools" class:is-idle={idle} inert={idle}><Toolbar state={st} tips={tips[0]} /></div>{/if}
    <div class="eb__main" role="group" aria-label={t("editor.actions")}>
      {#each main as a, i (a.id)}
        {@const primary = i === main.length - 1}
        <span class="eb__anchor">
          <Button variant={primary ? "primary" : "secondary"} size="sm" loading={a.busy} disabled={a.disabled} aria-label={aria(a)} onmousedown={keep} onclick={() => onaction(a.id)}>
            {a.label}{#if primary}<span class="eb__key" aria-hidden="true">↵</span>{/if}
          </Button>
          <Tip label={a.hint ?? a.label} keys={a.keys} side={tips[0]} />
        </span>
      {/each}
    </div>
  </div>
  <div class="eb__row">
    {#if st}<div class="eb__props" class:is-idle={idle} inert={idle}><PropsBar state={st} tips={tips[1]} /></div>{/if}
    <div class="eb__more" role="group" aria-label={t("editor.actions.more")}>
      {#each more as a (a.id)}
        <!-- `off` is aria-disabled, not disabled: its hint still says why -->
        <button type="button" class="eb__icon" aria-label={aria(a)} disabled={a.disabled} aria-disabled={a.off || undefined} aria-busy={a.busy || undefined} onmousedown={keep} onclick={() => !a.off && onaction(a.id)}>
          <span class:spin={a.busy}><Ico name={a.busy ? "loaderCircle" : a.icon!} size={18} /></span>
          <Tip label={a.hint ?? a.label} keys={a.keys} side={tips[1]} />
        </button>
      {/each}
      {@render extra?.()}
    </div>
  </div>
</div>

<style>
  .eb,
  .eb__row,
  .eb__main,
  .eb__more {
    display: flex;
    align-items: center;
  }
  .eb {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }
  /* each row lays itself out: the second changes with the tool, the first (the wider) holds the
     bar's size */
  .eb__row {
    justify-content: space-between;
    gap: 20px;
    min-height: var(--h-md);
  }
  .eb__main {
    gap: 4px;
  }
  .eb__more {
    gap: 2px;
  }
  .eb__main,
  .eb__more {
    flex: none;
    margin-left: auto;
  }
  .eb__props {
    min-width: 0;
  }
  .eb__tools,
  .eb__props {
    transition: opacity var(--dur-press) ease;
  }
  .is-idle {
    opacity: 0.45;
  }
  .eb:not(.eb--narrow) {
    min-width: 720px; /* the widest properties row (rectangle): shorter words must not make the bar breathe */
  }
  /* the actions get a row of their own */
  .eb--narrow {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: center;
  }
  .eb--narrow .eb__row {
    display: contents;
  }
  .eb--narrow .eb__tools {
    grid-area: 1 / 1 / 2 / 3;
  }
  .eb--narrow .eb__props {
    grid-area: 2 / 1 / 3 / 3;
  }
  .eb--narrow .eb__more {
    grid-area: 3 / 1;
    margin-left: 0;
  }
  .eb--narrow .eb__main {
    grid-area: 3 / 2;
    justify-self: end;
  }
  .eb__anchor {
    position: relative; /* anchors its Tip */
    display: inline-flex;
  }
  .eb__key {
    margin-left: 7px;
    font-family: var(--font-mono);
    font-weight: 500;
    opacity: 0.6;
  }
  .eb__icon {
    position: relative; /* anchors its Tip */
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: var(--h-md);
    height: var(--h-md);
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    transition: var(--tr-control);
  }
  .eb__icon:hover:not(:disabled, [aria-disabled="true"]) {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .eb__icon:active:not(:disabled, [aria-disabled="true"]) {
    background: var(--color-hover);
    --press: 0.95;
  }
  .eb__icon:disabled,
  .eb__icon[aria-disabled="true"] {
    opacity: 0.45;
  }
  .eb__icon > span:first-child {
    display: inline-flex;
  }
</style>
