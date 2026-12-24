<script lang="ts">
  // A number of the dictation settings, chosen from presets (a value set by hand stays in the list).
  import Dropdown from "$lib/components/Dropdown.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { withCurrent } from "../logic";
  import { settings } from "../settings.svelte";
  import Row from "../ui/Row.svelte";

  type Field = "threads" | "unloadAfterMin" | "maxMinutes" | "silenceStopSec";
  let { field }: { field: Field } = $props();

  const cores = Math.min(64, navigator.hardwareConcurrency || 8);
  const minutes = (n: number) => t("settings.dict.minutes", { n });
  const NUMBERS: Record<Field, { presets: number[]; label: (n: number) => string }> = {
    threads: { presets: [0, 1, 2, 4, 6, 8, 12, 16].filter((n) => n <= cores), label: (n) => (n === 0 ? t("settings.dict.threads.auto") : String(n)) },
    unloadAfterMin: {
      presets: [0, 5, 10, 30, 60, -1],
      label: (n) => (n === -1 ? t("settings.dict.unloadAfterMin.never") : n === 0 ? t("settings.dict.unloadAfterMin.now") : minutes(n)),
    },
    maxMinutes: { presets: [1, 3, 5, 10, 20, 30, 60], label: minutes },
    silenceStopSec: {
      presets: [0, 2, 3, 5, 10, 20],
      label: (n) => (n === 0 ? t("settings.dict.silenceStopSec.never") : t("settings.dict.seconds", { n })),
    },
  };
  const f = $derived(NUMBERS[field]);
  const value = $derived(String(settings.value!.dictation[field]));
</script>

<Row label={t(`settings.dict.${field}`)} desc={t(`settings.dict.${field}.desc`)} error={settings.message(`dictation.${field}`)}>
  {#snippet control(ids)}
    <Dropdown
      options={withCurrent(f.presets.map((n) => ({ value: String(n), label: f.label(n) })), value, (v) => f.label(Number(v)))}
      {value}
      onChange={(v) => settings.set(`dictation.${field}`, Number(v))}
      ariaLabel={t(`settings.dict.${field}`)}
      describedby={ids.describedby}
    />
  {/snippet}
</Row>
