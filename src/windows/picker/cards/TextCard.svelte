<script lang="ts">
  // Text reads as text: as many lines as the preview holds, wrapped only between words (a long
  // token breaks only when it can't fit a line), the last line fading out instead of a hard cut.
  // A few words get a larger size — a card with an address or "thanks!" is read, not searched for.
  // Cells copied from a spreadsheet keep their columns. Leading blank lines are skipped. Also
  // renders snippet bodies.
  import Hl from "../Hl.svelte";
  import { isShortText, tableRows } from "../preview";

  interface Props {
    text: string;
    terms: readonly string[];
  }
  let { text, terms }: Props = $props();

  const rows = $derived(tableRows(text));
  const shown = $derived(text.replace(/^\s*\n/, "").replace(/[ \t]+$/gm, ""));
</script>

<div class="body" class:body--table={rows !== null}>
  {#if rows}
    <table class="table">
      <tbody>
        {#each rows as row, i (i)}
          <tr>{#each row as cell, j (j)}<td><Hl text={cell} {terms} /></td>{/each}</tr>
        {/each}
      </tbody>
    </table>
  {:else}
    <p class="text" class:text--short={isShortText(shown)}><Hl text={shown} {terms} /></p>
  {/if}
</div>

<style>
  .body {
    width: 100%;
    height: 100%;
    padding: 11px 12px 0;
    overflow: hidden;
    mask-image: linear-gradient(to bottom, #000 calc(100% - 14px), transparent 100%);
  }
  .text {
    margin: 0;
    color: var(--color-ink);
    font-size: var(--text-row);
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: break-word;
  }
  .text--short {
    font-size: 15px;
    line-height: 1.4;
  }
  /* Columns run out to the right edge and fade there: a table shows its shape first. */
  .body--table {
    padding-right: 0;
    mask-image: linear-gradient(to bottom, #000 calc(100% - 14px), transparent 100%), linear-gradient(to right, #000 calc(100% - 24px), transparent calc(100% - 4px));
    mask-composite: intersect;
  }
  .table {
    border-collapse: collapse;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    line-height: 1.6;
  }
  .table td {
    max-width: 84px;
    padding: 0 9px 0 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
