<script lang="ts">
  // Footer row of a layer: keyboard hints on the left (what has no button here), actions on
  // the right — a button names its own key (`<span class="key">`), so nothing is said twice. Buttons are 32 px capsules — concentric in the layer's bottom corners.
  import type { Snippet } from "svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import { keycap } from "$lib/platform";

  interface Props {
    /** [keys, label] pairs. */
    hints?: [string, string][];
    actions?: Snippet;
  }
  let { hints = [], actions }: Props = $props();
</script>

<footer class="foot">
  {#if hints.length}
    <div class="foot__hints">
      {#each hints as [keys, label] (keys)}
        <span class="foot__hint"><Kbd size="sm">{keycap(keys)}</Kbd><span>{label}</span></span>
      {/each}
    </div>
  {/if}
  {#if actions}<div class="foot__actions">{@render actions()}</div>{/if}
</footer>

<style>
  .foot {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 12px;
    min-height: var(--h-md);
    margin-top: 6px;
  }
  /* Hints that don't fit wrap onto a second line that is clipped away whole — a hint is
     shown completely or not at all, never cut mid-word. */
  .foot__hints {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 14px;
    min-width: 0;
    height: var(--h-xs);
    padding-left: var(--layer-foot-x, 6px);
    overflow: hidden;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    white-space: nowrap;
  }
  .foot__hint {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 6px;
  }
  /* A button's key, inside the button. */
  .foot__actions :global(.key) {
    margin-left: 7px;
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 500;
    opacity: 0.62;
  }
  .foot__actions {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }
</style>
