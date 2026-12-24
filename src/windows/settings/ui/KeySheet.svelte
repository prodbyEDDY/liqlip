<script lang="ts" module>
  /** Alternatives, each a chord of keycaps → what it does. Keycap names are printed in English
   *  on keyboards in both languages; a word instead of a key starts with `@`. */
  export type KeyLine = [chords: string[][], action: string];
</script>

<script lang="ts">
  // One table of a cheat sheet (read-only). Zebra rows are rounded like the tile's inner edge.
  import Kbd from "$lib/components/Kbd.svelte";
  import { keycaps } from "$lib/platform";

  let { caption, lines }: { caption?: string; lines: KeyLine[] } = $props();
</script>

<table class="keys">
  {#if caption}<caption>{caption}</caption>{/if}
  <tbody>
    {#each lines as [chords, action], r (r)}
      <tr>
        <td class="keys__combo">
          {#each chords as chord, i (i)}
            {#if i > 0}<span class="keys__or">/</span>{/if}
            <span class="keys__chord">
              {#each keycaps(chord) as k, j (j)}
                {#if j > 0}<span class="keys__plus">+</span>{/if}
                {#if k.startsWith("@")}<span class="keys__word">{k.slice(1)}</span>{:else}<Kbd size="sm">{k}</Kbd>{/if}
              {/each}
            </span>
          {/each}
        </td>
        <td class="keys__action">{action}</td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  .keys {
    width: 100%;
    border-collapse: separate;
    border-spacing: 0;
  }
  caption {
    padding: 10px 12px 6px;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
    text-align: left;
  }
  td {
    padding: 5px 12px;
    font-size: var(--text-secondary);
    line-height: 1.45;
    vertical-align: middle;
  }
  tr:nth-child(odd) td {
    background: color-mix(in srgb, var(--color-ink) 3.5%, transparent);
  }
  td:first-child {
    border-radius: var(--r-tile-in) 0 0 var(--r-tile-in);
  }
  td:last-child {
    border-radius: 0 var(--r-tile-in) var(--r-tile-in) 0;
  }
  .keys__combo {
    width: 42%;
  }
  .keys__chord {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 2px 0;
    white-space: nowrap;
  }
  .keys__or,
  .keys__plus {
    color: var(--color-ink-3);
  }
  .keys__or {
    margin: 0 4px;
  }
  .keys__word {
    color: var(--color-ink-2);
    font-weight: 600;
  }
  .keys__action {
    color: var(--color-ink);
  }
</style>
