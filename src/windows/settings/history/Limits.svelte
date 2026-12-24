<script lang="ts">
  // How long and how much is kept. The use so far stands right in the rows of the limits, so a
  // new limit can be judged at once. A tighter one deletes old records the moment it is saved, for
  // good: when something would go, ask first (a slip in a dropdown must not cost a history).
  import Dropdown from "$lib/components/Dropdown.svelte";
  import { clipsList, storageStats } from "$lib/ipc/commands";
  import { onClipsChanged } from "$lib/ipc/events";
  import type { Retention, StorageStats } from "$lib/ipc/types";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { formatBytes, formatCount, isStricter, retentionMs, withCurrent } from "../logic";
  import { settings } from "../settings.svelte";
  import { dialogs } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";

  const st = $derived(settings.value!.storage);
  const locale = $derived(getLocale());
  const size = (bytes: number) => {
    const { n, unit } = formatBytes(bytes, locale);
    return t(`common.size.${unit}`, { n });
  };

  const retentions = $derived(
    (["1d", "1w", "1m", "3m", "6m", "1y", "forever"] as Retention[]).map((v) => ({ value: v, label: t(`settings.storage.retention.${v}`) })),
  );
  const entries = $derived(
    withCurrent(
      [1000, 5000, 20000, 0].map((n) => ({ value: String(n), label: n ? formatCount(n, locale) : t("settings.storage.unlimited") })),
      String(st.maxEntries),
      (v) => t("settings.storage.custom", { value: formatCount(Number(v), locale) }),
    ),
  );
  const sizes = $derived(
    withCurrent(
      [256, 1024, 4096, 0].map((mb) => ({ value: String(mb), label: mb ? size(mb * 1024 * 1024) : t("settings.storage.unlimited") })),
      String(st.maxSizeMb),
      (v) => t("settings.storage.custom", { value: size(Number(v) * 1024 * 1024) }),
    ),
  );

  async function setLimit(path: string, value: Retention | number, removes: boolean | Promise<boolean>) {
    if (
      (await removes) &&
      !(await dialogs.confirm({
        title: t("picker.v12.limit.title"),
        body: t("picker.v12.limit.body"),
        confirm: t("picker.v12.limit.confirm"),
        danger: true,
      }))
    )
      return;
    settings.set(path, value);
  }

  async function olderThan(next: Retention): Promise<boolean> {
    const age = retentionMs(next);
    if (age === null || !isStricter(retentionMs(st.retention), age)) return false;
    try {
      const p = await clipsList({ text: "", exclude: [], filter: { until: Date.now() - age }, cursor: null, limit: 1 });
      return p.items.length > 0;
    } catch {
      return true; // can't tell: better one question too many
    }
  }

  // ── used so far ──
  let stats = $state<StorageStats | null>(null);
  let failed = $state(false);
  async function loadStats() {
    try {
      stats = await storageStats();
      failed = false;
    } catch {
      failed = stats === null;
    }
  }
  $effect(() => {
    void loadStats();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const off = onClipsChanged(() => {
      clearTimeout(timer);
      timer = setTimeout(() => void loadStats(), 600);
    });
    return () => {
      clearTimeout(timer);
      void off.then((f) => f());
    };
  });
  const used = $derived(stats ? stats.dbBytes + stats.mediaBytes : 0);
  const now = (value: string) => (stats ? t("settings.storage.now", { value }) : t(failed ? "settings.storage.usage.error" : "common.loading"));
</script>

<Group>
  <Row label={t("settings.storage.retention")} desc={t("settings.storage.retention.desc")} error={settings.message("storage.retention")}>
    {#snippet control(ids)}
      <div class="w-dd">
        <Dropdown
          describedby={ids.describedby}
          options={retentions}
          value={st.retention}
          onChange={(v) => void setLimit("storage.retention", v as Retention, olderThan(v as Retention))}
          ariaLabel={t("settings.storage.retention")}
        />
      </div>
    {/snippet}
  </Row>
  <Row label={t("settings.storage.maxEntries")} desc={now(formatCount(stats?.clips ?? 0, locale))} error={settings.message("storage.maxEntries")}>
    {#snippet control(ids)}
      <div class="w-dd">
        <Dropdown
          describedby={ids.describedby}
          options={entries}
          value={String(st.maxEntries)}
          onChange={(v) => void setLimit("storage.maxEntries", Number(v), isStricter(st.maxEntries, Number(v)) && (stats === null || stats.clips > Number(v)))}
          ariaLabel={t("settings.storage.maxEntries")}
        />
      </div>
    {/snippet}
  </Row>
  <Row label={t("settings.storage.maxSize")} desc={now(size(used))} error={settings.message("storage.maxSizeMb")}>
    {#snippet control(ids)}
      <div class="w-dd">
        <Dropdown
          describedby={ids.describedby}
          options={sizes}
          value={String(st.maxSizeMb)}
          onChange={(v) =>
            void setLimit("storage.maxSizeMb", Number(v), isStricter(st.maxSizeMb, Number(v)) && (stats === null || used > Number(v) * 1024 * 1024))}
          ariaLabel={t("settings.storage.maxSize")}
        />
      </div>
    {/snippet}
  </Row>
</Group>

<style>
  .w-dd {
    width: 200px;
  }
</style>
