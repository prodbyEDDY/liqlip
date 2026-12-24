<script lang="ts">
  // The microphone as a strip of capsules: the last ~1.5 s of level, newest on the right. Bars
  // are moved straight in the DOM, so 30 events a second re-render nothing.
  import { t } from "$lib/i18n/index.svelte";
  import { onDictationLevel } from "$lib/ipc/events";

  interface Props {
    on: boolean;
    bars?: number;
    /** Nothing but silence for 4 s (false = sound came back). */
    onSilence?: (silent: boolean) => void;
  }
  let { on, bars = 32, onSilence }: Props = $props();
  let el = $state<HTMLElement>();

  const QUIET = 0.012;
  const REST = 0.16;

  $effect(() => {
    if (!on || !el) return;
    const nodes = [...el.children] as HTMLElement[];
    const values = nodes.map(() => REST);
    let heard = performance.now();
    let silent = false;
    let last = 0;
    const off = onDictationLevel(({ level }) => {
      const now = performance.now();
      if (level > QUIET) heard = now;
      if (now - heard > 4000 !== silent) {
        silent = !silent;
        onSilence?.(silent);
      }
      if (now - last < 45) return;
      last = now;
      // The ear is not linear: the root makes quiet speech visible.
      values.shift();
      values.push(Math.min(1, Math.max(REST, Math.sqrt(level) * 1.7)));
      nodes.forEach((n, i) => (n.style.transform = `scaleY(${values[i]})`));
    });
    return () => {
      void off.then((f) => f());
      for (const n of nodes) n.style.transform = "";
      if (silent) onSilence?.(false);
    };
  });
</script>

<div class="meter" class:meter--on={on} bind:this={el} role="img" aria-label={t(on ? "settings.dict.level.on" : "settings.dict.level.off")}>
  {#each { length: bars } as _, i (i)}<i></i>{/each}
</div>

<style>
  .meter {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    justify-content: flex-end;
    gap: 3px;
    min-width: 0;
    height: 24px;
    overflow: hidden;
  }
  .meter i {
    flex: 0 0 auto;
    width: 3px;
    height: 100%;
    border-radius: 999px;
    background: var(--color-selected);
    transform: scaleY(0.16);
  }
  .meter--on i {
    background: var(--color-ink);
    transition: transform var(--dur-live) linear;
  }
</style>
