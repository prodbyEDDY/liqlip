<script lang="ts">
  // The words as they are recognised. The capsule never changes its width: words are added to the
  // right, and once the line is full it slides left under a fading edge — what is already read
  // never jumps. Committed words are ink, a guess is lighter.
  import { nextCut } from "./view";

  let { committed, tentative }: { committed: string; tentative: string } = $props();

  let view = $state<HTMLElement | null>(null);
  let line = $state<HTMLElement | null>(null);
  let full = $state(false);
  let cut = 0;

  const shown = $derived.by(() => {
    cut = nextCut(cut, committed + tentative);
    return { sure: committed.slice(cut), guess: tentative.slice(Math.max(0, cut - committed.length)) };
  });

  // The observer reports after layout and before paint, also when a font arrives late.
  $effect(() => {
    if (!view || !line) return;
    const [v, l] = [view, line];
    let start = cut;
    const watch = new ResizeObserver(() => {
      const over = Math.max(0, l.offsetWidth - v.clientWidth);
      full = over > 0;
      // A new beginning changes the offset but nothing on screen: do not animate it.
      l.style.transition = start === cut ? "" : "none";
      start = cut;
      l.style.transform = `translate3d(${-over}px, 0, 0)`;
    });
    watch.observe(l);
    return () => watch.disconnect();
  });
</script>

<div class="view" class:view--full={full} bind:this={view}>
  <span class="line" bind:this={line}>{shown.sure}<span class="guess">{shown.guess}</span></span>
</div>

<style>
  .view {
    width: 100%;
    overflow: hidden;
  }
  .view--full {
    mask-image: linear-gradient(to right, transparent 0, #000 40px);
  }
  .line {
    display: inline-block;
    white-space: pre;
    transition: transform 180ms var(--ease-out-soft);
  }
  .guess {
    color: var(--color-ink-3);
  }
</style>
