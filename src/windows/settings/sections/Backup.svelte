<script lang="ts">
  // Backup and import rows of General → Data (commands W2-B): export a `.liqlip`, restore with
  // merge or replace (replace confirmed twice), import from Liquid Tools. The import row exists
  // only while there is something to say: a found history, a run, its report or an error — most
  // people never had Liquid Tools. A cancelled file dialog (`invalid: cancelled`) says nothing.
  import Button from "$lib/components/Button.svelte";
  import { backupExport, backupImport } from "$lib/ipc/commands";
  import { errorCode, errorMessage } from "$lib/ipc/errors";
  import type { BackupMode } from "$lib/ipc/types";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { importer } from "../importer.svelte";
  import { formatCount, importErrorKey } from "../logic";
  import { dialogs, toasts } from "../ui.svelte";
  import ImportProgressBar from "../ui/ImportProgressBar.svelte";
  import Row from "../ui/Row.svelte";

  $effect(() => {
    void importer.check(true);
  });

  const n = (v: number) => formatCount(v, getLocale());
  /** The words for an import / backup failure (falls back to the generic code message). */
  function failure(e: unknown): string {
    const key = importErrorKey(e);
    return key && key !== "cancelled" ? t(key) : errorMessage(e);
  }

  // ── backup ──
  let busy = $state<"export" | "import" | null>(null);
  let unavailable = $state(false);
  const off = $derived(unavailable || importer.probeState === "unavailable");

  async function exportBackup() {
    busy = "export";
    try {
      const path = await backupExport();
      if (path) toasts.show({ message: t("settings.import.exported", { path }), icon: "check", duration: 6000 });
    } catch (e) {
      if (errorCode(e) === "unimplemented") unavailable = true;
      else if (importErrorKey(e) !== "cancelled") toasts.show({ message: failure(e), icon: "warning" });
    } finally {
      busy = null;
    }
  }

  async function restore() {
    const choice = await dialogs.ask({
      title: t("settings.import.restore.title"),
      body: t("settings.import.restore.body"),
      actions: [
        { value: "replace", label: t("settings.import.restore.replace"), variant: "danger" },
        { value: "merge", label: t("settings.import.restore.merge"), variant: "primary" },
      ],
    });
    if (!choice) return;
    if (choice === "replace") {
      const ok = await dialogs.confirm({
        title: t("settings.import.restore.replaceTitle"),
        body: t("settings.import.restore.replaceBody"),
        confirm: t("settings.import.restore.replaceConfirm"),
        danger: true,
      });
      if (!ok) return;
    }
    busy = "import";
    try {
      const r = await backupImport(choice as BackupMode);
      toasts.show({ message: t("settings.import.restored", { imported: n(r.imported), skipped: n(r.skipped) }), icon: "check", duration: 6000 });
    } catch (e) {
      // The restore file dialog was cancelled: nothing happened, nothing to say.
      if (importErrorKey(e) === "cancelled") return;
      if (errorCode(e) === "unimplemented") unavailable = true;
      else toasts.show({ message: failure(e), icon: "warning" });
    } finally {
      busy = null;
    }
  }

  // ── Liquid Tools ──
  const report = $derived(importer.report);
  const ltDesc = $derived.by(() => {
    if (report) {
      const text = t("settings.import.report", { imported: n(report.imported), skipped: n(report.skipped), folders: n(report.folders) });
      return report.errors > 0 ? `${text} ${t("settings.import.reportErrors", { errors: n(report.errors) })}` : text;
    }
    const p = importer.probe;
    return p ? t("settings.import.lt.found", { clips: n(p.clips), favorites: n(p.favorites), folders: n(p.folders) }) : null;
  });
</script>

<Row label={t("settings.import.backup")} desc={t("settings.import.backup.desc")} note={off ? t("settings.import.unavailable") : null}>
  {#snippet control()}
    <Button variant="secondary" size="sm" loading={busy === "import"} disabled={off || busy !== null} onclick={restore}>
      {t("settings.import.restore.button")}
    </Button>
    <Button variant="secondary" size="sm" loading={busy === "export"} disabled={off || busy !== null} onclick={exportBackup}>
      {t("settings.import.export.button")}
    </Button>
  {/snippet}
</Row>
{#if importer.probeState === "found" || importer.running || report || importer.runError}
  <Row label={t("settings.import.lt")} desc={ltDesc} error={importer.runError ? failure(importer.runError) : null}>
    {#snippet control()}
      <Button variant="secondary" size="sm" loading={importer.running} onclick={() => importer.run()}>
        {t(importer.running ? "settings.import.lt.running" : report ? "settings.import.lt.again" : "settings.import.lt.run")}
      </Button>
    {/snippet}
    {#if importer.running}<ImportProgressBar progress={importer.progress} />{/if}
  </Row>
{/if}
