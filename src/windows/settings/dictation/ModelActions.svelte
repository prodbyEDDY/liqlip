<script lang="ts">
  // What can be done with a model right now: download · pause / resume · cancel · retry · use ·
  // delete. Reads only its own model's state.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { SttModel } from "$lib/ipc/types";
  import { dialogs, toasts } from "../ui.svelte";
  import { size } from "./format";
  import { dict } from "./dict.svelte";

  interface Props {
    model: SttModel;
    /** First-run cards: ink buttons, no delete. */
    starter?: boolean;
    onUse?: (id: string) => void;
    onDownload?: (id: string) => void;
  }
  let { model, starter = false, onUse, onDownload }: Props = $props();
  const id = $derived(model.id);
  const name = $derived(model.name);
  const phase = $derived(dict.stateOf(id));
  const active = $derived(dict.activeId === id && phase === "ready");
  let busy = $state(false);

  async function run(action: (id: string) => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await action(id);
    } catch {
      toasts.show({ message: t("settings.dict.model.actionFailed", { name }), icon: "warning" });
    } finally {
      busy = false;
    }
  }

  function download() {
    onDownload?.(id);
    void run(dict.download);
  }

  async function remove() {
    const ok = await dialogs.confirm({
      title: t("settings.dict.model.delete.title", { name }),
      body: t(active ? "settings.dict.model.delete.bodyActive" : "settings.dict.model.delete.body", { size: size(model.sizeBytes) }),
      confirm: t("common.delete"),
      danger: true,
    });
    if (ok) await run((x) => dict.remove(x));
  }
</script>

<div class="acts">
  {#if phase === "none"}
    <Button variant={starter ? "primary" : "secondary"} size="sm" icon="download" loading={busy} aria-label={t("settings.dict.model.downloadName", { name })} onclick={download}>
      {t("settings.dict.model.download")}
    </Button>
  {:else if phase === "ready"}
    {#if active && !starter}
      <span class="acts__on"><Ico name="check" size={14} />{t("settings.dict.model.active")}</span>
    {:else}
      <Button variant={starter ? "primary" : "secondary"} size="sm" aria-label={t("settings.dict.model.useName", { name })} onclick={() => (onUse ? onUse(id) : dict.use(id))}>
        {t("settings.dict.model.use")}
      </Button>
    {/if}
    {#if !starter && !model.reused}
      <Button variant="ghost" size="sm" icon="trash" loading={busy} aria-label={t("settings.dict.model.deleteName", { name })} title={t("common.delete")} onclick={remove} />
    {/if}
  {:else}
    {#if phase === "downloading"}
      <Button variant="secondary" size="sm" icon="pause" loading={busy} aria-label={t("settings.dict.model.pauseName", { name })} onclick={() => run(dict.pause)}>{t("settings.dict.model.pause")}</Button>
    {:else if phase === "paused"}
      <Button variant="secondary" size="sm" icon="play" loading={busy} aria-label={t("settings.dict.model.resumeName", { name })} onclick={download}>{t("settings.dict.model.resume")}</Button>
    {:else if phase === "error"}
      <Button variant="secondary" size="sm" icon="refresh" loading={busy} aria-label={t("settings.dict.model.retryName", { name })} onclick={download}>{t("common.retry")}</Button>
    {/if}
    {#if phase !== "verifying"}
      <Button variant="ghost" size="sm" icon="x" disabled={busy} aria-label={t("settings.dict.model.cancelName", { name })} title={t("settings.dict.model.cancel")} onclick={() => run(dict.cancel)} />
    {/if}
  {/if}
</div>

<style>
  .acts {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 4px;
  }
  .acts__on {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--h-md);
    padding: 0 13px 0 10px;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
  }
</style>
