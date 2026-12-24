<script lang="ts">
  // A row that leads to another page: the name on the left, what is set there now on the right,
  // and a chevron. The whole row is the button, and the page it opens can come back here.
  import type { Snippet } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { nav } from "../nav.svelte";
  import type { Target } from "../sections";

  interface Props {
    label: string;
    desc?: string | null;
    /** Something there needs attention: a warning mark before the explanation. */
    alert?: boolean;
    to: Target;
    /** The current value. */
    children?: Snippet;
  }
  let { label, desc, alert = false, to, children }: Props = $props();
</script>

<button type="button" class="row" onclick={() => nav.follow(to)}>
  <span class="text">
    <span class="row__label">{label}</span>
    {#if desc}<span class="desc" class:desc--alert={alert}>{#if alert}<Ico name="warning" size={14} />{/if}{desc}</span>{/if}
  </span>
  {#if children}<span class="value">{@render children()}</span>{/if}
  <span class="chev"><Ico name="chevronRight" size={14} /></span>
</button>

<style>
  .row {
    --press: 1; /* a wide row answers with its fill */
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 52px;
    padding: 10px 12px;
    border: 0;
    border-radius: var(--r-tile-in);
    corner-shape: squircle;
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    text-align: left;
    transition: var(--tr-control);
  }
  .row:hover {
    background: var(--color-track);
  }
  .row:active {
    background: var(--color-hover);
  }
  .row:focus-visible {
    outline-offset: -2px;
  }
  .text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .row__label {
    font-size: var(--text-row);
    font-weight: 500;
    line-height: var(--text-row--line-height);
  }
  .desc {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .desc--alert {
    color: var(--color-ink);
    font-weight: 500;
  }
  .value {
    display: inline-flex;
    flex: 0 1 auto;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    min-width: 0;
    color: var(--color-ink-2);
    font-size: var(--text-row);
  }
  .chev {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--color-ink-3);
  }
</style>
