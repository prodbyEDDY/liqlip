<script lang="ts">
  // Settings → Dictation (docs/dictation.md §8). Until there is a model it is one question with
  // one large answer (`Advice`); a switch that could not work yet is not shown. Models, text rules
  // and AI cleanup are pages of their own.
  import { onMount } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import SkeletonRows from "../ui/SkeletonRows.svelte";
  import Advice from "./Advice.svelte";
  import { dict } from "./dict.svelte";
  import Main from "./Main.svelte";

  onMount(() => dict.open());

  const enabled = $derived(settings.value!.dictation.enabled);
  /** Nothing to dictate with and nothing on its way. */
  const fresh = $derived(!enabled && !dict.activeReady && dict.starting === "");
</script>

{#if dict.status === "loading" && !enabled}
  <SkeletonRows rows={3} title={false} />
  <SkeletonRows rows={2} />
{:else if fresh}
  <p class="intro">{t("settings.dict.setup.model.desc")}</p>
  <Advice />
  {#if dict.models.length > 0}
    <div class="all"><Button variant="ghost" size="sm" onclick={() => nav.follow({ section: "models" })}>{t("settings.dict.setup.all", { n: dict.models.length })}</Button></div>
  {/if}
{:else}
  <Main />
{/if}

<style>
  .intro {
    max-width: 62ch;
    margin: 14px 22px 18px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.55;
    text-wrap: pretty;
  }
  .all {
    margin: 12px 0 0 -4px;
  }
</style>
