<script lang="ts">
  // Files: the format family's icon (a folder when there's no extension) tells a file from text, then
  // the first file's name (up to three lines, broken anywhere — file names rarely have spaces) and
  // the tail of the folder it lives in (`ClipMeta.dir`, FIX-08 — "…\me\Documents"; the full path in
  // the tooltip). How many were copied together stands in the meta row. Records without `dir`
  // (older ones before the store fills it) show no folder line.
  import Ico from "$lib/components/Ico.svelte";
  import Hl from "../Hl.svelte";
  import { fileIcon, pathTail } from "../preview";

  interface Props {
    name: string;
    format: string;
    /** Folder of the first file (`ClipMeta.dir`), if known. */
    dir?: string | null;
    terms: readonly string[];
  }
  let { name, format, dir = null, terms }: Props = $props();

  const tail = $derived(pathTail(dir));
</script>

<div class="body">
  <span class="icon" aria-hidden="true"><Ico name={fileIcon(format)} size={24} /></span>
  <span class="name"><Hl text={name} {terms} /></span>
  {#if tail}<span class="dir" title={dir}>{tail}</span>{/if}
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    padding: 12px 12px 0;
  }
  /* The glyph has 2 px of air inside its box: pulled out so its edge meets the text's. */
  .icon {
    display: inline-flex;
    flex: 0 0 auto;
    margin: 0 0 8px -2px;
    color: var(--color-ink-2);
  }
  .name {
    display: -webkit-box;
    flex: 0 0 auto;
    overflow: hidden;
    color: var(--color-ink);
    font-size: var(--text-row);
    font-weight: 600;
    line-height: 1.35;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  /* The folder: one quiet line (like a link's path under its host), ellipsis + tooltip. */
  .dir {
    flex: 0 0 auto;
    margin-top: 2px;
    overflow: hidden;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: 1.4;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
