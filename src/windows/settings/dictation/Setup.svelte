<script lang="ts">
  // The first run of the section, in place of a switch that could not work yet: a model → a key →
  // try it → turn on. The download goes on while the next steps are done.
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import { dict, type SetupStep } from "./dict.svelte";
  import { percent, starterModels, triggerParts, type DictTab } from "./logic";
  import ModelActions from "./ModelActions.svelte";
  import ModelItem from "./ModelItem.svelte";
  import ModelProgress from "./ModelProgress.svelte";
  import Triggers from "./Triggers.svelte";
  import TryIt from "./TryIt.svelte";

  let { goTo }: { goTo: (tab: DictTab) => void } = $props();
  const STEPS: readonly SetupStep[] = ["model", "key", "try"];
  const setup = $derived(dict.setup!);
  const index = $derived(STEPS.indexOf(setup.step));
  const d = $derived(settings.value!.dictation);

  // Chosen once per visit: cards must not trade places while one of them downloads.
  let starters = $state.raw(starterModels(dict.models, getLocale(), dict.stateOf));
  $effect(() => {
    if (starters.length === 0 && dict.models.length > 0) starters = starterModels(dict.models, getLocale(), dict.stateOf);
  });
  const fromLt = $derived(starters.find((m) => m.reused && dict.stateOf(m.id) === "ready"));

  /** The model this setup is about: the one in use, else the one on its way. */
  const current = $derived(dict.activeReady ? dict.active : dict.models.find((m) => m.id === setup.chosen));
  const phase = $derived(current ? dict.stateOf(current.id) : "none");
  const canLeaveModel = $derived(dict.activeReady || phase === "downloading" || phase === "verifying" || phase === "paused");
  let tried = $state(false);
  const keyName = $derived(
    triggerParts(d.triggers[0]?.input ?? "")
      .map((p) => ("key" in p ? t(p.key) : p.text))
      .join(" + "),
  );

  let titleEl = $state<HTMLElement>();
  function step(next: SetupStep) {
    dict.setup = { ...setup, step: next };
    queueMicrotask(() => titleEl?.focus());
  }
  function use(id: string) {
    dict.setup = { step: "key", chosen: id };
    dict.use(id);
    queueMicrotask(() => titleEl?.focus());
  }
  async function finish() {
    settings.set("dictation.enabled", true);
    await settings.idle();
    if (settings.message("dictation.enabled")) return;
    dict.setup = null;
    toasts.show({ message: keyName ? t("settings.dict.setup.doneToast", { key: keyName }) : t("settings.dict.setup.doneToastNoKey"), icon: "check" });
  }
</script>

<div class="setup">
  <div class="meta">
    <span class="count">{t("onboarding.progress", { n: index + 1, total: STEPS.length })}</span>
    <span class="meter" aria-hidden="true"><span style:transform="translateX({((index + 1) / STEPS.length - 1) * 100}%)"></span></span>
  </div>
  <h2 class="title" tabindex="-1" bind:this={titleEl}>{t(`settings.dict.setup.${setup.step}`)}</h2>
  <p class="desc">{setup.step === "model" && fromLt ? t("settings.dict.setup.model.reused", { name: fromLt.name }) : t(`settings.dict.setup.${setup.step}.desc`)}</p>

  {#if setup.step === "model"}
    {#if dict.status === "error" || starters.length === 0}
      <Group plain>
        <EmptyState icon="warning" title={t("settings.dict.models.error")} desc={t("settings.dict.models.errorDesc")}>
          <Button variant="primary" icon="refresh" onclick={() => dict.load()}>{t("common.retry")}</Button>
        </EmptyState>
      </Group>
    {:else}
      <div class="cards">
        {#each starters as model (model.id)}
          <ModelItem {model} starter onUse={use} onDownload={(id) => (dict.setup = { step: "model", chosen: id })} />
        {/each}
      </div>
    {/if}
  {:else if setup.step === "key"}
    <Group><Triggers /></Group>
  {:else}
    <Group plain>
      <TryIt primary={!tried} disabled={!dict.activeReady} disabledHint={t("settings.dict.setup.wait")} onPhase={(p) => (tried ||= p === "done")} />
    </Group>
  {/if}

  {#if setup.step !== "model" && current && phase !== "ready"}
    <div class="wait squircle">
      <div class="wait__head"><span class="wait__name">{current.name}</span><ModelActions model={current} /></div>
      <ModelProgress model={current} />
    </div>
  {/if}

  <footer class="foot">
    {#if setup.step === "model"}
      <Button variant="ghost" icon="layers" onclick={() => goTo("models")}>{t("settings.dict.setup.all", { n: dict.models.length })}</Button>
      <span class="foot__hint" aria-live="polite">{canLeaveModel && phase !== "ready" && current ? t("settings.dict.setup.background", { n: percent(dict.receivedOf(current.id), current.sizeBytes) }) : ""}</span>
      <Button variant="primary" disabled={!canLeaveModel} onclick={() => step("key")}>{t("common.next")}</Button>
    {:else if setup.step === "key"}
      <Button variant="ghost" icon="arrowLeft" onclick={() => step("model")}>{t("common.back")}</Button>
      <span class="foot__hint"></span>
      <Button variant="primary" onclick={() => step("try")}>{t("common.next")}</Button>
    {:else}
      <Button variant="ghost" icon="arrowLeft" onclick={() => step("key")}>{t("common.back")}</Button>
      <span class="foot__hint"></span>
      <Button variant={tried ? "primary" : "secondary"} icon="check" disabled={!dict.activeReady} onclick={finish}>{t("settings.dict.setup.finish")}</Button>
    {/if}
  </footer>
  {#if settings.message("dictation.enabled")}<p class="fail" role="alert">{settings.message("dictation.enabled")}</p>{/if}
</div>

<style>
  .meta {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 4px;
  }
  .count {
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .meter {
    width: 96px;
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-track);
  }
  .meter span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-ink);
    transition: transform var(--dur-move) var(--ease-in-out);
  }
  .title {
    margin: 12px 0 0;
    padding: 0 4px;
    color: var(--color-ink);
    font-size: var(--text-section);
    font-weight: 700;
    line-height: var(--text-section--line-height);
    outline: none;
  }
  .desc {
    margin: 4px 0 16px;
    padding: 0 4px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.55;
    text-wrap: pretty;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(270px, 1fr));
    gap: 8px;
  }
  .wait {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 8px;
    padding: 12px 16px 14px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .wait__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .wait__name {
    font-size: var(--text-row);
    font-weight: 600;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 16px;
  }
  .foot__hint {
    flex: 1 1 auto;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .fail {
    margin: 12px 4px 0;
    font-size: var(--text-secondary);
    font-weight: 600;
  }
</style>
