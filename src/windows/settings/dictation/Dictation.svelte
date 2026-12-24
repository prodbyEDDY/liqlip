<script lang="ts">
  // Settings → Dictation (docs/dictation.md §8): four pages — Main, Models, Text, Claude. Until
  // there is a model, Main is one question with one large answer (`Advice`); a switch that could
  // not work yet is not shown. `?tab=` opens a page in the browser preview.
  import { onMount, tick } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import { resolveKey } from "../logic";
  import SkeletonRows from "../ui/SkeletonRows.svelte";
  import Advice from "./Advice.svelte";
  import Claude from "./Claude.svelte";
  import { dict } from "./dict.svelte";
  import { DICT_TABS, type DictTab } from "./logic";
  import Main from "./Main.svelte";
  import Models from "./Models.svelte";
  import Tabs from "./Tabs.svelte";
  import TextRules from "./TextRules.svelte";

  const uid = $props.id();
  const tab = $derived(nav.tab);
  let panel = $state<HTMLElement>();

  onMount(() => {
    const asked = resolveKey(new URLSearchParams(location.search).get("tab"), DICT_TABS);
    if (asked) nav.tab = asked;
    dict.open();
    return () => setParam(null);
  });
  $effect(() => setParam(tab === "main" ? null : tab));

  function setParam(value: string | null) {
    const url = new URL(location.href);
    if (value) url.searchParams.set("tab", value);
    else url.searchParams.delete("tab");
    history.replaceState(history.state, "", url);
  }

  /** From a link inside a page: the page changes under the focus, so move it to the tab. */
  async function goTo(next: DictTab) {
    nav.tab = next;
    await tick();
    document.getElementById(`${uid}-${next}`)?.focus({ preventScroll: true });
    panel?.closest("main")?.scrollTo({ top: 0 });
  }

  const enabled = $derived(settings.value!.dictation.enabled);
  /** Nothing to dictate with and nothing on its way. */
  const fresh = $derived(!enabled && !dict.activeReady && dict.starting === "");
</script>

<Tabs tabs={DICT_TABS.map((key) => ({ key, label: t(`settings.dict.tab.${key}`) }))} value={tab} onChange={(k) => (nav.tab = k)} ariaLabel={t("settings.dict.tabs")} panel={uid} />

<div id={uid} role="tabpanel" aria-labelledby="{uid}-{tab}" bind:this={panel}>
  {#key tab}
    <div class="page">
      {#if tab === "models"}
        <Models />
      {:else if tab === "text"}
        <TextRules {goTo} />
      {:else if tab === "claude"}
        <Claude />
      {:else if dict.status === "loading" && !enabled}
        <SkeletonRows rows={3} title={false} />
        <SkeletonRows rows={2} />
      {:else if fresh}
        <p class="intro">{t("settings.dict.setup.model.desc")}</p>
        <Advice />
        {#if dict.models.length > 0}
          <div class="all"><Button variant="ghost" size="sm" onclick={() => goTo("models")}>{t("settings.dict.setup.all", { n: dict.models.length })}</Button></div>
        {/if}
      {:else}
        <Main {goTo} />
      {/if}
    </div>
  {/key}
</div>

<style>
  .page {
    transition: opacity var(--dur-pop) var(--ease-out);
  }
  @starting-style {
    .page {
      opacity: 0;
    }
  }
  .intro {
    max-width: 62ch;
    margin: 0 4px 16px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.55;
    text-wrap: pretty;
  }
  .all {
    margin: 12px 0 0 -4px;
  }
</style>
