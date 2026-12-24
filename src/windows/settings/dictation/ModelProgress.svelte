<script lang="ts">
  // The download line of one model: bar, amount, speed and time left; the check; the error.
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { SttModel } from "$lib/ipc/types";
  import { dict } from "./dict.svelte";
  import { size } from "./format";
  import { modelErrorKey, percent, timeLeft } from "./logic";

  let { model }: { model: SttModel } = $props();
  const phase = $derived(dict.stateOf(model.id));
  const p = $derived(dict.progressOf(model.id));
  const pct = $derived(p ? percent(p.received, p.size) : 0);
  const left = $derived(p && phase === "downloading" ? timeLeft(p.received, p.size, p.speed) : null);
  const amount = $derived(t("settings.dict.model.amount", { done: size(p?.received ?? 0), total: size(p?.size ?? model.sizeBytes) }));
</script>

{#if phase === "error"}
  <div class="err squircle" role="alert"><Ico name="warning" size={14} /><span>{t(modelErrorKey(p?.error ?? null), { code: (p?.error ?? "").replace("http_", "") })}</span></div>
{:else if phase === "downloading" || phase === "paused" || phase === "verifying"}
  <div class="line">
    <div
      class="bar"
      class:bar--paused={phase === "paused"}
      class:bar--check={phase === "verifying"}
      role="progressbar"
      aria-label={t("settings.dict.model.progress", { name: model.name })}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
    >
      <span style:transform="scaleX({pct / 100})"></span>
    </div>
    <div class="text">
      {#if phase === "verifying"}
        <span>{t("settings.dict.model.verifying")}</span>
      {:else}
        <span>{phase === "paused" ? t("settings.dict.model.paused") : `${pct} %`}</span>
        <span>{amount}</span>
        {#if phase === "downloading" && p && p.speed > 0}<span>{t("settings.dict.model.speed", { size: size(p.speed) })}</span>{/if}
        {#if left}<span>{t(left.key, { n: left.n })}</span>{/if}
      {/if}
    </div>
  </div>
{/if}

<style>
  .line {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-track);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-ink);
    transform-origin: left;
    transition: transform var(--dur-slow) linear;
  }
  .bar--paused span {
    opacity: 0.35;
  }
  .bar--check span {
    animation: check 1.2s var(--ease-in-out) infinite;
  }
  @keyframes check {
    50% {
      opacity: 0.45;
    }
  }
  .text {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    line-height: var(--text-secondary--line-height);
  }
  .err {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--color-track);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
    line-height: var(--text-secondary--line-height);
  }
  .err :global(.ico) {
    margin-top: 2px;
  }
</style>
