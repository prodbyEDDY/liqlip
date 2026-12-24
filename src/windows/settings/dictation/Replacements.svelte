<script lang="ts">
  // "What I say → what gets written". Rows are edited in place and saved on Enter or when the
  // focus leaves the row; a row that cannot be saved keeps its draft and says why.
  import { tick } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { formatCount } from "../logic";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import { saveList } from "./dict.svelte";
  import { importText } from "./listImport";
  import { replacementIssue, type ReplacementIssue } from "./logic";

  const list = $derived(settings.value!.dictation.replacements);
  /** The row being edited (`-1` = none) and its draft. */
  let edit = $state(-1);
  let editFrom = $state("");
  let editTo = $state("");
  let issue = $state<ReplacementIssue | null>(null);
  let from = $state("");
  let to = $state("");
  let newIssue = $state<ReplacementIssue | null>(null);
  const uid = $props.id();

  const save = (next: typeof list) => saveList("replacements", next);

  async function add() {
    newIssue = replacementIssue(from, to, list);
    if (newIssue) return;
    save([...list, { from: from.trim(), to }]);
    from = "";
    to = "";
    await tick();
    document.getElementById(`${uid}-from`)?.focus();
  }

  // Several lines at once are a list (lists.ts), as in "Names and terms".
  function onPaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData("text/plain").trim() ?? "";
    if (!/[\n\r]/.test(text)) return;
    e.preventDefault();
    importText("replacements", text, (v) => formatCount(v, getLocale()));
  }

  async function open(index: number, field: "from" | "to") {
    if (!commit()) return;
    edit = index;
    editFrom = list[index].from;
    editTo = list[index].to;
    await tick();
    document.getElementById(`${uid}-e-${field}`)?.focus();
  }
  /** false = the draft is not valid yet. */
  function commit(): boolean {
    if (edit < 0) return true;
    const index = edit;
    const row = { from: editFrom.trim(), to: editTo };
    issue = replacementIssue(row.from, row.to, list, index);
    if (issue) return false;
    edit = -1;
    const old = list[index];
    if (old && (old.from !== row.from || old.to !== row.to)) save(list.map((r, i) => (i === index ? row : r)));
    return true;
  }
  function onEditKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      commit();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      issue = null;
      edit = -1;
    }
  }
  function onRowLeave(e: FocusEvent) {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) commit();
  }
  function remove(index: number) {
    const row = $state.snapshot(list[index]);
    edit = -1;
    issue = null;
    save(list.filter((_, i) => i !== index));
    toasts.show({
      message: t("settings.dict.replacements.removed", { from: row.from }),
      icon: "trash",
      action: {
        label: t("common.undo"),
        run: () => {
          const now = settings.value!.dictation.replacements;
          if (!replacementIssue(row.from, row.to, now)) save([...now.slice(0, index), row, ...now.slice(index)]);
        },
      },
    });
  }
  const text = (i: ReplacementIssue) => t(`settings.dict.replacements.issue.${i}`);
</script>

<div class="rep">
  {#if list.length > 0}
    <ul class="rows" aria-label={t("settings.dict.replacements")}>
      {#each list as r, i (r.from + "\u0000" + i)}
        <li class="row squircle" class:row--edit={edit === i} onfocusout={edit === i ? onRowLeave : undefined}>
          {#if edit === i}
            <TextInput id="{uid}-e-from" bind:value={editFrom} ariaLabel={t("settings.dict.replacements.from")} invalid={!!issue} describedby={issue ? `${uid}-ei` : undefined} onkeydown={onEditKey} />
            <span class="arrow"><Ico name="arrowRight" size={14} /></span>
            <TextInput id="{uid}-e-to" bind:value={editTo} ariaLabel={t("settings.dict.replacements.to")} onkeydown={onEditKey} />
          {:else}
            <button type="button" class="cell" title={r.from} aria-label={t("settings.dict.replacements.edit", { from: r.from })} onclick={() => open(i, "from")}>{r.from}</button>
            <span class="arrow"><Ico name="arrowRight" size={14} /></span>
            <button type="button" class="cell" class:cell--none={!r.to.trim()} title={r.to} aria-label={t("settings.dict.replacements.editTo", { from: r.from })} onclick={() => open(i, "to")}
              >{r.to.trim() ? r.to : t("settings.dict.replacements.nothing")}</button
            >
          {/if}
          <Button variant="ghost" size="sm" icon="x" aria-label={t("settings.dict.replacements.remove", { from: r.from })} title={t("common.delete")} onclick={() => remove(i)} />
        </li>
        {#if edit === i && issue}<li class="issue" id="{uid}-ei" role="alert"><Ico name="warning" size={14} />{text(issue)}</li>{/if}
      {/each}
    </ul>
  {:else}
    <p class="empty">{t("settings.dict.replacements.empty")}</p>
  {/if}

  <form
    class="row row--new"
    onpaste={onPaste}
    onsubmit={(e) => {
      e.preventDefault();
      void add();
    }}
  >
    <TextInput id="{uid}-from" bind:value={from} placeholder={t("settings.dict.replacements.fromHint")} ariaLabel={t("settings.dict.replacements.from")} invalid={!!newIssue} describedby={newIssue ? `${uid}-ni` : undefined} oninput={() => (newIssue = null)} />
    <span class="arrow"><Ico name="arrowRight" size={14} /></span>
    <TextInput bind:value={to} placeholder={t("settings.dict.replacements.toHint")} ariaLabel={t("settings.dict.replacements.to")} oninput={() => (newIssue = null)} />
    <Button type="submit" variant="secondary" icon="plus" disabled={!from.trim()} aria-label={t("settings.dict.replacements.add")} title={t("settings.dict.replacements.add")} />
  </form>
  {#if newIssue}<p class="issue" id="{uid}-ni" role="alert"><Ico name="warning" size={14} />{text(newIssue)}</p>{/if}
  {#if settings.message("dictation.replacements")}<p class="issue" role="alert"><Ico name="warning" size={14} />{settings.message("dictation.replacements")}</p>{/if}
</div>

<style>
  .rep {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  /* Entries: r12 on the control wash, the 32 px remove circle inset 4 px. */
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 14px minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 4px;
    border-radius: var(--radius-md);
    background: var(--color-track);
  }
  .row--edit,
  .row--new {
    padding: 0;
    background: transparent;
  }
  .row--edit {
    padding-right: 4px;
  }
  .arrow {
    display: inline-flex;
    color: var(--color-ink-3);
  }
  .cell {
    height: var(--h-md);
    padding: 0 12px;
    overflow: hidden;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-row);
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: text;
    transition: var(--tr-control);
  }
  .cell:hover {
    background: var(--color-hover);
  }
  .cell--none {
    color: var(--color-ink-3);
  }
  .empty {
    margin: 0 0 4px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .issue {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 2px 12px;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
</style>
