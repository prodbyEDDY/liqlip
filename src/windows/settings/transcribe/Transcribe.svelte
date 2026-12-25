<script lang="ts">
  // Settings → Transcribe files (docs/transcribe.md): drop or choose, watch the text come, take it
  // away. The whole page takes a drop. The model and the language are those of dictation.
  import { onMount } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { transcribePick } from "$lib/ipc/commands";
  import { canDropFiles, transcribeDropped } from "$lib/ipc/dropFiles";
  import { errorMessage } from "$lib/ipc/errors";
  import { dict, langTitle } from "../dictation/dict.svelte";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import LinkRow from "../ui/LinkRow.svelte";
  import SkeletonRows from "../ui/SkeletonRows.svelte";
  import FileCard from "./FileCard.svelte";
  import { files } from "./files.svelte";

  onMount(() => {
    dict.open();
    files.open();
  });

  const droppable = canDropFiles();
  const loading = $derived(dict.status === "loading" || files.status === "loading");
  /** There is something to recognise with; a catalog that failed to load does not forbid trying. */
  const ready = $derived(dict.activeReady || dict.status === "error");
  const language = $derived(settings.value!.dictation.language);

  let over = $state(false);
  let choosing = $state(false);

  async function choose() {
    choosing = true;
    try {
      await transcribePick();
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      choosing = false;
    }
  }

  const takes = (e: DragEvent) => droppable && ready && !loading && !!e.dataTransfer?.types.includes("Files");
  function onDrag(e: DragEvent) {
    if (!takes(e)) return;
    e.preventDefault();
    e.dataTransfer!.dropEffect = "copy";
    over = true;
  }
  function onLeave(e: DragEvent) {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) over = false;
  }
  function onDrop(e: DragEvent) {
    over = false;
    if (!takes(e)) return;
    e.preventDefault();
    if (e.dataTransfer!.files.length > 0) void transcribeDropped(e.dataTransfer!.files);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (the button does the same from the keyboard) -->
<div class="page" ondragenter={onDrag} ondragover={onDrag} ondragleave={onLeave} ondrop={onDrop}>
  {#if loading}
    <SkeletonRows rows={3} title={false} />
    <SkeletonRows rows={2} title={false} />
  {:else}
    <div class="drop squircle" class:drop--over={over} class:drop--small={files.list.length > 0}>
      {#if !ready}
        <EmptyState icon="cpu" title={t("settings.transcribe.noModel")} desc={t("settings.transcribe.noModel.desc")}>
          <Button onclick={() => nav.follow({ section: "models" })}>{t("settings.dict.engine.choose")}</Button>
        </EmptyState>
      {:else if files.list.length > 0}
        <span class="drop__more">{t(over ? "settings.transcribe.release" : droppable ? "settings.transcribe.more" : "settings.transcribe.moreNoDrop")}</span>
        <Button variant="secondary" size="sm" loading={choosing} onclick={choose}>{t("settings.transcribe.choose")}</Button>
      {:else}
        <EmptyState
          icon="upload"
          companions={["music", "video"]}
          title={t(over ? "settings.transcribe.release" : droppable ? "settings.transcribe.drop" : "settings.transcribe.dropNoDrop")}
          desc={t("settings.transcribe.formats")}
        >
          <Button loading={choosing} onclick={choose}>{t("settings.transcribe.choose")}</Button>
        </EmptyState>
      {/if}
    </div>

    {#if files.status === "error"}
      <Group plain>
        <EmptyState compact icon="warning" title={t("settings.transcribe.listFailed")}>
          <Button variant="secondary" size="sm" icon="refresh" onclick={() => files.load()}>{t("common.retry")}</Button>
        </EmptyState>
      </Group>
    {/if}

    {#if files.list.length > 0}
      <ul class="files" aria-label={t("settings.transcribe.files")}>
        {#each files.list as file (file.id)}<FileCard {file} />{/each}
      </ul>
      <p class="keep">{t("settings.transcribe.keep")}</p>
    {/if}

    {#if ready}
      <div class="how">
        <Group>
          <LinkRow label={t("settings.dict.engine")} to={{ section: "models" }}>{dict.active?.name ?? ""}</LinkRow>
          <LinkRow label={t("settings.dict.language")} to={{ section: "dictation", label: "settings.dict.language" }}>
            {language === "auto" ? t("settings.dict.language.auto") : langTitle(language)}
          </LinkRow>
          <LinkRow label={t("settings.section.rules")} desc={t("settings.transcribe.rules.desc")} to={{ section: "rules" }} />
        </Group>
      </div>
    {/if}
  {/if}
</div>

<style>
  /* The drop is taken below the last row, too. */
  .page {
    min-height: calc(100vh - 180px);
  }
  .drop {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 260px;
    padding: 16px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
    transition: background-color var(--dur-press) ease;
  }
  .drop--small {
    justify-content: space-between;
    gap: 12px;
    min-height: 0;
    padding: 12px 12px 12px 16px;
  }
  .drop--over {
    background: var(--color-raised);
    box-shadow: var(--shadow-lift);
  }
  .drop__more {
    color: var(--color-ink-2);
    font-size: var(--text-row);
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 12px 0 0;
    padding: 0;
    list-style: none;
  }
  .keep {
    margin: 12px 16px 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .how {
    margin-top: 28px;
  }
</style>
