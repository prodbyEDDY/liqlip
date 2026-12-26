<script lang="ts">
  // The head of a page: the live card of the page, grown. When the page is opened from its card,
  // the card itself becomes the head — it flies from its place (not from the keyboard, not under
  // reduced motion).
  import { onMount } from "svelte";
  import { duration, motionDuration } from "$lib/motion";
  import { nav } from "../nav.svelte";
  import type { SectionKey } from "../sections";
  import Mini from "./Mini.svelte";

  let { of }: { of: SectionKey } = $props();
  let hero = $state<HTMLElement>();

  onMount(() => {
    const from = nav.grow;
    nav.grow = null;
    const time = motionDuration(duration.flow);
    if (!hero || !from || !time) return;
    const to = hero.getBoundingClientRect();
    hero.animate(
      [
        { left: `${from.x - to.x}px`, top: `${from.y - to.y}px`, width: `${from.width}px`, height: `${from.height}px` },
        { left: "0px", top: "0px", width: `${to.width}px`, height: `${to.height}px` },
      ],
      { duration: time, easing: "cubic-bezier(0.23, 1, 0.32, 1)" },
    );
  });
</script>

<div class="slot"><div class="hero squircle" class:hero--cap={of === "dictation"} bind:this={hero}><Mini {of} hero /></div></div>

<style>
  .slot {
    position: relative;
    z-index: 1;
    height: 168px;
    margin-bottom: var(--gap-float);
  }
  .hero {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .hero--cap {
    background: var(--color-cap);
    color: var(--color-on-cap);
  }
  @media (max-height: 619px) {
    .slot {
      height: 128px;
    }
  }
</style>
