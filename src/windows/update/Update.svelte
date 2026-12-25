<script lang="ts">
  // "A newer version is out" (ARCHITECTURE §19): a card in the corner of the screen. Rust builds the
  // window, shows it without activation once the text is here and destroys it on close. No keys reach
  // it: the same buttons are in Settings → About. Left alone, it goes by itself; the next dictation
  // reminds. Browser preview on the mock: /update.html?mock-update=new · busy
  import { onMount, tick } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import { refuseDrop } from "$lib/dropGuard";
  import { t } from "$lib/i18n/index.svelte";
  import { settingsOpen, updateNoticeClose, updateNoticeReady } from "$lib/ipc/commands";
  import { duration } from "$lib/motion";
  import BrandMark from "../settings/ui/BrandMark.svelte";
  import { updater as u } from "../settings/updater.svelte";

  const STAYS_MS = 30_000;

  let shown = $state(false);
  let hovered = $state(false);
  let leaving = false;

  const version = $derived(u.info?.version ?? "");
  const text = $derived(
    u.error ? t(u.error) : u.phase === "installing" ? t("settings.update.installing") : u.phase === "downloading" ? t("settings.update.downloading", { version }) : t("update.desc", { version }),
  );

  function close(): void {
    if (leaving) return;
    leaving = true;
    shown = false;
    setTimeout(() => void updateNoticeClose().catch((e) => console.error("[update] close", e)), duration.exit);
  }

  async function install(): Promise<void> {
    if (await u.install()) close();
  }

  function news(): void {
    void settingsOpen("about").catch((e) => console.error("[update] settings_open", e));
    close();
  }

  onMount(async () => {
    await u.load();
    // Updated or turned down elsewhere in the meantime.
    if (!u.info) return close();
    await tick();
    await updateNoticeReady().catch((e) => console.error("[update] ready", e));
    shown = true;
  });

  // Not while the cursor is on it, an update runs or an error waits to be read.
  $effect(() => {
    if (!shown || hovered || u.working || u.error) return;
    const timer = setTimeout(close, STAYS_MS);
    return () => clearTimeout(timer);
  });
</script>

<svelte:window ondragenter={refuseDrop} ondragover={refuseDrop} ondrop={refuseDrop} />

{#if u.info}
  <div class="card squircle" class:shown role="alert" onpointerenter={() => (hovered = true)} onpointerleave={() => (hovered = false)}>
    <div class="top">
      <BrandMark size={36} />
      <div class="words">
        <div class="title">{t("update.title")}</div>
        <p class="text" class:error={u.error}>{text}</p>
      </div>
    </div>
    <div class="bottom">
      {#if u.working}
        <div class="bar" role="progressbar" aria-label={text} aria-valuemin={0} aria-valuemax={100} aria-valuenow={u.percent}><span style:transform="translateX({u.percent - 100}%)"></span></div>
      {:else}
        <Button variant="ghost" size="sm" onclick={news}>{t("update.news")}</Button>
        <span class="gap"></span>
        <Button variant="secondary" size="sm" onclick={close}>{t("update.later")}</Button>
        <Button variant="primary" size="sm" onclick={install}>{t("settings.update.install")}</Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  /* The window is the card and its shadow margin (update/notice.rs: CARD, BLEED). */
  .card {
    --bleed: 24px;
    position: fixed;
    inset: var(--bleed);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: var(--pad-dialog);
    border-radius: var(--r-dialog);
    background: var(--color-raised);
    color: var(--color-ink);
    box-shadow: var(--shadow-over);
    opacity: 0;
    transform: translateY(8px);
    transition:
      opacity var(--dur-exit) var(--ease-out),
      transform var(--dur-exit) var(--ease-out);
  }
  .card.shown {
    opacity: 1;
    transform: none;
    transition-duration: var(--dur-notice);
  }
  .top {
    display: flex;
    gap: 12px;
    padding: 4px 4px 0;
  }
  .words {
    min-width: 0;
  }
  .title {
    font-size: var(--text-panel);
    font-weight: 600;
    line-height: var(--text-panel--line-height);
  }
  .text {
    margin: 2px 0 0;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .text.error {
    color: var(--color-danger);
  }
  .bottom {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--h-md);
  }
  .gap {
    flex: 1;
  }
  .bar {
    flex: 1;
    height: 6px;
    margin: 0 4px;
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
</style>
