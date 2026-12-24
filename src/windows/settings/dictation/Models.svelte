<script lang="ts">
  // The catalog: search, filters and sorting over 80–90 models. Cards subscribe to their own
  // progress only (dict.svelte.ts), the list itself changes with the filters.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import SearchField from "$lib/components/SearchField.svelte";
  import Skeleton from "$lib/components/Skeleton.svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { dictationModelsFolder } from "$lib/ipc/commands";
  import type { SttFamily } from "$lib/ipc/types";
  import Group from "../ui/Group.svelte";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import { dict, langName, langTitle } from "./dict.svelte";
  import { size } from "./format";
  import { catalogLanguages, diskUse, filterActive, filterModels, MODEL_SORTS, NO_FILTER, sortModels, type ModelFilter, type ModelSort } from "./logic";
  import ModelItem from "./ModelItem.svelte";

  let filter = $state<ModelFilter>({ ...NO_FILTER });
  let sort = $state<ModelSort>("recommended");

  const shown = $derived(sortModels(filterModels(dict.models, filter, dict.stateOf, langName), sort, getLocale()));
  const used = $derived(diskUse(dict.models, dict.stateOf, dict.receivedOf));
  const filtered = $derived(filterActive(filter));

  const languages = $derived([{ value: "", label: t("settings.dict.filter.anyLanguage") }, ...catalogLanguages(dict.models).map((c) => ({ value: c, label: langTitle(c) }))]);
  const FAMILY_NAMES: Record<SttFamily, string> = {
    parakeet: "Parakeet",
    gigaam: "GigaAM",
    whisper: "Whisper",
    nemotron: "Nemotron",
    canary: "Canary",
    sensevoice: "SenseVoice",
    moonshine: "Moonshine",
    zipformer: "Zipformer",
    fastconformer: "FastConformer",
    qwen: "Qwen",
    cohere: "Cohere",
    tinyasr: "TinyASR",
    other: "",
  };
  const families = $derived([
    { value: "", label: t("settings.dict.filter.anyFamily") },
    ...[...new Set(dict.models.map((m) => m.family))].map((f) => ({ value: f, label: FAMILY_NAMES[f] || t("settings.dict.filter.otherFamily") })),
  ]);
  const chips = ["downloaded", "streaming", "gpu"] as const;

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
{:else}
  <div class="tools">
    <div class="tools__row">
      <div class="tools__search">
        <SearchField bind:value={filter.text} placeholder={t("settings.dict.filter.search")} disabled={dict.status === "loading"} />
      </div>
      <div class="tools__dd">
        <Dropdown options={languages} value={filter.language} onChange={(v) => (filter.language = v)} ariaLabel={t("settings.dict.filter.language")} disabled={dict.status === "loading"} />
      </div>
      <div class="tools__dd">
        <Dropdown options={families} value={filter.family} onChange={(v) => (filter.family = v as SttFamily | "")} ariaLabel={t("settings.dict.filter.family")} disabled={dict.status === "loading"} />
      </div>
    </div>
    <div class="tools__row">
      <div class="chips" role="group" aria-label={t("settings.dict.filter.label")}>
        {#each chips as c (c)}
          <button type="button" class="chip" class:chip--on={filter[c]} aria-pressed={filter[c]} onclick={() => (filter[c] = !filter[c])}>{t(`settings.dict.filter.${c}`)}</button>
        {/each}
      </div>
      <div class="tools__sort">
        <Dropdown
          options={MODEL_SORTS.map((v) => ({ value: v, label: t(`settings.dict.sort.${v}`) }))}
          value={sort}
          onChange={(v) => (sort = v as ModelSort)}
          ariaLabel={t("settings.dict.sort")}
          disabled={dict.status === "loading"}
        />
      </div>
    </div>
  </div>

  <div class="foot">
    <span class="foot__text" aria-live="polite">
      {#if dict.status === "ready"}
        {t("settings.dict.models.count", { n: shown.length, total: dict.models.length })}
        <span class="foot__sub">{used.bytes > 0 ? t("settings.dict.models.disk", { size: size(used.bytes) }) : t("settings.dict.models.diskEmpty")}</span>
      {/if}
    </span>
    <Button variant="ghost" size="sm" icon="folderOpen" onclick={openFolder}>{t("settings.dict.models.folder")}</Button>
  </div>

  {#if settings.message("dictation.model")}
    <p class="err" role="alert"><Ico name="warning" size={14} />{settings.message("dictation.model")}</p>
  {/if}

  <Group>
    {#if dict.status === "loading"}
      <div class="sk" aria-hidden="true">
        {#each [0, 1, 2, 3, 4] as i (i)}
          <div class="sk__item">
            <div class="sk__head"><Skeleton width="{34 - i * 3}%" height="13px" /><Skeleton width="96px" height="32px" circle /></div>
            <Skeleton width="62%" height="11px" />
            <Skeleton width="78%" height="11px" />
          </div>
        {/each}
      </div>
    {:else if shown.length === 0}
      <div class="none">
        {#if filtered}
          <EmptyState compact icon="search" title={t("settings.dict.models.none")} desc={t("settings.dict.models.noneDesc")}>
            <Button variant="secondary" size="sm" icon="x" onclick={() => (filter = { ...NO_FILTER })}>{t("settings.dict.filter.reset")}</Button>
          </EmptyState>
        {:else}
          <EmptyState compact icon="archive" title={t("settings.dict.models.empty")} desc={t("settings.dict.models.emptyDesc")}>
            <Button variant="secondary" size="sm" icon="refresh" onclick={() => dict.load()}>{t("common.retry")}</Button>
          </EmptyState>
        {/if}
      </div>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow keys only move focus between its buttons) -->
      <ul class="list" aria-label={t("settings.dict.tab.models")} onkeydown={onListKey}>
        {#each shown as model (model.id)}<ModelItem {model} />{/each}
      </ul>
    {/if}
  </Group>
{/if}

<style>
  .tools {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 12px;
  }
  .tools__row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .tools__search {
    flex: 1 1 200px;
    min-width: 0;
  }
  .tools__dd {
    flex: 0 1 172px;
    min-width: 0;
  }
  .tools__sort {
    flex: 0 1 200px;
    min-width: 0;
    margin-left: auto;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  /* Filter pills: the chosen one inverts to ink, like the shelf's pills. */
  .chip {
    height: var(--h-md);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition:
      background-color var(--dur-fast) var(--ease-out-soft),
      color var(--dur-fast) var(--ease-out-soft);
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
  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
  }
  .none {
    padding: 12px;
  }
  .sk__item {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px 12px 14px;
  }
  .sk__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 16px;
    margin-bottom: 4px;
    padding: 0 0 0 4px;
  }
  .foot__text {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
  }
  .foot__sub {
    color: var(--color-ink-3);
  }
  .err {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 4px 12px;
    font-size: var(--text-secondary);
    font-weight: 600;
  }
</style>
