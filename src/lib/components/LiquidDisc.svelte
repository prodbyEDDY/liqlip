<script lang="ts">
  // The liquid of the dictation capsule (`lib/overlay/liquid.ts`) on its own: the same drawing in a
  // disc of any size. It moves only while its window is in front; `voice` lets it rise and splash
  // as if somebody spoke.
  import { untrack } from "svelte";
  import { Liquid } from "$lib/overlay/liquid";
  import { prefersReducedMotion } from "$lib/motion";

  interface Props {
    size?: number;
    voice?: boolean;
    /** 0 empty … 1 as full as it is at rest: something that is on its way. */
    poured?: number;
    /** `false` — hold still (its window is hidden). */
    live?: boolean;
  }
  let { size = 28, voice = false, poured = 1, live = true }: Props = $props();

  let canvas = $state<HTMLCanvasElement>();
  let front = $state(typeof document === "undefined" || document.hasFocus());

  /** Speech without a microphone: syllables, and a breath between phrases. */
  const speech = (s: number) => Math.max(0, Math.sin(s * 9.1) * Math.sin(s * 5.3 + 1)) * (Math.sin(s * 1.3) > -0.55 ? 0.11 : 0.004);

  $effect(() => {
    if (!canvas) return;
    const still = prefersReducedMotion();
    const liquid = new Liquid(canvas, still, size / 28);
    liquid.draw(0, 0, untrack(() => poured), 0, 0, 1);
    if (still || !live || !front) return;
    let last = performance.now();
    const step = (now: number) => {
      liquid.draw(Math.min(0.05, (now - last) / 1000), voice ? speech(now / 1000) : 0, poured, 0, 0, 1);
      last = now;
      frame = requestAnimationFrame(step);
    };
    let frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  });
</script>

<svelte:window onfocus={() => (front = true)} onblur={() => (front = false)} />

<span class="disc" style:--size="{size}px" aria-hidden="true"><canvas bind:this={canvas}></canvas></span>

<style>
  .disc {
    display: block;
    flex: none;
    width: var(--size);
    height: var(--size);
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in srgb, var(--color-on-cap) 13%, transparent);
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
