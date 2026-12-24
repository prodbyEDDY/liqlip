<script lang="ts">
  // Settings → Dictation (docs/dictation.md §8): four pages — Main (or the first-run setup until
  // a model is chosen), Models, Text, Claude. `?tab=` opens a page in the browser preview.
  import { onMount, tick } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { settings } from "../settings.svelte";
  import { resolveSection } from "../logic";
  import Group from "../ui/Group.svelte";
  import SkeletonRows from "../ui/SkeletonRows.svelte";
  import Claude from "./Claude.svelte";
  import { dict } from "./dict.svelte";
  import { DICT_TABS, type DictTab } from "./logic";
  import Main from "./Main.svelte";
  import Models from "./Models.svelte";
  import Setup from "./Setup.svelte";
  import Tabs from "./Tabs.svelte";
  import TextRules from "./TextRules.svelte";

  const uid = $props.id();
  let tab = $state<DictTab>(resolveSection(new URLSearchParams(location.search).get("tab"), DICT_TABS) ?? "main");
  let panel = $state<HTMLElement>();

  onMount(() => {
    dict.open();
    return () => setParam(null);
  });

  function setParam(value: string | null) {
    const url = new URL(location.href);
    if (value) url.searchParams.set("tab", value);
    else url.searchParams.delete("tab");
    history.replaceState(history.state, "", url);
  }

  function go(next: DictTab) {
    tab = next;
    setParam(next === "main" ? null : next);
  }

  /** From a link inside a page: the page changes under the focus, so move it to the tab. */
  async function goTo(next: DictTab) {
    go(next);
    await tick();
    document.getElementById(`${uid}-${next}`)?.focus({ preventScroll: true });
    panel?.closest("main")?.scrollTo({ top: 0 });
  }

  const enabled = $derived(settings.value!.dictation.enabled);
  // Once started, the setup stays until it is finished or skipped, even when its model is ready.
  $effect(() => {
    if (dict.status === "ready" && !dict.setup && !enabled && !dict.activeReady) dict.setup = { step: "model", chosen: "" };
  });
</script>

<Tabs tabs={DICT_TABS.map((key) => ({ key, label: t(`settings.dict.tab.${key}`) }))} value={tab} onChange={go} ariaLabel={t("settings.dict.tabs")} panel={uid} />

<div id={uid} role="tabpanel" aria-labelledby="{uid}-{tab}" bind:this={panel}>
  {#key tab}
    <div class="page">
      {#if tab === "main"}
        {#if dict.status === "loading" && !enabled}
          <SkeletonRows rows={3} />
          <SkeletonRows rows={2} />
        {:else if dict.status === "error" && !enabled && !dict.activeId}
          <!-- No model and no list to choose from: a switch would do nothing. -->
          <Group plain>
            <EmptyState icon="warning" title={t("settings.dict.models.error")} desc={t("settings.dict.models.errorDesc")}>
              <Button variant="primary" icon="refresh" onclick={() => dict.load()}>{t("common.retry")}</Button>
            </EmptyState>
          </Group>
        {:else if dict.setup && !enabled}
          <Setup {goTo} />
        {:else}
          <Main {goTo} />
        {/if}
      {:else if tab === "models"}
        <Models />
      {:else if tab === "text"}
        <TextRules {goTo} />
      {:else}
        <Claude />
      {/if}
    </div>
  {/key}
</div>

<style>
  .page {
    animation: page-in var(--dur-base) var(--ease-out-soft);
  }
  @keyframes page-in {
    from {
      opacity: 0;
    }
  }
</style>
