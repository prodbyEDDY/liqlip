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
    /** The way into dictation: getting the model also turns dictation on (`dict.begin`). */
    begin?: boolean;
    primary?: boolean;
  }
  let { model, begin = false, primary = false }: Props = $props();
  const variant = $derived(primary ? "primary" : "secondary");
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

  const download = () => run((x) => (begin ? dict.begin(x) : dict.download(x)));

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
    <Button {variant} size={primary ? "md" : "sm"} icon={primary ? "download" : undefined} loading={busy} aria-label={t("settings.dict.model.downloadName", { name })} onclick={download}>
      {t(begin && primary ? "settings.dict.model.begin" : "settings.dict.model.download")}
    </Button>
  {:else if phase === "ready"}
    {#if active && !begin}
      <span class="acts__on"><Ico name="check" size={14} />{t("settings.dict.model.active")}</span>
    {:else}
      <Button {variant} size={primary ? "md" : "sm"} loading={busy} aria-label={t("settings.dict.model.useName", { name })} onclick={() => run(async (x) => (begin ? dict.begin(x) : dict.use(x)))}>
        {t(begin && primary ? "settings.dict.model.turnOn" : "settings.dict.model.use")}
      </Button>
    {/if}
    {#if !begin && !model.reused}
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
  /* A state, not a button: no fill to press. */
  .acts__on {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--h-md);
    padding: 0 8px;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
  }
</style>
