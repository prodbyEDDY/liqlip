<script lang="ts">
  // Email or phone: the value itself, large, on the same reading line as text and links. An address
  // splits at "@" (name on the first line, the domain quieter below) so it never breaks mid-word; a
  // phone number stays on one line.
  import Hl from "../Hl.svelte";

  interface Props {
    value: string;
    email: boolean;
    terms: readonly string[];
  }
  let { value, email, terms }: Props = $props();

  const clean = $derived(value.replace(/^(mailto:|tel:)/i, "").trim());
  const at = $derived(email ? clean.lastIndexOf("@") : -1);
</script>

<div class="body">
  {#if at > 0}
    <span class="main"><Hl text={clean.slice(0, at)} {terms} /></span>
    <span class="sub"><Hl text={clean.slice(at)} {terms} /></span>
  {:else}
    <span class="main main--phone"><Hl text={clean} {terms} /></span>
  {/if}
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: 1px;
    width: 100%;
    height: 100%;
    padding: 11px 12px 0;
  }
  .main,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .main {
    color: var(--color-ink);
    font-size: 15px;
    font-weight: 600;
    line-height: 1.4;
  }
  .main--phone {
    font-variant-numeric: tabular-nums;
  }
  .sub {
    color: var(--color-ink-3);
    font-size: var(--text-row);
    line-height: 1.45;
  }
</style>
