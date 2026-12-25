<script lang="ts">
  // Dictation, once there is a model: on/off with the model and the keys (both lead to their own
  // pages), what it listens to, what is seen and heard while speaking, what happens to the text.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { DictationInsert, DictationLive, DictationOverlayPosition } from "$lib/ipc/types";
  import { withCurrent } from "../logic";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import Group from "../ui/Group.svelte";
  import MacAccess from "../ui/MacAccess.svelte";
  import KeysLink from "../ui/KeysLink.svelte";
  import LinkRow from "../ui/LinkRow.svelte";
  import Row from "../ui/Row.svelte";
  import { dict, langTitle } from "./dict.svelte";
  import { catalogLanguages, triggerParts } from "./logic";
  import ModelActions from "./ModelActions.svelte";
  import ModelProgress from "./ModelProgress.svelte";
  import NumberRow from "./NumberRow.svelte";
  import Microphone from "./Microphone.svelte";
  import TryIt, { type TryPhase } from "./TryIt.svelte";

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

  const modelError = $derived(engine?.state === "error" ? t("settings.dict.error.model_failed") : settings.message("dictation.model"));

  // ── choices ──
  const lives = $derived((["off", "preview", "type"] as DictationLive[]).map((v) => ({ value: v, label: t(`settings.dict.live.${v}`) })));
  const overlays = $derived((["bottom", "top", "hidden"] as DictationOverlayPosition[]).map((v) => ({ value: v, label: t(`settings.dict.overlay.${v}`) })));
  const inserts = $derived((["auto", "paste", "type"] as DictationInsert[]).map((v) => ({ value: v, label: t(`settings.dict.insert.${v}`) })));
  const languages = $derived.by(() => {
    const codes = dict.active?.languages ?? catalogLanguages(dict.models).slice(0, 25);
    return withCurrent([{ value: "auto", label: t("settings.dict.language.auto") }, ...codes.map((c) => ({ value: c, label: langTitle(c) }))], d.language, langTitle);
  });
</script>

{#snippet toggle(key: "muteAudio" | "sounds" | "history" | "restoreClipboard" | "trailingSpace")}
  <Row label={t(`settings.dict.${key}`)} desc={t(`settings.dict.${key}.desc`)} error={settings.message(`dictation.${key}`)}>
    {#snippet control(ids)}
      <Toggle checked={d[key]} onChange={(v) => settings.set(`dictation.${key}`, v)} ariaLabel={t(`settings.dict.${key}`)} describedby={ids.describedby} />
    {/snippet}
  </Row>
{/snippet}

<MacAccess need={["microphone", "accessibility"]} missing />

<Group>
  <Row label={t("settings.dict.enabled")} desc={t(d.enabled ? "settings.dict.enabled.on" : coming ? "settings.dict.enabled.soon" : "settings.dict.enabled.off")} error={settings.message("dictation.enabled")}>
    {#snippet control(ids)}
      <Toggle checked={d.enabled} disabled={!!coming && !d.enabled} onChange={(v) => settings.set("dictation.enabled", v)} ariaLabel={t("settings.dict.enabled")} describedby={ids.describedby} />
    {/snippet}
  </Row>
  {#if coming || missing || modelError}
    <Row label={t("settings.dict.engine")} desc={modelDesc} error={modelError}>
      {#snippet control()}
        {#if coming}
          <ModelActions model={coming} begin />
        {:else}
          <Button variant="primary" size="sm" onclick={() => nav.follow({ section: "models" })}>{t("settings.dict.engine.choose")}</Button>
        {/if}
      {/snippet}
      {#if coming}<ModelProgress model={coming} />{/if}
    </Row>
  {:else}
    <LinkRow label={t("settings.dict.engine")} desc={engine?.state === "ready" && engine.gpuFallback ? t("settings.dict.engine.fallback") : null} to={{ section: "models" }}>{modelDesc}</LinkRow>
  {/if}
  <KeysLink group="settings.section.dictation" chords={d.triggers.map((x) => triggerParts(x.input).map((p) => ("key" in p ? t(p.key) : p.text)))} />
</Group>

<Group title={t("settings.dict.check")}>
  <Microphone busy={trying} />
  <Row label={t("settings.dict.language")} desc={t("settings.dict.language.desc")} error={settings.message("dictation.language")}>
    {#snippet control(ids)}
      <Dropdown options={languages} value={d.language} onChange={(v) => settings.set("dictation.language", v)} ariaLabel={t("settings.dict.language")} describedby={ids.describedby} />
    {/snippet}
  </Row>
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
  {@render toggle("muteAudio")}
  {@render toggle("sounds")}
  <NumberRow field="silenceStopSec" />
  <NumberRow field="maxMinutes" />
</Group>

<Group title={t("settings.dict.result")}>
  <Row label={t("settings.dict.insert")} desc={t(`settings.dict.insert.${d.insert}.desc`)} error={settings.message("dictation.insert")}>
    {#snippet control(ids)}
      <Dropdown options={inserts} value={d.insert} onChange={(v) => settings.set("dictation.insert", v)} ariaLabel={t("settings.dict.insert")} describedby={ids.describedby} />
    {/snippet}
  </Row>
  {#if d.insert !== "type"}{@render toggle("restoreClipboard")}{/if}
  {@render toggle("trailingSpace")}
  {@render toggle("history")}
</Group>
