<script lang="ts">
  // The rest, folded: device, threads, memory, recording limits, the language hint.
  import Dropdown from "$lib/components/Dropdown.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { DictationDevice } from "$lib/ipc/types";
  import { withCurrent } from "../logic";
  import { settings } from "../settings.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import { dict, langTitle } from "./dict.svelte";
  import { catalogLanguages } from "./logic";

  const d = $derived(settings.value!.dictation);
  const uid = $props.id();
  let open = $state(false);

  const devices = $derived((["auto", "gpu", "cpu"] as DictationDevice[]).map((v) => ({ value: v, label: t(`settings.dict.device.${v}`) })));
  const cores = Math.min(64, navigator.hardwareConcurrency || 8);
  const numbers = $derived([
    {
      key: "threads",
      presets: [0, 1, 2, 4, 6, 8, 12, 16].filter((n) => n <= cores),
      label: (n: number) => (n === 0 ? t("settings.dict.threads.auto") : String(n)),
    },
    {
      key: "unloadAfterMin",
      presets: [0, 5, 10, 30, 60, -1],
      label: (n: number) => (n === -1 ? t("settings.dict.unloadAfterMin.never") : n === 0 ? t("settings.dict.unloadAfterMin.now") : t("settings.dict.minutes", { n })),
    },
    { key: "maxMinutes", presets: [1, 3, 5, 10, 20, 30, 60], label: (n: number) => t("settings.dict.minutes", { n }) },
    {
      key: "silenceStopSec",
      presets: [0, 2, 3, 5, 10, 20],
      label: (n: number) => (n === 0 ? t("settings.dict.silenceStopSec.never") : t("settings.dict.seconds", { n })),
    },
  ] as const);

  const languages = $derived.by(() => {
    const codes = dict.active?.languages ?? catalogLanguages(dict.models).slice(0, 25);
    return withCurrent([{ value: "auto", label: t("settings.dict.language.auto") }, ...codes.map((c) => ({ value: c, label: langTitle(c) }))], d.language, langTitle);
  });
</script>

<div class="adv">
  <button type="button" class="fold" aria-expanded={open} aria-controls={uid} onclick={() => (open = !open)}>
    <span class="fold__chev" class:fold__chev--open={open}><Ico name="chevronRight" size={14} /></span>
    <span>{t("settings.dict.advanced")}</span>
  </button>
  {#if open}
    <div id={uid} class="adv__body">
      <Group>
        <Row label={t("settings.dict.device")} desc={t("settings.dict.device.desc")} error={settings.message("dictation.device")} note={dict.active && !dict.active.gpu && d.device !== "cpu" ? t("settings.dict.device.cpuOnly") : null}>
          {#snippet control(ids)}
            <SegmentedControl options={devices} value={d.device} onChange={(v) => settings.set("dictation.device", v)} ariaLabel={t("settings.dict.device")} describedby={ids.describedby} full={false} />
          {/snippet}
        </Row>
        <Row label={t("settings.dict.preload")} desc={t("settings.dict.preload.desc")} error={settings.message("dictation.preload")}>
          {#snippet control(ids)}
            <Toggle checked={d.preload} onChange={(v) => settings.set("dictation.preload", v)} ariaLabel={t("settings.dict.preload")} describedby={ids.describedby} />
          {/snippet}
        </Row>
        {#each numbers as f (f.key)}
          <Row label={t(`settings.dict.${f.key}`)} desc={t(`settings.dict.${f.key}.desc`)} error={settings.message(`dictation.${f.key}`)}>
            {#snippet control(ids)}
              <div class="w-dd">
                <Dropdown
                  options={withCurrent(f.presets.map((n) => ({ value: String(n), label: f.label(n) })), String(d[f.key]), (v) => f.label(Number(v)))}
                  value={String(d[f.key])}
                  onChange={(v) => settings.set(`dictation.${f.key}`, Number(v))}
                  ariaLabel={t(`settings.dict.${f.key}`)}
                  describedby={ids.describedby}
                />
              </div>
            {/snippet}
          </Row>
        {/each}
        <Row label={t("settings.dict.language")} desc={t("settings.dict.language.desc")} error={settings.message("dictation.language")}>
          {#snippet control(ids)}
            <div class="w-dd">
              <Dropdown options={languages} value={d.language} onChange={(v) => settings.set("dictation.language", v)} ariaLabel={t("settings.dict.language")} describedby={ids.describedby} />
            </div>
          {/snippet}
        </Row>
      </Group>
    </div>
  {/if}
</div>

<style>
  .adv {
    margin-top: 20px;
  }
  /* The heading of a folded group: a quiet capsule whose text lines up with group titles. */
  .fold {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--h-md);
    margin-left: -8px;
    padding: 0 14px 0 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-row);
    font-weight: 600;
    transition: background-color var(--dur-fast) var(--ease-out-soft);
  }
  .fold:hover {
    background: var(--color-track);
  }
  .fold:active {
    background: var(--color-selected);
  }
  .fold__chev {
    display: inline-flex;
    color: var(--color-ink-3);
    transition: transform var(--dur-base) var(--ease-out-soft);
  }
  .fold__chev--open {
    transform: rotate(90deg);
  }
  .adv__body {
    margin-top: 8px;
  }
  .w-dd {
    width: 200px;
    max-width: 100%;
  }
</style>
