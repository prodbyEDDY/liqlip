<script lang="ts">
  // Which model to take: one answer, large, and at most two others, each with its reason
  // (`logic.adviseModels`). The way into dictation — the first run of the section and the
  // onboarding: getting a model here also turns dictation on.
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Skeleton from "$lib/components/Skeleton.svelte";
  import { formatCount } from "../logic";
  import Group from "../ui/Group.svelte";
  import { dict, langName, langTitle } from "./dict.svelte";
  import { size } from "./format";
  import { adviseModels, languageSummary, starterModel, type Advice } from "./logic";
  import ModelActions from "./ModelActions.svelte";
  import ModelItem from "./ModelItem.svelte";
  import ModelProgress from "./ModelProgress.svelte";

  /** Only the answer, without the others (the onboarding: a minute, not a choice). */
  let { single = false }: { single?: boolean } = $props();

  // Chosen once per visit: the cards must not trade places while one of them downloads.
  let advice = $state.raw<Advice[]>([]);
  $effect(() => {
    if (advice.length === 0 && dict.status === "ready" && dict.engineKnown) advice = (single ? starterModel : adviseModels)(dict.models, dict.language, dict.machine, dict.stateOf);
  });
  const best = $derived(advice[0]?.model);
  const facts = $derived.by(() => {
    if (!best) return "";
    const { codes, more } = languageSummary(best, dict.language);
    const list = codes.map((c, i) => (i === 0 ? langTitle(c) : langName(c))).join(", ");
    return `${more > 0 ? t("settings.dict.model.languagesMore", { list, n: formatCount(more, getLocale()) }) : list} · ${size(best.sizeBytes)}`;
  });
</script>

{#if dict.status === "error" || (dict.status === "ready" && dict.models.length === 0)}
  <Group plain>
    <EmptyState icon="warning" title={t("settings.dict.models.error")} desc={t("settings.dict.models.errorDesc")}>
      <Button variant="primary" icon="refresh" onclick={() => dict.load()}>{t("common.retry")}</Button>
    </EmptyState>
  </Group>
{:else if !best}
  <div class="best squircle" aria-hidden="true">
    <Skeleton width="38%" height="12px" />
    <Skeleton width="26%" height="18px" />
    <Skeleton width="64%" height="12px" />
    <div class="best__act"><Skeleton width="188px" height="36px" circle /></div>
  </div>
{:else}
  <div class="best squircle">
    <span class="best__why">{t(best.reused ? "settings.dict.advice.here" : advice[0].role === "light" ? "settings.dict.advice.start" : "settings.dict.advice.best")}</span>
    <h2 class="best__name">{best.name}</h2>
    <p class="best__note">{getLocale() === "ru" ? best.noteRu : best.noteEn}</p>
    <p class="best__facts">{facts}</p>
    <ModelProgress model={best} />
    <div class="best__act"><ModelActions model={best} begin primary /></div>
  </div>
  {#if advice.length > 1 && !single}
    <div class="others">
      <Group>
        <ul class="list">
          {#each advice.slice(1) as a (a.model.id)}<ModelItem model={a.model} advice={a.role} begin />{/each}
        </ul>
      </Group>
    </div>
  {/if}
{/if}

<style>
  .best {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 20px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .best__why {
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .best__name {
    margin: 0;
    color: var(--color-ink);
    font-size: var(--text-section);
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: var(--text-section--line-height);
  }
  .best__note,
  .best__facts {
    margin: 0;
    font-size: var(--text-row);
    line-height: var(--text-row--line-height);
    text-wrap: pretty;
  }
  .best__note {
    color: var(--color-ink);
  }
  .best__facts {
    color: var(--color-ink-3);
  }
  .best :global(.line),
  .best :global(.err) {
    margin-top: 10px;
  }
  .best__act {
    margin-top: 12px;
  }
  .others {
    margin-top: 8px;
  }
  .list {
    margin: 0;
    padding: 0;
  }
</style>
