<script lang="ts">
  // Erasing, from the smallest to the largest: the last minutes (a password copied by mistake),
  // the history (keeps favorites, folders, snippets; Undo), everything (confirmed twice).
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import { clipsClear, clipsDeleteRecent, clipsUndo, storageStats } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { formatCount } from "../logic";
  import { dialogs, toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";

  let running = $state<"recent" | "history" | "all" | null>(null);
  async function run(what: "recent" | "history" | "all", action: () => Promise<void>) {
    running = what;
    try {
      await action();
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      running = null;
    }
  }

  let period = $state("15");
  const periods = $derived((["5", "15", "30", "60", "1440"] as const).map((v) => ({ value: v, label: t(`settings.privacy.recent.${v}`) })));

  async function deleteRecent() {
    const label = periods.find((p) => p.value === period)?.label ?? period;
    const ok = await dialogs.confirm({
      title: t("settings.privacy.recent.title", { period: label }),
      body: t("settings.privacy.recent.body"),
      confirm: t("common.delete"),
      danger: true,
    });
    if (!ok) return;
    await run("recent", async () => {
      const n = await clipsDeleteRecent(Number(period));
      toasts.show({ message: n > 0 ? t("settings.privacy.recent.done", { n }) : t("settings.privacy.recent.none"), icon: n > 0 ? "check" : "info" });
    });
  }

  async function clearHistory() {
    const ok = await dialogs.confirm({
      title: t("settings.storage.clearHistory.title"),
      body: t("settings.storage.clearHistory.body"),
      confirm: t("settings.storage.clearHistory.confirm"),
      danger: true,
    });
    if (!ok) return;
    await run("history", async () => {
      const { undoToken } = await clipsClear("history");
      toasts.show({
        message: t("settings.storage.cleared"),
        icon: "check",
        action: undoToken
          ? {
              label: t("common.undo"),
              run: async () => {
                const restored = await clipsUndo(undoToken).catch(() => false);
                toasts.show({ message: t(restored ? "settings.toast.restored" : "settings.toast.undoExpired"), icon: restored ? "check" : "info" });
              },
            }
          : undefined,
      });
    });
  }

  async function clearAll() {
    const first = await dialogs.ask({
      title: t("settings.storage.clearAll.title"),
      body: t("settings.storage.clearAll.body"),
      actions: [{ value: "next", label: t("settings.storage.clearAll.continue"), variant: "danger" }],
    });
    if (!first) return;
    const clips = await storageStats().then((x) => x.clips).catch(() => 0);
    const second = await dialogs.confirm({
      title: t("settings.storage.clearAll.title2"),
      body: t("settings.storage.clearAll.body2", { n: formatCount(clips, getLocale()) }),
      confirm: t("settings.storage.clearAll.confirm"),
      danger: true,
    });
    if (!second) return;
    await run("all", async () => {
      await clipsClear("all");
      toasts.show({ message: t("settings.storage.clearedAll"), icon: "check" });
    });
  }
</script>

<Group title={t("settings.storage.clear")}>
  <Row label={t("settings.privacy.recent")} desc={t("settings.privacy.recent.desc")}>
    {#snippet control(ids)}
      <div class="period">
        <Dropdown options={periods} value={period} onChange={(v) => (period = v)} ariaLabel={t("settings.privacy.recent.period")} describedby={ids.describedby} />
      </div>
      <Button variant="danger" loading={running === "recent"} disabled={running !== null} onclick={deleteRecent}>{t("settings.privacy.recent.button")}</Button>
    {/snippet}
  </Row>
  <Row label={t("settings.storage.clearHistory")} desc={t("settings.storage.clearHistory.desc")}>
    {#snippet control()}
      <Button variant="secondary" loading={running === "history"} disabled={running !== null} onclick={clearHistory}>{t("settings.storage.clearHistory.button")}</Button>
    {/snippet}
  </Row>
  <Row label={t("settings.storage.clearAll")} desc={t("settings.storage.clearAll.desc")}>
    {#snippet control()}
      <Button variant="danger" loading={running === "all"} disabled={running !== null} onclick={clearAll}>{t("settings.storage.clearAll.button")}</Button>
    {/snippet}
  </Row>
</Group>

<style>
  .period {
    width: 128px;
  }
</style>
