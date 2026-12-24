<script lang="ts">
  // A link at a glance: the site large, the rest of the address quieter under it. The reading line
  // starts where a text card's does; no icon — nothing leaves the machine for a favicon, and a
  // made-up letter would only repeat the domain.
  import Hl from "../Hl.svelte";

  interface Props {
    host: string;
    /** Full URL (or what was copied). */
    url: string;
    terms: readonly string[];
  }
  let { host, url, terms }: Props = $props();

  const domain = $derived(host.replace(/^www\./i, ""));
  const path = $derived.by(() => {
    const rest = url
      .trim()
      .replace(/^[a-z][a-z0-9+.-]*:\/\//i, "")
      .replace(/^[^/?#]*/, "")
      .replace(/\/$/, "");
    try {
      return decodeURI(rest);
    } catch {
      return rest;
    }
  });
  /** Wrap after a separator, not in the middle of a word (left alone while matches are marked: a
   *  match may run across a slash). */
  const wrapped = $derived(terms.length ? path : path.replace(/[/?&=]/g, "$&\u200b"));
</script>

<div class="body">
  <span class="domain"><Hl text={domain} {terms} /></span>
  {#if path}<span class="path"><Hl text={wrapped} {terms} /></span>{/if}
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    height: 100%;
    padding: 11px 12px 0;
  }
  .domain {
    flex: 0 0 auto;
    overflow: hidden;
    color: var(--color-ink);
    font-size: 15px;
    font-weight: 600;
    line-height: 1.4;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .path {
    display: -webkit-box;
    flex: 0 1 auto;
    overflow: hidden;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: 1.45;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
  }
</style>
