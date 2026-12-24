<script lang="ts">
  // Dictation → Main: on/off, the model and where it runs, keys, microphone, "try it", how the
  // text gets into the app, and the rarely needed rest under "Advanced".
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationEngineLoad, dictationEngineUnload } from "$lib/ipc/commands";
  import type { DictationInsert, DictationLive, DictationOverlayPosition } from "$lib/ipc/types";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import Advanced from "./Advanced.svelte";
  import { dict } from "./dict.svelte";
  import type { DictTab } from "./logic";
  import Microphone from "./Microphone.svelte";
  import Triggers from "./Triggers.svelte";
  import TryIt, { type TryPhase } from "./TryIt.svelte";

  let { goTo }: { goTo: (tab: DictTab) => void } = $props();
  const d = $derived(settings.value!.dictation);
  let tryPhase = $state<TryPhase>("idle");
  const trying = $derived(tryPhase === "starting" || tryPhase === "listening" || tryPhase === "working");

  // ── model row ──
  const modelsKnown = $derived(dict.status === "ready");
  const missing = $derived(modelsKnown && !dict.activeReady);
  const engine = $derived(dict.engine && dict.engine.model === dict.activeId ? dict.engine : null);
  const inMemory = $derived(engine?.state === "ready");
  const modelDesc = $derived.by(() => {
    if (!modelsKnown) return t(dict.status === "error" ? "settings.dict.models.error" : "common.loading");
    if (missing) {
      const s = dict.stateOf(dict.activeId);
      return t(s === "downloading" || s === "verifying" || s === "paused" ? "settings.dict.engine.downloading" : "settings.dict.engine.noModel");
    }
    if (engine?.state === "loading") return t("settings.dict.engine.loading");
    if (engine?.state === "ready") {
      if (engine.device !== "gpu") return t("settings.dict.engine.cpu");
      return engine.gpuName ? t("settings.dict.engine.gpu", { name: engine.gpuName }) : t("settings.dict.engine.gpuUnnamed");
    }
    return t(d.preload ? "settings.dict.engine.preload" : "settings.dict.engine.unloaded");
  });

  let switching = $state(false);
  async function toggleEngine() {
    switching = true;
    try {
      if (inMemory) await dictationEngineUnload();
      else await dictationEngineLoad();
    } catch {
      toasts.show({ message: t("settings.dict.error.model_failed"), icon: "warning" });
    } finally {
      switching = false;
    }
  }

  // ── choices ──
  const lives = $derived((["off", "preview", "type"] as DictationLive[]).map((v) => ({ value: v, label: t(`settings.dict.live.${v}`) })));
  const inserts = $derived((["auto", "paste", "type"] as DictationInsert[]).map((v) => ({ value: v, label: t(`settings.dict.insert.${v}`) })));
  const overlays = $derived((["bottom", "top", "hidden"] as DictationOverlayPosition[]).map((v) => ({ value: v, label: t(`settings.dict.overlay.${v}`) })));
  const toggles = $derived([
    "trailingSpace",
    ...(d.insert === "type" ? [] : ["restoreClipboard" as const]),
    "history",
    "sounds",
    "muteAudio",
  ] as const);
</script>

<Group>
  <Row label={t("settings.dict.enabled")} desc={t(d.enabled ? "settings.dict.enabled.on" : "settings.dict.enabled.off")} icon="mic" error={settings.message("dictation.enabled")}>
    {#snippet control(ids)}
      <Toggle checked={d.enabled} onChange={(v) => settings.set("dictation.enabled", v)} ariaLabel={t("settings.dict.enabled")} describedby={ids.describedby} />
    {/snippet}
  </Row>
  <Row
    label={dict.active?.name || (!modelsKnown && dict.activeId) || t("settings.dict.engine.none")}
    desc={modelDesc}
    icon="cpu"
    error={engine?.state === "error" ? t("settings.dict.error.model_failed") : settings.message("dictation.model")}
    note={inMemory && engine?.gpuFallback ? t("settings.dict.engine.fallback") : null}
  >
    {#snippet control()}
      {#if modelsKnown && !missing}
        <Button variant="ghost" size="sm" loading={switching || engine?.state === "loading"} onclick={toggleEngine}>
          {t(inMemory ? "settings.dict.engine.unload" : "settings.dict.engine.load")}
        </Button>
      {/if}
      <Button variant={missing ? "primary" : "secondary"} size="sm" onclick={() => goTo("models")}>{t(missing ? "settings.dict.engine.choose" : "settings.dict.engine.change")}</Button>
    {/snippet}
  </Row>
</Group>

<Group title={t("settings.dict.triggers")} desc={t("settings.dict.triggers.desc")}>
  <Triggers />
</Group>

<Group title={t("settings.dict.check")}>
  <Microphone busy={trying} />
  <Row label={t("settings.dict.try")} desc={t("settings.dict.try.desc")} stack>
    {#snippet control()}
      <TryIt disabled={!dict.activeReady} disabledHint={t("settings.dict.try.needModel")} onPhase={(p) => (tryPhase = p)} />
    {/snippet}
  </Row>
</Group>

<Group title={t("settings.dict.behavior")}>
  <Row label={t("settings.dict.live")} desc={t(`settings.dict.live.${d.live}.desc`)} error={settings.message("dictation.live")} stack>
    {#snippet control(ids)}
      <SegmentedControl options={lives} value={d.live} onChange={(v) => settings.set("dictation.live", v)} ariaLabel={t("settings.dict.live")} describedby={ids.describedby} />
    {/snippet}
  </Row>
  <Row label={t("settings.dict.insert")} desc={t(`settings.dict.insert.${d.insert}.desc`)} error={settings.message("dictation.insert")}>
    {#snippet control(ids)}
      <div class="w-dd">
        <Dropdown options={inserts} value={d.insert} onChange={(v) => settings.set("dictation.insert", v)} ariaLabel={t("settings.dict.insert")} describedby={ids.describedby} />
      </div>
    {/snippet}
  </Row>
  <Row label={t("settings.dict.overlay")} desc={t("settings.dict.overlay.desc")} error={settings.message("dictation.overlay")}>
    {#snippet control(ids)}
      <div class="w-dd">
        <Dropdown options={overlays} value={d.overlay} onChange={(v) => settings.set("dictation.overlay", v)} ariaLabel={t("settings.dict.overlay")} describedby={ids.describedby} />
      </div>
    {/snippet}
  </Row>
  {#each toggles as key (key)}
    <Row label={t(`settings.dict.${key}`)} desc={t(`settings.dict.${key}.desc`)} error={settings.message(`dictation.${key}`)}>
      {#snippet control(ids)}
        <Toggle checked={d[key]} onChange={(v) => settings.set(`dictation.${key}`, v)} ariaLabel={t(`settings.dict.${key}`)} describedby={ids.describedby} />
      {/snippet}
    </Row>
  {/each}
</Group>

<Advanced />

<style>
  .w-dd {
    width: 240px;
    max-width: 100%;
  }
</style>
