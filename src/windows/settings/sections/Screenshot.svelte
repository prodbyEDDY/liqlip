<script lang="ts">
  // Screenshots (SPEC §9.7, ARCHITECTURE §18.10 `settings.screenshot`) in the order of a shot: the
  // keys (edited on the Keys page), while selecting, after it, the file, the drawing tools.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  // the editor's own reset (`$lib/editor`); the module itself, so no editor component enters this bundle
  import { resetDefaults } from "$lib/editor/defaults";
  import { t } from "$lib/i18n/index.svelte";
  import { pickFolder } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import type { ShotAfterCapture, ShotCorner, ShotFormat } from "$lib/ipc/types";
  import { JPG_QUALITY_PRESETS, jpgQualityValid, SHOT_HOTKEY_ACTIONS, SHOT_TIMEOUT_PRESETS, snippingConflict, withCurrent } from "../logic";
  import FileName from "../screenshot/FileName.svelte";
  import { settings } from "../settings.svelte";
  import { shotStatusStore } from "../shotStatus.svelte";
  import { openFolder, toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import MacAccess from "../ui/MacAccess.svelte";
  import KeysLink from "../ui/KeysLink.svelte";
  import Row from "../ui/Row.svelte";
  import SnippingWarning from "../ui/SnippingWarning.svelte";

  const s = $derived(settings.value!);
  const sh = $derived(s.screenshot);

  $effect(() => shotStatusStore.watch());
  const snipping = $derived(snippingConflict(shotStatusStore.snippingKey, s.hotkeys));

  // ── choices ──
  const formats: { value: ShotFormat; label: string }[] = [
    { value: "png", label: "PNG" },
    { value: "jpg", label: "JPG" },
  ];
  const afterOptions = $derived(
    (["overlay", "editor", "none"] as ShotAfterCapture[]).map((v) => ({ value: v, label: t(`settings.shot.afterCapture.${v}`) })),
  );
  const corners = $derived((["left", "right"] as ShotCorner[]).map((v) => ({ value: v, label: t(`settings.shot.corner.${v}`) })));
  const qualityOptions = $derived(
    withCurrent(
      JPG_QUALITY_PRESETS.map((q) => ({ value: String(q), label: t("settings.shot.quality.value", { n: q }) })),
      String(sh.jpgQuality),
      (v) => t("settings.shot.quality.custom", { n: v }),
    ),
  );
  const timeoutLabel = (sec: number) => (sec === 0 ? t("settings.shot.timeout.never") : t("settings.shot.timeout.seconds", { n: sec }));
  const timeoutOptions = $derived(
    withCurrent(
      SHOT_TIMEOUT_PRESETS.map((v) => ({ value: String(v), label: timeoutLabel(v) })),
      String(sh.timeout),
      (v) => timeoutLabel(Number(v)),
    ),
  );

  // ── folder: the native picker (`pick_folder`) and Explorer (`open_path('shots')`) ──
  let picking = $state(false);
  async function changeFolder() {
    if (picking) return;
    picking = true;
    try {
      const dir = await pickFolder();
      if (dir) settings.set("screenshot.folder", dir);
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      picking = false;
    }
  }

  function resetTools() {
    const done = resetDefaults(); // the editor owns its stored defaults (`$lib/editor`)
    toasts.show({ message: t(done ? "settings.shot.editor.resetDone" : "settings.shot.editor.resetNothing"), icon: done ? "check" : "info" });
  }
</script>

{#snippet toggle(key: "quick" | "copy" | "save" | "magnifier" | "dimensions" | "sound", desc: string | null = null)}
  <Row label={t(`settings.shot.${key}`)} {desc} error={settings.message(`screenshot.${key}`)}>
    {#snippet control(ids)}
      <Toggle describedby={ids.describedby} checked={sh[key]} onChange={(v) => settings.set(`screenshot.${key}`, v)} ariaLabel={t(`settings.shot.${key}`)} />
    {/snippet}
  </Row>
{/snippet}

<MacAccess need={["screen"]} missing />

<Group>
  {#if snipping}<SnippingWarning />{/if}
  <KeysLink group="settings.section.screenshot" actions={SHOT_HOTKEY_ACTIONS} />
</Group>

<Group title={t("capture.v12.settings.selecting")}>
  {@render toggle("quick", t("settings.shot.quick.desc"))}
  {@render toggle("magnifier", t("settings.shot.magnifier.desc"))}
  {@render toggle("dimensions")}
  {@render toggle("sound")}
</Group>

<Group title={t("settings.shot.after")}>
  {@render toggle("copy")}
  <Row label={t("settings.shot.afterCapture")} desc={t(`settings.shot.afterCapture.${sh.afterCapture}.desc`)} error={settings.message("screenshot.afterCapture")}>
    {#snippet control(ids)}
      <SegmentedControl
        describedby={ids.describedby}
        options={afterOptions}
        value={sh.afterCapture}
        onChange={(v) => settings.set("screenshot.afterCapture", v)}
        ariaLabel={t("settings.shot.afterCapture")}
        full={false}
      />
    {/snippet}
  </Row>
  {#if sh.afterCapture === "overlay"}
    <Row label={t("settings.shot.corner")} error={settings.message("screenshot.corner")}>
      {#snippet control(ids)}
        <SegmentedControl
          describedby={ids.describedby}
          options={corners}
          value={sh.corner}
          onChange={(v) => settings.set("screenshot.corner", v)}
          ariaLabel={t("settings.shot.corner")}
          full={false}
        />
      {/snippet}
    </Row>
    <Row label={t("settings.shot.timeout")} error={settings.message("screenshot.timeout")}>
      {#snippet control(ids)}
        <Dropdown
          describedby={ids.describedby}
          options={timeoutOptions}
          value={String(sh.timeout)}
          onChange={(v) => settings.set("screenshot.timeout", Number(v))}
          ariaLabel={t("settings.shot.timeout")}
        />
      {/snippet}
    </Row>
  {/if}
</Group>

<Group title={t("settings.shot.file")}>
  {@render toggle("save")}
  <Row label={t("settings.shot.folder")} desc={sh.folder || t("settings.shot.folder.default")} error={settings.message("screenshot.folder")}>
    {#snippet control()}
      <Button variant="ghost" size="sm" onclick={() => openFolder("shots")}>{t("common.open")}</Button>
      <Button variant="secondary" size="sm" loading={picking} onclick={() => void changeFolder()}>{t("settings.shot.folder.change")}</Button>
    {/snippet}
  </Row>
  <FileName />
  <Row label={t("settings.shot.format")} desc={t("settings.shot.format.desc")} error={settings.message("screenshot.format")}>
    {#snippet control(ids)}
      <SegmentedControl
        describedby={ids.describedby}
        options={formats}
        value={sh.format}
        onChange={(v) => settings.set("screenshot.format", v)}
        ariaLabel={t("settings.shot.format")}
        full={false}
      />
    {/snippet}
  </Row>
  {#if sh.format === "jpg"}
    <Row label={t("settings.shot.quality")} desc={t("settings.shot.quality.desc")} error={settings.message("screenshot.jpgQuality")}>
      {#snippet control(ids)}
        <Dropdown
          describedby={ids.describedby}
          options={qualityOptions}
          value={String(sh.jpgQuality)}
          onChange={(v) => {
            const q = Number(v);
            if (jpgQualityValid(q)) settings.set("screenshot.jpgQuality", q);
          }}
          ariaLabel={t("settings.shot.quality")}
        />
      {/snippet}
    </Row>
  {/if}
</Group>

<Group title={t("settings.shot.drawing")}>
  <Row label={t("settings.shot.editor.reset")} desc={t("settings.shot.editor.reset.desc")}>
    {#snippet control()}
      <Button variant="secondary" size="sm" onclick={resetTools}>{t("settings.shot.editor.resetRun")}</Button>
    {/snippet}
  </Row>
</Group>
