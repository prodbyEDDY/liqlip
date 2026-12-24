<script lang="ts">
  // Names and terms as chips. Enter or a comma adds; a pasted list is split into words.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { formatCount } from "../logic";
  import { settings } from "../settings.svelte";
  import { dialogs } from "../ui.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import { saveList } from "./dict.svelte";
  import { addWords } from "./logic";

  const words = $derived(settings.value!.dictation.vocabulary);
  /** A thousand chips are a wall: the rest opens on demand. */
  const FOLD = 60;
  let all = $state(false);
  let draft = $state("");
  let skipped = $state(0);
  const shown = $derived(all ? words : words.slice(-FOLD));

  function add(input: string) {
    const r = addWords(words, input);
    skipped = r.skipped;
    if (r.added > 0) saveList("vocabulary", r.words);
    draft = "";
  }
  function onInput(v: string) {
    skipped = 0;
    if (/[,;]/.test(v)) add(v);
  }
  function onKey(e: KeyboardEvent) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    add(draft);
  }
  // A single-line field drops line breaks on paste, so a list has to be taken here.
  function onPaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (!/[\n\r]/.test(text)) return;
    e.preventDefault();
    add(text);
  }
  const remove = (w: string) => saveList("vocabulary", words.filter((x) => x !== w));
  async function clear() {
    const ok = await dialogs.confirm({ title: t("settings.dict.vocabulary.clearTitle"), body: t("settings.dict.vocabulary.clearBody", { n: formatCount(words.length, getLocale()) }), confirm: t("common.clear"), danger: true });
    if (ok) saveList("vocabulary", []);
  }
</script>

<div class="voc">
  <div class="field" onpaste={onPaste}>
    <TextInput bind:value={draft} placeholder={t("settings.dict.vocabulary.hint")} ariaLabel={t("settings.dict.vocabulary.add")} oninput={onInput} onkeydown={onKey} />
    <Button variant="secondary" icon="plus" disabled={!draft.trim()} aria-label={t("settings.dict.vocabulary.add")} title={t("settings.dict.vocabulary.add")} onclick={() => add(draft)} />
  </div>
  {#if skipped > 0 || settings.message("dictation.vocabulary")}
    <p class="issue" role="alert"><Ico name="warning" size={14} />{settings.message("dictation.vocabulary") ?? t("settings.dict.vocabulary.skipped", { n: skipped })}</p>
  {/if}
  {#if words.length > 0}
    <ul class="chips" aria-label={t("settings.dict.vocabulary")}>
      {#each shown as w (w)}
        <li class="chip">
          <span class="chip__text" title={w}>{w}</span>
          <button type="button" class="chip__x" aria-label={t("settings.dict.vocabulary.remove", { word: w })} title={t("common.delete")} onclick={() => remove(w)}><Ico name="x" size={12} /></button>
        </li>
      {/each}
    </ul>
    {#if words.length > 5}<div class="foot">
      {#if words.length > FOLD}
        <Button variant="ghost" size="sm" onclick={() => (all = !all)}>{t(all ? "settings.dict.vocabulary.less" : "settings.dict.vocabulary.all", { n: formatCount(words.length, getLocale()) })}</Button>
      {/if}
      <Button variant="ghost" size="sm" icon="trash" onclick={clear}>{t("settings.dict.vocabulary.clear")}</Button>
    </div>{/if}
  {/if}
</div>

<style>
  .voc {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
  }
  .field {
    display: flex;
    gap: 8px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  /* 32 px capsules; the 24 px remove circle is inset 4 px (concentric). */
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    height: var(--h-md);
    padding: 0 4px 0 12px;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .chip__text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip__x {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: var(--h-sm);
    height: var(--h-sm);
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-3);
    transition:
      background-color var(--dur-fast) var(--ease-out-soft),
      color var(--dur-fast) var(--ease-out-soft);
  }
  .chip__x:hover {
    background: var(--color-hover);
    color: var(--color-ink);
  }
  .chip__x:active {
    background: var(--color-selected);
  }
  .issue {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .foot {
    display: flex;
    gap: 4px;
    margin-left: -10px;
  }
</style>
