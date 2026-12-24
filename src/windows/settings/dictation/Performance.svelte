<script lang="ts">
  // How the model runs: memory, the video card, threads. Folded on the Models page — the defaults
  // suit most computers, and nobody has to know these words to dictate.
  import Button from "$lib/components/Button.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationEngineLoad, dictationEngineUnload } from "$lib/ipc/commands";
  import type { DictationDevice } from "$lib/ipc/types";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Fold from "../ui/Fold.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import { dict } from "./dict.svelte";
  import NumberRow from "./NumberRow.svelte";

  const d = $derived(settings.value!.dictation);
  const devices = $derived((["auto", "gpu", "cpu"] as DictationDevice[]).map((v) => ({ value: v, label: t(`settings.dict.device.${v}`) })));

  // ── the model in memory ──
  const engine = $derived(dict.engine && dict.engine.model === dict.activeId ? dict.engine : null);
  const inMemory = $derived(engine?.state === "ready");
  const memoryDesc = $derived(
    !inMemory
      ? t("settings.dict.memory.no")
      : engine!.device !== "gpu"
        ? t("settings.dict.memory.cpu")
        : engine!.gpuName
          ? t("settings.dict.memory.gpu", { name: engine!.gpuName })
          : t("settings.dict.memory.gpuUnnamed"),
  );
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
</script>

<Fold id="performance" title={t("settings.dict.group.model")} hint={t("settings.dict.group.model.hint")}>
  <Group>
    {#if dict.activeReady}
      <Row label={t("settings.dict.memory")} desc={memoryDesc}>
        {#snippet control()}
          <Button variant="secondary" size="sm" loading={switching || engine?.state === "loading"} onclick={toggleEngine}>
            {t(inMemory ? "settings.dict.engine.unload" : "settings.dict.engine.load")}
          </Button>
        {/snippet}
      </Row>
    {/if}
    <NumberRow field="unloadAfterMin" />
    <Row label={t("settings.dict.preload")} desc={t("settings.dict.preload.desc")} error={settings.message("dictation.preload")}>
      {#snippet control(ids)}
        <Toggle checked={d.preload} onChange={(v) => settings.set("dictation.preload", v)} ariaLabel={t("settings.dict.preload")} describedby={ids.describedby} />
      {/snippet}
    </Row>
    <Row label={t("settings.dict.device")} desc={t("settings.dict.device.desc")} error={settings.message("dictation.device")} note={dict.active && !dict.active.gpu && d.device !== "cpu" ? t("settings.dict.device.cpuOnly") : null}>
      {#snippet control(ids)}
        <SegmentedControl options={devices} value={d.device} onChange={(v) => settings.set("dictation.device", v)} ariaLabel={t("settings.dict.device")} describedby={ids.describedby} full={false} />
      {/snippet}
    </Row>
    <NumberRow field="threads" />
  </Group>
</Fold>
