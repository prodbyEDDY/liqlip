<script lang="ts">
  // Dictation → Main: on/off, the model, keys, microphone and "try it", what is seen and heard
  // while speaking; the rest — how the text gets into the app, limits, memory — is folded.
  import Button from "$lib/components/Button.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { DictationLive, DictationOverlayPosition } from "$lib/ipc/types";
  import { settings } from "../settings.svelte";
  import Group from "../ui/Group.svelte";
  import HotkeyRow from "../ui/HotkeyRow.svelte";
  import Row from "../ui/Row.svelte";
  import Advanced from "./Advanced.svelte";
  import { dict } from "./dict.svelte";
  import type { DictTab } from "./logic";
  import ModelActions from "./ModelActions.svelte";
  import ModelProgress from "./ModelProgress.svelte";
  import Microphone from "./Microphone.svelte";
  import Triggers from "./Triggers.svelte";
  import TryIt, { type TryPhase } from "./TryIt.svelte";

  let { goTo }: { goTo: (tab: DictTab) => void } = $props();
  const d = $derived(settings.value!.dictation);
  let tryPhase = $state<TryPhase>("idle");
  const trying = $derived(tryPhase === "starting" || tryPhase === "listening" || tryPhase === "working");

  // ── the model ── the one in use, or the one dictation is waiting for
  const modelsKnown = $derived(dict.status === "ready");
  const coming = $derived(dict.models.find((m) => m.id === dict.starting));
  const missing = $derived(modelsKnown && !dict.activeReady);
  const engine = $derived(dict.engine && dict.engine.model === dict.activeId ? dict.engine : null);
  const modelDesc = $derived(
    !modelsKnown
      ? t(dict.status === "error" ? "settings.dict.models.error" : "common.loading")
      : coming
        ? coming.name
        : missing
          ? t(dict.active ? "settings.dict.engine.downloading" : "settings.dict.engine.noModel")
          : engine?.state === "loading"
            ? t("settings.dict.engine.loading", { name: dict.active!.name })
            : dict.active!.name,
  );

  // ── choices ──
  const lives = $derived((["off", "preview", "type"] as DictationLive[]).map((v) => ({ value: v, label: t(`settings.dict.live.${v}`) })));
  const overlays = $derived((["bottom", "top", "hidden"] as DictationOverlayPosition[]).map((v) => ({ value: v, label: t(`settings.dict.overlay.${v}`) })));
  const toggles = ["muteAudio", "sounds", "history"] as const;
</script>

<Group>
  <Row label={t("settings.dict.enabled")} desc={t(d.enabled ? "settings.dict.enabled.on" : coming ? "settings.dict.enabled.soon" : "settings.dict.enabled.off")} error={settings.message("dictation.enabled")}>
    {#snippet control(ids)}
      <Toggle checked={d.enabled} disabled={!!coming && !d.enabled} onChange={(v) => settings.set("dictation.enabled", v)} ariaLabel={t("settings.dict.enabled")} describedby={ids.describedby} />
    {/snippet}
  </Row>
  <Row
    label={t("settings.dict.engine")}
    desc={modelDesc}
    error={engine?.state === "error" ? t("settings.dict.error.model_failed") : settings.message("dictation.model")}
    note={engine?.state === "ready" && engine.gpuFallback ? t("settings.dict.engine.fallback") : null}
  >
    {#snippet control()}
      {#if coming}
        <ModelActions model={coming} begin />
      {:else}
        <Button variant={missing ? "primary" : "secondary"} size="sm" onclick={() => goTo("models")}>{t(missing ? "settings.dict.engine.choose" : "settings.dict.engine.change")}</Button>
      {/if}
    {/snippet}
    {#if coming}<ModelProgress model={coming} />{/if}
  </Row>
</Group>

<Group title={t("settings.dict.triggers")} desc={t("settings.dict.triggers.desc")}>
  <Triggers />
  <HotkeyRow action="dictationLast" />
</Group>

<Group title={t("settings.dict.check")}>
  <Microphone busy={trying} />
  <TryIt blocked={dict.activeReady ? null : t(coming ? "settings.dict.setup.wait" : "settings.dict.try.needModel")} onPhase={(p) => (tryPhase = p)} />
</Group>

<Group title={t("settings.dict.behavior")}>
  <Row label={t("settings.dict.live")} desc={t(`settings.dict.live.${d.live}.desc`)} error={settings.message("dictation.live")}>
    {#snippet control(ids)}
      <SegmentedControl options={lives} value={d.live} onChange={(v) => settings.set("dictation.live", v)} ariaLabel={t("settings.dict.live")} describedby={ids.describedby} full={false} />
    {/snippet}
  </Row>
  <Row label={t("settings.dict.overlay")} desc={t("settings.dict.overlay.desc")} error={settings.message("dictation.overlay")}>
    {#snippet control(ids)}
      <SegmentedControl options={overlays} value={d.overlay} onChange={(v) => settings.set("dictation.overlay", v)} ariaLabel={t("settings.dict.overlay")} describedby={ids.describedby} full={false} />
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
