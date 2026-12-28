<script lang="ts">
  // One file: its name and where it is, the text as it comes, and what can be done with it.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { saveTextFile, textCopy, transcribeRetry } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import type { Transcript } from "$lib/ipc/types";
  import { scrollFade } from "$lib/scrollFade";
  import { percent, timeLeft } from "../dictation/logic";
  import { toasts } from "../ui.svelte";
  import { files } from "./files.svelte";
  import { baseName, clock, paragraphs, plainText, subtitles } from "./text";

  let { file }: { file: Transcript } = $props();
  const id = $props.id();

  const running = $derived(file.state === "running");
  const pct = $derived(percent(file.doneMs, file.durationMs));
  const left = $derived(running && file.durationMs > 0 ? timeLeft(file.doneMs, file.durationMs, files.pace(file)) : null);
  const shown = $derived(files.times ? file.segments : paragraphs(file.segments));

  async function copy() {
    try {
      await textCopy(plainText(file.segments, files.times));
      toasts.show({ message: t("settings.transcribe.copied"), icon: "check" });
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    }
  }

  async function save(kind: "txt" | "srt") {
    const text = kind === "srt" ? subtitles(file.segments) : plainText(file.segments, files.times);
    try {
      const path = await saveTextFile(`${baseName(file.name)}.${kind}`, text);
      if (path) toasts.show({ message: t("settings.transcribe.saved", { path }), icon: "check" });
    } catch {
      toasts.show({ message: t("settings.transcribe.saveFailed"), icon: "warning" });
    }
  }

  async function retry() {
    try {
      await transcribeRetry(file.id);
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    }
  }

  /** A text that took minutes to make can be brought back; a file still at work just stops. */
  function remove() {
    const gone = file;
    files.hide(gone);
    if (gone.state !== "done") return files.forget(gone.id);
    const duration = 6000;
    toasts.show({ message: t("settings.transcribe.removed"), icon: "trash", duration, action: { label: t("common.undo"), run: () => files.restore(gone) } });
    setTimeout(() => files.forget(gone.id), duration + 500);
  }
</script>

<li class="card squircle" aria-labelledby="{id}-name">
  <header class="head">
    <div class="head__text">
      <div class="name" id="{id}-name" title={file.name}>{file.name}</div>
      <div class="state">
        {#if file.state === "queued"}
          {t("settings.transcribe.queued")}
        {:else if running}
          {#if file.doneMs === 0}
            {t("settings.transcribe.starting")}
          {:else}
            <span>{file.durationMs > 0 ? t("settings.transcribe.progress", { done: clock(file.doneMs), total: clock(file.durationMs) }) : clock(file.doneMs)}</span>
            {#if left}<span>{t(left.key, { n: left.n })}</span>{/if}
          {/if}
        {:else if file.state === "done"}
          {clock(file.doneMs)}
        {/if}
        {#if file.fromAgent}<span>{t("settings.transcribe.fromAgent")}</span>{/if}
      </div>
      {#if file.error}
        <p class="err" role="alert"><Ico name="warning" size={14} /><span>{t(`settings.transcribe.error.${file.error === "damaged" && file.state === "error" ? "broken" : file.error}`)}</span></p>
      {/if}
    </div>
    {#if file.state === "error"}<Button variant="secondary" size="sm" onclick={retry}>{t("common.retry")}</Button>{/if}
    <Button variant="ghost" size="sm" icon="x" aria-label={t(file.state === "queued" || running ? "settings.transcribe.stop" : "settings.transcribe.remove", { name: file.name })} title={t(file.state === "queued" || running ? "common.cancel" : "common.delete")} onclick={remove} />
  </header>

  {#if running}
    <div
      class="bar"
      class:bar--unknown={file.durationMs === 0 || file.doneMs === 0}
      role="progressbar"
      aria-labelledby="{id}-name"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={file.durationMs > 0 ? pct : undefined}
    >
      <span style:transform="translateX({file.durationMs > 0 && file.doneMs > 0 ? pct - 100 : 0}%)"></span>
    </div>
  {/if}

  {#if file.segments.length > 0}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scroller has to be reachable from the keyboard) -->
    <div class="text selectable" class:text--times={files.times} tabindex="0" role="region" aria-labelledby="{id}-name" use:scrollFade>
      {#each shown as part (part.startMs)}
        <p>{#if files.times}<span class="time">{clock(part.startMs)}</span>{/if}<span>{part.text}</span></p>
      {/each}
    </div>
  {/if}

  {#if file.state === "done"}
    <footer class="foot">
      <Button size="sm" icon="copy" onclick={copy}>{t("common.copy")}</Button>
      <Button variant="secondary" size="sm" onclick={() => save("txt")}>{t("settings.transcribe.saveText")}</Button>
      <Button variant="secondary" size="sm" onclick={() => save("srt")}>{t("settings.transcribe.saveSubtitles")}</Button>
      <button type="button" class="chip" class:chip--on={files.times} aria-pressed={files.times} onclick={() => (files.times = !files.times)}>{t("settings.transcribe.times")}</button>
    </footer>
  {/if}
</li>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 16px 16px 22px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .head__text {
    flex: 1 1 auto;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--color-ink);
    font-size: var(--text-row);
    font-weight: 600;
    line-height: var(--text-row--line-height);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state {
    display: flex;
    flex-wrap: wrap;
    gap: 0 14px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    line-height: var(--text-secondary--line-height);
  }
  .bar {
    height: 6px;
    margin-right: 4px;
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
  .bar--unknown span {
    opacity: 0.35;
    animation: pulse var(--dur-pulse) ease-in-out infinite;
  }
  .err {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 2px 0 0;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .err :global(.ico) {
    margin-top: 2px;
  }
  .text {
    max-height: 320px;
    padding-right: 8px;
    overflow-y: auto;
    color: var(--color-ink);
    font-size: var(--text-panel);
    line-height: 1.6;
    overflow-wrap: anywhere;
  }
  .text p {
    display: flex;
    gap: 12px;
    max-width: 68ch;
    margin: 0;
  }
  .text p + p {
    margin-top: 10px;
  }
  .text--times p + p {
    margin-top: 4px;
  }
  .time {
    flex: 0 0 auto;
    min-width: 44px;
    color: var(--color-ink-3);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
    line-height: calc(var(--text-panel) * 1.6);
    user-select: none;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .chip {
    height: var(--h-md);
    margin-left: auto;
    padding: 0 13px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  @media (max-width: 800px) {
    .chip {
      margin-left: 0;
    }
  }
  .chip:hover {
    background: var(--color-hover);
    color: var(--color-ink);
  }
  .chip:active {
    background: var(--color-selected);
  }
  .chip--on,
  .chip--on:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }
</style>
