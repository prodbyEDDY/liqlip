<script lang="ts">
  // The file name of a shot: a template with parts to insert and a live example.
  import { untrack } from "svelte";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { SHOT_PLACEHOLDERS, shotFileName, shotNameIssue } from "../logic";
  import { settings } from "../settings.svelte";
  import Row from "../ui/Row.svelte";
  import TextInput from "../ui/TextInput.svelte";

  const sh = $derived(settings.value!.screenshot);

  // ── file name: a local draft, saved once valid (debounced; at once on blur / Enter) ──
  const nameId = $props.id();
  let draft = $state("");
  /** The draft is the user's (typed, or invalid and kept with its message): a confirmed
   *  value arriving meanwhile doesn't overwrite it. */
  let editingName = false;
  let nameTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const saved = sh.fileName;
    untrack(() => {
      if (!editingName) draft = saved;
    });
  });
  const issue = $derived(shotNameIssue(draft));
  const issueText = $derived(issue ? t(`settings.shot.fileName.error.${issue}` as TranslationKey) : null);
  const preview = $derived(`${shotFileName(issue ? sh.fileName : draft, new Date(), t("settings.shot.fileName.sampleApp"), 1)}.${sh.format}`);

  function commitName() {
    clearTimeout(nameTimer);
    const v = draft.trim();
    if (shotNameIssue(v) === null && v !== sh.fileName) settings.set("screenshot.fileName", v);
  }
  function onNameInput(v: string) {
    draft = v;
    editingName = true;
    clearTimeout(nameTimer);
    if (shotNameIssue(v) === null) nameTimer = setTimeout(commitName, 500);
  }
  function onNameBlur() {
    commitName();
    // An invalid draft keeps its message until it is fixed, Esc, or the section is left.
    if (shotNameIssue(draft) === null) {
      editingName = false;
      draft = draft.trim();
    }
  }
  function onNameKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      commitName();
    } else if (e.key === "Escape" && draft !== sh.fileName) {
      e.preventDefault();
      e.stopPropagation();
      clearTimeout(nameTimer);
      editingName = false;
      draft = sh.fileName;
    }
  }
  /** A placeholder chip inserts at the caret (or replaces the selection). */
  function insertPlaceholder(ph: string) {
    const el = document.getElementById(`${nameId}-name`) as HTMLInputElement | null;
    const start = el?.selectionStart ?? draft.length;
    const end = el?.selectionEnd ?? draft.length;
    const next = draft.slice(0, start) + ph + draft.slice(end);
    onNameInput(next);
    queueMicrotask(() => {
      el?.focus();
      el?.setSelectionRange(start + ph.length, start + ph.length);
    });
  }
</script>

<Row label={t("settings.shot.fileName")} desc={t("settings.shot.fileName.desc")} error={issueText ?? settings.message("screenshot.fileName")} stack>
  {#snippet control(ids)}
    <div class="name">
      <TextInput
        id="{nameId}-name"
        value={draft}
        ariaLabel={t("settings.shot.fileName")}
        describedby={ids.describedby}
        invalid={!!issue}
        oninput={onNameInput}
        onblur={onNameBlur}
        onkeydown={onNameKey}
      />
      <div class="name__chips" role="group" aria-label={t("settings.shot.fileName.insert")}>
        {#each SHOT_PLACEHOLDERS as ph (ph)}
          <button
            type="button"
            class="chip"
            title={t(`settings.shot.fileName.ph.${ph.slice(1, -1)}` as TranslationKey)}
            aria-label={t("settings.shot.fileName.insertOne", { ph, what: t(`settings.shot.fileName.ph.${ph.slice(1, -1)}` as TranslationKey) })}
            onmousedown={(e) => e.preventDefault()}
            onclick={() => insertPlaceholder(ph)}>{ph}</button
          >
        {/each}
      </div>
      <p class="name__preview" aria-live="polite">
        <span class="name__label">{t("settings.shot.fileName.preview")}</span>
        <span class="name__file" title={preview}>{preview}</span>
      </p>
    </div>
  {/snippet}
</Row>

<style>
  .name {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .name__chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  /* Placeholder chips: 28 px capsules, mono (they are literal text to insert). */
  .chip {
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 600;
    cursor: pointer;
    transition: var(--tr-control);
  }
  .chip:hover {
    background: var(--color-hover);
    color: var(--color-ink);
  }
  .chip:active {
    background: var(--color-selected);
  }
  .name__preview {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    margin: 0;
    font-size: var(--text-secondary);
  }
  .name__label {
    flex: 0 0 auto;
    color: var(--color-ink-3);
  }
  .name__file {
    min-width: 0;
    overflow: hidden;
    color: var(--color-ink);
    font-family: var(--font-mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
