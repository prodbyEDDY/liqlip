<script lang="ts">
  // Updates in About: check → what is new → download → the app reopens updated; and the daily check.
  import Button from "$lib/components/Button.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { size } from "../dictation/format";
  import { settings } from "../settings.svelte";
  import { updater as u } from "../updater.svelte";
  import Row from "../ui/Row.svelte";

  const daily = $derived(settings.value!.general.updateCheck);
  const working = $derived(u.working);
  const found = $derived(u.info !== null && (u.phase === "found" || working));
  const version = $derived(u.info?.version ?? "");
  const label = $derived(u.phase === "downloading" ? t("settings.update.downloading", { version }) : found ? t("settings.update.found", { version }) : t("settings.update"));
  const desc = $derived(
    u.phase === "installing" ? t("settings.update.installing") : found ? t("settings.update.found.desc") : t(u.phase === "latest" ? "settings.update.latest" : daily ? "settings.update.daily" : "settings.update.idle"),
  );

  $effect(() => void u.load());
</script>

<svelte:window onfocus={() => u.load()} />

<Row {label} {desc} error={u.error ? t(u.error) : null}>
  {#snippet control()}
    {#if found}
      <Button variant="primary" size="sm" loading={working} onclick={() => u.install()}>{t("settings.update.install")}</Button>
    {:else}
      <Button variant="secondary" size="sm" loading={u.phase === "checking"} onclick={() => u.check()}>{t("settings.update.check")}</Button>
    {/if}
  {/snippet}
  {#if working}
    <div class="prog">
      <div class="bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={u.percent}><span style:transform="translateX({u.percent - 100}%)"></span></div>
      {#if u.progress && u.progress.total > 0}<span class="num">{size(u.progress.received)} / {size(u.progress.total)}</span>{/if}
    </div>
  {:else if found && u.info?.notes}
    <p class="notes selectable">{u.info.notes}</p>
  {/if}
</Row>
<Row label={t("settings.update.auto")} desc={t("settings.update.auto.desc")} error={settings.message("general.updateCheck")}>
  {#snippet control(ids)}
    <Toggle describedby={ids.describedby} checked={daily} onChange={(v) => settings.set("general.updateCheck", v)} ariaLabel={t("settings.update.auto")} />
  {/snippet}
</Row>

<style>
  .prog {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .bar {
    flex: 1;
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-track);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-ink);
    transition: transform var(--dur-progress) linear;
  }
  .num {
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .notes {
    max-height: 220px;
    margin: 0;
    overflow-y: auto;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: 1.55;
    white-space: pre-wrap;
  }
</style>
