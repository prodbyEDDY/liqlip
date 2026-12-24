<script lang="ts">
  // The liquid cap of Liquid Tools (src/lib/overlay/Cap.svelte there): a black squircle that fills
  // with white liquid from the voice. Same states and timing; the surface is two pre-drawn waves
  // sliding against each other instead of a path rebuilt every frame, so a frame only sets
  // transforms. One rAF loop, alive while `active`.
  import { prefersReducedMotion } from "$lib/motion";
  import Mark from "./Mark.svelte";
  import { LevelShaper, type CapState } from "./view";

  interface Props {
    phase: CapState;
    /** Microphone RMS 0..1. */
    level?: number;
    /** The app the text goes to. */
    icon?: string | null;
    /** False = nobody sees it: no loop. */
    active?: boolean;
  }
  let { phase, level = 0, icon = null, active = true }: Props = $props();

  const SIZE = 36;
  /** Height of a wave at full scale; the loop only scales it down. */
  const CREST = 8;
  /** fill — resting height of the liquid (> 1 floods it), react — extra height at full voice,
   *  amp — wave height in px, speed — how fast the surface runs. */
  type Profile = { fill: number; react: number; amp: number; speed: number };
  const PROFILE: Record<CapState, Profile> = {
    idle: { fill: 0.16, react: 0, amp: 1.1, speed: 0.5 },
    listening: { fill: 0.08, react: 0.84, amp: 3.6, speed: 2.3 },
    transcribing: { fill: 1.15, react: 0, amp: 0.7, speed: 0.5 },
    polishing: { fill: 0.5, react: 0, amp: 2.4, speed: 1.2 },
    inserting: { fill: 0.72, react: 0, amp: 1.0, speed: 0.6 },
    error: { fill: 0.32, react: 0, amp: 2.6, speed: 2.5 },
  };
  const WAVES = [
    { period: 38, height: 1, speed: 10 },
    { period: 25, height: 0.7, speed: -8 },
  ];

  /** One wave, a period wider than the cap, filled down to the bottom of its strip. */
  function wavePath(period: number, height: number): string {
    const width = SIZE + period;
    let d = "";
    for (let x = 0; x <= width; x += 1) {
      const y = CREST - Math.sin((x / period) * Math.PI * 2) * CREST * height;
      d += `${x === 0 ? "M" : "L"}${x} ${y.toFixed(2)}`;
    }
    return `${d}L${width} ${CREST * 2}L0 ${CREST * 2}Z`;
  }
  const PATHS = WAVES.map((w) => wavePath(w.period, w.height));

  let strips = $state<(SVGSVGElement | null)[]>([null, null]);
  let body = $state<HTMLElement | null>(null);
  let brokenIcon = $state<string | null>(null);

  function draw(fill: number, amp: number, clock: number): void {
    const surface = SIZE * (1 - fill);
    const scale = Math.min(1, amp / CREST);
    WAVES.forEach((w, i) => {
      const shift = (((clock * w.speed) % w.period) + w.period) % w.period;
      const el = strips[i];
      if (el) el.style.transform = `translate3d(${-shift}px, ${surface - CREST * scale}px, 0) scaleY(${scale})`;
    });
    if (body) body.style.transform = `translate3d(0, ${surface + CREST * scale - 1}px, 0)`;
  }

  const shaper = new LevelShaper();
  const cur: Profile = { ...PROFILE.idle, fill: 0 };
  let smoothLevel = 0;
  let smoothFill = 0;

  // Without motion the surface is flat and only its height speaks.
  $effect(() => {
    if (!active || !prefersReducedMotion()) return;
    const p = PROFILE[phase];
    draw(p.fill + p.react * shaper.step(level, 0.033), 0.2, 0);
  });

  $effect(() => {
    if (!active || prefersReducedMotion()) return;
    // Every summon starts empty.
    Object.assign(cur, PROFILE.idle, { fill: 0 });
    (smoothLevel = 0), (smoothFill = 0);
    let frame = 0;
    let last = 0;
    let clock = 0;
    const loop = (now: number) => {
      const dt = last ? Math.min((now - last) / 1000, 0.05) : 0;
      last = now;
      const want = PROFILE[phase];
      const ease = (tau: number) => 1 - Math.exp(-dt / tau);
      const k = ease(0.16);
      cur.fill += (want.fill - cur.fill) * k;
      cur.react += (want.react - cur.react) * k;
      cur.amp += (want.amp - cur.amp) * k;
      cur.speed += (want.speed - cur.speed) * k;
      // Levels come about 30 times a second: ride over the steps.
      smoothLevel += (level - smoothLevel) * ease(0.045);
      const voice = cur.react > 0.01 ? shaper.step(smoothLevel, dt) : 0;
      const target = Math.min(1.15, cur.fill + cur.react * voice);
      smoothFill += (target - smoothFill) * ease(target > smoothFill ? 0.06 : 0.09);
      clock += dt * cur.speed * (1 + 1.5 * voice);
      draw(smoothFill, cur.amp * (1 + 0.75 * voice), clock);
      frame = requestAnimationFrame(loop);
    };
    frame = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(frame);
  });
</script>

<div class="cap squircle" class:cap--error={phase === "error"} data-state={phase}>
  {#each PATHS as d, i (i)}
    <svg
      class="wave"
      bind:this={strips[i]}
      width={SIZE + WAVES[i].period}
      height={CREST * 2}
      viewBox={`0 0 ${SIZE + WAVES[i].period} ${CREST * 2}`}
      aria-hidden="true"><path {d} /></svg
    >
  {/each}
  <div class="body" bind:this={body}></div>
  {#if phase === "transcribing"}
    <span class="mark"><span class="spin"><Mark size={24} /></span></span>
  {:else if phase === "polishing"}
    <span class="mark"><span class="breathe"><Mark size={24} /></span></span>
  {:else if icon && icon !== brokenIcon}
    <img class="app" src={icon} alt="" onerror={() => (brokenIcon = icon)} />
  {:else}
    <span class="mark"><Mark size={24} /></span>
  {/if}
</div>

<style>
  /* Dark capsule, white liquid in both themes: the cap is an object, not a surface.
     `isolation` keeps the mark's difference blend inside it. */
  .cap {
    position: relative;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 14px;
    background: var(--color-black);
    overflow: hidden;
    isolation: isolate;
    /* Ends 11 px below the cap: inside the 12 px gap to the window edge. */
    box-shadow: 0 3px 8px rgb(0 0 0 / 0.24);
  }
  /* Black on a black screen would leave only the liquid. */
  :global([data-theme="dark"]) .cap {
    background: var(--color-raised);
  }
  .wave,
  .body {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    transform: translate3d(0, 40px, 0);
    will-change: transform;
  }
  .wave {
    fill: var(--color-white);
  }
  .body {
    width: 100%;
    height: 48px;
    background: var(--color-white);
  }
  .mark {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    line-height: 0;
    color: var(--color-white);
    mix-blend-mode: difference;
  }
  .app {
    position: absolute;
    inset: 9px;
    width: 18px;
    height: 18px;
    object-fit: contain;
  }
  .spin {
    display: flex;
    animation: spin 1.5s var(--ease-in-out) infinite;
  }
  .breathe {
    display: flex;
    animation: breathe 1.6s var(--ease-in-out) infinite;
  }
  .cap--error {
    animation: shake 420ms var(--ease-out-soft);
  }
  /* One turn, then a short rest. */
  @keyframes spin {
    62%,
    100% {
      transform: rotate(360deg);
    }
  }
  @keyframes breathe {
    50% {
      transform: scale(0.8);
    }
  }
  @keyframes shake {
    20% {
      transform: translateX(-5px);
    }
    45% {
      transform: translateX(4px);
    }
    70% {
      transform: translateX(-2px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cap--error,
    .spin,
    .breathe {
      animation: none;
    }
  }
</style>
