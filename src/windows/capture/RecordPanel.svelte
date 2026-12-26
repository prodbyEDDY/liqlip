<script lang="ts">
  // The last step before a recording (SPEC §9.11, ARCHITECTURE §21): what to hear, and one button.
  // Docked to the frame like the panel of the tools (`dockPanel`).
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import type { IconName } from "$lib/icons";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    x: number;
    y: number;
    mic: boolean;
    sound: boolean;
    /** a gesture passes under the panel */
    ghost: boolean;
    passthrough: boolean;
    busy: boolean;
    width?: number;
    height?: number;
    onstart: () => void;
    oncancel: () => void;
  }
  let { x, y, mic = $bindable(), sound = $bindable(), ghost, passthrough, busy, width = $bindable(0), height = $bindable(0), onstart, oncancel }: Props = $props();
</script>

{#snippet choice(icon: IconName, label: string, on: boolean, flip: () => void)}
  <label class="choice" class:choice--on={on}>
    <Ico name={icon} size={18} />
    <span>{label}</span>
    <Toggle checked={on} disabled={busy} ariaLabel={label} onChange={flip} />
  </label>
{/snippet}

<div
  class="panel"
  class:panel--ghost={ghost}
  class:panel--through={passthrough}
  class:panel--measuring={!width}
  style="left:{x}px; top:{y}px"
  role="group"
  aria-label={t("capture.video.panel")}
  bind:clientWidth={width}
  bind:clientHeight={height}
>
  {@render choice("mic", t("capture.video.mic"), mic, () => (mic = !mic))}
  {@render choice("speaker", t("capture.video.sound"), sound, () => (sound = !sound))}
  <button type="button" class="start" disabled={busy} aria-busy={busy || undefined} onclick={onstart}>
    <i class="dot" aria-hidden="true"></i>{t("capture.video.start")}<span class="key" aria-hidden="true">↵</span>
  </button>
  <Button variant="ghost" icon="x" aria-label={t("common.cancel")} title={t("common.cancel")} disabled={busy} onclick={oncancel} />
</div>

<style>
  .panel {
    position: fixed;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 4px;
    width: max-content;
    max-width: calc(100vw - 16px);
    padding: var(--pad-popover);
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    transition:
      opacity var(--dur-press) ease,
      transform var(--dur-pop) var(--ease-out);
  }
  .panel--ghost {
    opacity: 0.25;
  }
  .panel--through {
    pointer-events: none;
  }
  .panel--measuring {
    opacity: 0;
    transform: translateY(8px) scale(0.985);
  }
  .choice {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: var(--h-lg);
    padding: 0 6px 0 12px;
    border-radius: 999px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    font-weight: 500;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .choice:hover {
    background: var(--color-track);
  }
  .choice--on {
    color: var(--color-ink);
  }
  .start {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: var(--h-lg);
    margin-left: 8px;
    padding: 0 14px 0 16px;
    border: 0;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font: inherit;
    font-size: var(--text-row);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .start:hover:not(:disabled) {
    background: var(--color-ink-hover);
  }
  .start:active:not(:disabled) {
    background: var(--color-ink-active);
  }
  .start:disabled {
    opacity: 0.6;
    cursor: wait;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 999px;
    background: currentColor;
  }
  .key {
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 500;
    opacity: 0.6;
  }
</style>
