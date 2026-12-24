<script lang="ts">
  // A 1–5 rating as five capsules (monochrome; the number is read out and shown on hover).
  import { t } from "$lib/i18n/index.svelte";
  /** `bare`: the label stands next to it already. */
  let { label, value, bare = false }: { label: string; value: number; bare?: boolean } = $props();
  const text = $derived(t("settings.dict.scale", { label, n: value }));
</script>

<span class="scale" role="img" aria-label={text} title={text}>
  {#if !bare}<span class="scale__label">{label}</span>{/if}
  <span class="scale__bars">
    {#each [1, 2, 3, 4, 5] as n (n)}<i class:on={n <= value}></i>{/each}
  </span>
</span>

<style>
  .scale {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    white-space: nowrap;
  }
  .scale__bars {
    display: inline-flex;
    gap: 2px;
  }
  .scale__bars i {
    width: 10px;
    height: 4px;
    border-radius: 999px;
    background: var(--color-selected);
  }
  .scale__bars i.on {
    background: var(--color-ink-2);
  }
</style>
