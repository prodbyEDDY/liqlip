<script lang="ts">
  // The catalog without the wall: what is on this computer, up to three suggestions for this
  // computer and language, and the rest as a calm list — in the person's own language, the first
  // rows of it. Searching looks through all models of all languages at once.
  import { onMount } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import SearchField from "$lib/components/SearchField.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationModelsFolder } from "$lib/ipc/commands";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import SkeletonRows from "../ui/SkeletonRows.svelte";
  import { dict, langName, langTitle } from "./dict.svelte";
  import { size } from "./format";
  import { adviseModels, catalogLanguages, diskUse, filterModels, isWeak, MODEL_SORTS, onDisk, sortModels, type Advice, type ModelSort } from "./logic";
  import ModelItem from "./ModelItem.svelte";
  import Performance from "./Performance.svelte";

  onMount(() => dict.open());

  const FIRST = 8;
  let text = $state("");
  /** Chosen by hand; `null` — the person's own language, or any while searching. */
  let language = $state<string | null>(null);
  let streaming = $state(false);
  let sort = $state<ModelSort>("recommended");
  let all = $state(false);

  // Set once per visit: rows must not jump between the groups while something downloads.
  let mine = $state.raw<string[]>([]);
  let advice = $state.raw<Advice[]>([]);
  let placed = $state(false);
  $effect(() => {
    if (placed || dict.status !== "ready" || !dict.engineKnown) return;
    mine = sortModels(dict.models.filter((m) => onDisk(dict.stateOf(m.id))), "recommended", dict.language).map((m) => m.id);
    // As if nothing were here yet: a better model than the one in use is worth knowing about.
    advice = adviseModels(dict.models, dict.language, dict.machine, () => "none").filter((a) => !mine.includes(a.model.id));
    placed = true;
  });

  const searching = $derived(text.trim() !== "" || streaming);
  const shownLanguage = $derived(language ?? (searching ? "" : dict.language));
  const above = $derived(searching ? [] : [...mine, ...advice.map((a) => a.model.id)]);
  const list = $derived(
    sortModels(filterModels(dict.models, { text, language: shownLanguage, streaming }, langName), sort, dict.language).filter((m) => !above.includes(m.id)),
  );
  const shown = $derived(all ? list : list.slice(0, FIRST));
  const byId = (id: string) => dict.models.find((m) => m.id === id)!;
  const used = $derived(diskUse(dict.models, dict.stateOf, dict.receivedOf));

  const gpuName = $derived(dict.engine?.gpuName);
  const adviceDesc = $derived(
    t(isWeak(dict.machine) ? "settings.dict.advice.weak" : gpuName ? "settings.dict.advice.gpu" : "settings.dict.advice.cpu", {
      language: langName(dict.language),
      name: gpuName ?? "",
    }),
  );
  const languages = $derived([{ value: "", label: t("settings.dict.filter.anyLanguage") }, ...catalogLanguages(dict.models).map((c) => ({ value: c, label: langTitle(c) }))]);
  const sorts = $derived(MODEL_SORTS.map((v) => ({ value: v, label: t(`settings.dict.sort.${v}`) })));

  function reset() {
    text = "";
    language = null;
    streaming = false;
  }
  function openFolder() {
    void dictationModelsFolder().catch(() => toasts.show({ message: t("settings.dict.folderFailed"), icon: "warning" }));
  }

  /** ↑/↓ walk over the models: focus lands on the main button of the next one. */
  function onListKey(e: KeyboardEvent) {
    if ((e.key !== "ArrowDown" && e.key !== "ArrowUp") || e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    const li = (e.target as HTMLElement).closest("li");
    const next = e.key === "ArrowDown" ? li?.nextElementSibling : li?.previousElementSibling;
    const button = next?.querySelector<HTMLButtonElement>("button:not(:disabled)");
    if (!button) return;
    e.preventDefault();
    button.focus({ preventScroll: true });
    next?.scrollIntoView({ block: "nearest" });
  }
</script>

{#if dict.status === "error"}
  <Group plain>
    <EmptyState icon="warning" title={t("settings.dict.models.error")} desc={t("settings.dict.models.errorDesc")}>
      <Button variant="primary" icon="refresh" onclick={() => dict.load()}>{t("common.retry")}</Button>
    </EmptyState>
  </Group>
{:else if dict.status === "loading" || !placed}
  <SkeletonRows rows={3} />
  <SkeletonRows rows={4} />
{:else if dict.models.length === 0}
  <Group plain>
    <EmptyState icon="archive" title={t("settings.dict.models.empty")} desc={t("settings.dict.models.emptyDesc")}>
      <Button variant="secondary" icon="refresh" onclick={() => dict.load()}>{t("common.retry")}</Button>
    </EmptyState>
  </Group>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions (arrow keys only move focus between its buttons) -->
  <div class="page" onkeydown={onListKey}>
    {#if settings.message("dictation.model")}
      <p class="err" role="alert"><Ico name="warning" size={14} />{settings.message("dictation.model")}</p>
    {/if}
    {#if !searching}
      {#if mine.length > 0}
        <Group title={t("settings.dict.models.mine")} desc={used.bytes > 0 ? t("settings.dict.models.disk", { size: size(used.bytes) }) : undefined}>
          {#snippet aside()}<Button variant="ghost" size="sm" onclick={openFolder}>{t("settings.dict.models.folder")}</Button>{/snippet}
          <ul class="list">{#each mine as id (id)}<ModelItem model={byId(id)} />{/each}</ul>
        </Group>
      {/if}
      {#if advice.length > 0}
        <Group title={t("settings.dict.advice")} desc={adviceDesc}>
          <ul class="list">{#each advice as a (a.model.id)}<ModelItem model={a.model} advice={a.role} />{/each}</ul>
        </Group>
      {/if}
    {/if}

    <section class="more" class:more--first={searching || (mine.length === 0 && advice.length === 0)}>
      <h2 class="more__title group__title">{searching ? t("settings.dict.models.count", { n: list.length }) : t("settings.dict.models.more")}</h2>
      <div class="tools">
        <div class="tools__search"><SearchField bind:value={text} placeholder={t("settings.dict.filter.search")} /></div>
        <div class="tools__dd"><Dropdown options={languages} value={shownLanguage} onChange={(v) => (language = v)} ariaLabel={t("settings.dict.filter.language")} /></div>
        <div class="tools__dd"><Dropdown options={sorts} value={sort} onChange={(v) => (sort = v as ModelSort)} ariaLabel={t("settings.dict.sort")} /></div>
        <button type="button" class="chip" class:chip--on={streaming} aria-pressed={streaming} title={t("settings.dict.tag.streaming.desc")} onclick={() => (streaming = !streaming)}>{t("settings.dict.filter.streaming")}</button>
      </div>
      <Group>
        {#if list.length === 0}
          <div class="none">
            <EmptyState compact icon="search" title={t("settings.dict.models.none")} desc={t("settings.dict.models.noneDesc")}>
              <Button variant="secondary" size="sm" onclick={reset}>{t("settings.dict.filter.reset")}</Button>
            </EmptyState>
          </div>
        {:else}
          <ul class="list" aria-label={t("settings.dict.models.more")}>
            {#each shown as model (model.id)}<ModelItem {model} rating={sort === "accuracy" || sort === "speed" ? sort : undefined} />{/each}
          </ul>
        {/if}
        {#if list.length > FIRST}
          <div class="rest">
            <Button variant="ghost" size="sm" aria-expanded={all} onclick={() => (all = !all)}>{t(all ? "settings.dict.models.less" : "settings.dict.models.all", { n: list.length })}</Button>
          </div>
        {/if}
      </Group>
      <p class="sr" role="status">{searching ? t("settings.dict.models.count", { n: list.length }) : ""}</p>
    </section>
    {#if !searching && (mine.length > 0 || settings.value?.dictation.enabled)}<Performance />{/if}
  </div>
{/if}

<style>
  .list {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
  }
  .more {
    margin-top: 28px;
  }
  .more--first {
    margin-top: 0;
  }
  .more__title {
    margin: 0 0 8px;
    padding: 0 16px;
    color: var(--color-ink);
    font-size: var(--text-panel);
    font-weight: 600;
    letter-spacing: -0.005em;
    line-height: var(--text-panel--line-height);
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 8px;
  }
  .tools__search {
    flex: 1 1 180px;
    min-width: 0;
  }
  .tools__dd {
    flex: 0 1 160px;
    min-width: 0;
  }
  /* Filter pill: the chosen one inverts to ink, like the shelf's pills. */
  .chip {
    height: var(--h-lg);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .chip:hover {
    background: var(--color-hover);
    color: var(--color-ink);
  }
  .chip:active {
    background: var(--color-selected);
  }
  .chip--on,
  .chip--on:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .rest {
    padding: 4px 0 4px 2px;
  }
  .none {
    padding: 12px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .err {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 16px 12px;
    font-size: var(--text-secondary);
    font-weight: 600;
  }
</style>
