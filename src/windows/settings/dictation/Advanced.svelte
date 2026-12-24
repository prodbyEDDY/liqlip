<script lang="ts">
  // The folded rest of Dictation → Main. Every value here has a default that suits most
  // computers; three groups by the moment they matter: inserting, recording, the model.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationEngineLoad, dictationEngineUnload } from "$lib/ipc/commands";
  import type { DictationDevice, DictationInsert } from "$lib/ipc/types";
  import { withCurrent } from "../logic";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Fold from "../ui/Fold.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import { dict, langTitle } from "./dict.svelte";
  import { catalogLanguages } from "./logic";

  const d = $derived(settings.value!.dictation);

  const inserts = $derived((["auto", "paste", "type"] as DictationInsert[]).map((v) => ({ value: v, label: t(`settings.dict.insert.${v}`) })));
  const devices = $derived((["auto", "gpu", "cpu"] as DictationDevice[]).map((v) => ({ value: v, label: t(`settings.dict.device.${v}`) })));
  const cores = Math.min(64, navigator.hardwareConcurrency || 8);
  const minutes = (n: number) => t("settings.dict.minutes", { n });
  const NUMBERS = {
    threads: { presets: [0, 1, 2, 4, 6, 8, 12, 16].filter((n) => n <= cores), label: (n: number) => (n === 0 ? t("settings.dict.threads.auto") : String(n)) },
    unloadAfterMin: {
      presets: [0, 5, 10, 30, 60, -1],
      label: (n: number) => (n === -1 ? t("settings.dict.unloadAfterMin.never") : n === 0 ? t("settings.dict.unloadAfterMin.now") : minutes(n)),
    },
    maxMinutes: { presets: [1, 3, 5, 10, 20, 30, 60], label: minutes },
    silenceStopSec: {
      presets: [0, 2, 3, 5, 10, 20],
      label: (n: number) => (n === 0 ? t("settings.dict.silenceStopSec.never") : t("settings.dict.seconds", { n })),
    },
  };

  const languages = $derived.by(() => {
    const codes = dict.active?.languages ?? catalogLanguages(dict.models).slice(0, 25);
    return withCurrent([{ value: "auto", label: t("settings.dict.language.auto") }, ...codes.map((c) => ({ value: c, label: langTitle(c) }))], d.language, langTitle);
  });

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

{#snippet number(key: keyof typeof NUMBERS)}
  {@const f = NUMBERS[key]}
  <Row label={t(`settings.dict.${key}`)} desc={t(`settings.dict.${key}.desc`)} error={settings.message(`dictation.${key}`)}>
    {#snippet control(ids)}
      <div class="w-dd">
        <Dropdown
          options={withCurrent(f.presets.map((n) => ({ value: String(n), label: f.label(n) })), String(d[key]), (v) => f.label(Number(v)))}
          value={String(d[key])}
          onChange={(v) => settings.set(`dictation.${key}`, Number(v))}
          ariaLabel={t(`settings.dict.${key}`)}
          describedby={ids.describedby}
        />
      </div>
    {/snippet}
  </Row>
{/snippet}

{#snippet toggle(key: "trailingSpace" | "restoreClipboard" | "preload")}
  <Row label={t(`settings.dict.${key}`)} desc={t(`settings.dict.${key}.desc`)} error={settings.message(`dictation.${key}`)}>
    {#snippet control(ids)}
      <Toggle checked={d[key]} onChange={(v) => settings.set(`dictation.${key}`, v)} ariaLabel={t(`settings.dict.${key}`)} describedby={ids.describedby} />
    {/snippet}
  </Row>
{/snippet}

<Fold id="dictation" hint={t("settings.dict.fold")}>
  <Group title={t("settings.dict.group.insert")}>
    <Row label={t("settings.dict.insert")} desc={t(`settings.dict.insert.${d.insert}.desc`)} error={settings.message("dictation.insert")}>
      {#snippet control(ids)}
        <div class="w-dd">
          <Dropdown options={inserts} value={d.insert} onChange={(v) => settings.set("dictation.insert", v)} ariaLabel={t("settings.dict.insert")} describedby={ids.describedby} />
        </div>
      {/snippet}
    </Row>
    {#if d.insert !== "type"}{@render toggle("restoreClipboard")}{/if}
    {@render toggle("trailingSpace")}
  </Group>
  <Group title={t("settings.dict.group.record")}>
    {@render number("silenceStopSec")}
    {@render number("maxMinutes")}
    <Row label={t("settings.dict.language")} desc={t("settings.dict.language.desc")} error={settings.message("dictation.language")}>
      {#snippet control(ids)}
        <div class="w-dd">
          <Dropdown options={languages} value={d.language} onChange={(v) => settings.set("dictation.language", v)} ariaLabel={t("settings.dict.language")} describedby={ids.describedby} />
        </div>
      {/snippet}
    </Row>
  </Group>
  <Group title={t("settings.dict.group.model")}>
    {#if dict.activeReady}
      <Row label={t("settings.dict.memory")} desc={memoryDesc}>
        {#snippet control()}
          <Button variant="secondary" size="sm" loading={switching || engine?.state === "loading"} onclick={toggleEngine}>
            {t(inMemory ? "settings.dict.engine.unload" : "settings.dict.engine.load")}
          </Button>
        {/snippet}
      </Row>
    {/if}
    {@render number("unloadAfterMin")}
    {@render toggle("preload")}
    <Row label={t("settings.dict.device")} desc={t("settings.dict.device.desc")} error={settings.message("dictation.device")} note={dict.active && !dict.active.gpu && d.device !== "cpu" ? t("settings.dict.device.cpuOnly") : null}>
      {#snippet control(ids)}
        <SegmentedControl options={devices} value={d.device} onChange={(v) => settings.set("dictation.device", v)} ariaLabel={t("settings.dict.device")} describedby={ids.describedby} full={false} />
      {/snippet}
    </Row>
    {@render number("threads")}
  </Group>
</Fold>

<style>
  .w-dd {
    width: 200px;
    max-width: 100%;
  }
</style>
