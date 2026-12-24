<script lang="ts">
  // "Advanced": the rarely needed settings of a section, folded behind their heading. The line
  // next to it names what is inside, so nobody opens it to find out. The state lives in `nav`, so
  // a search result can open it; it stays open until the window is closed.
  import type { Snippet } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { nav } from "../nav.svelte";

  interface Props {
    id: string;
    title?: string;
    hint?: string;
    children: Snippet;
  }
  let { id, title = t("settings.advanced"), hint, children }: Props = $props();
  const uid = $props.id();
  const open = $derived(!!nav.folds[id]);
</script>

<section class="fold">
  <button type="button" class="fold__head" aria-expanded={open} aria-controls={uid} onclick={() => (nav.folds[id] = !open)}>
    <span class="fold__chev" class:fold__chev--open={open}><Ico name="chevronRight" size={14} /></span>
    <span class="fold__title">{title}</span>
    {#if hint && !open}<span class="fold__hint">{hint}</span>{/if}
  </button>
  {#if open}<div id={uid} class="fold__body reveal">{@render children()}</div>{/if}
</section>

<style>
  .fold {
    margin-top: 16px;
  }
  .fold + :global(.fold) {
    margin-top: 4px;
  }
  /* A 36 px capsule whose chevron stands where the titles of the groups begin. */
  .fold__head {
    --press: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    height: var(--h-lg);
    margin-left: -8px;
    padding: 0 14px 0 10px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-row);
    transition: var(--tr-control);
  }
  .fold__head:hover {
    background: var(--color-track);
  }
  .fold__head:active {
    background: var(--color-hover);
  }
  .fold__chev {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--color-ink-3);
    transition: transform var(--dur-move) var(--ease-in-out);
  }
  .fold__chev--open {
    transform: rotate(90deg);
  }
  .fold__title {
    flex: 0 0 auto;
    font-weight: 600;
  }
  .fold__hint {
    min-width: 0;
    margin-left: 4px;
    overflow: hidden;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fold__body {
    margin-top: 6px;
  }
</style>
