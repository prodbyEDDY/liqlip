<script lang="ts">
  // Text in images (SPEC §3.12, §4; engine W2-A), two parts of the Screenshots section: the
  // switch and the language, and (`part="again"`, under Advanced) recognizing everything anew.
  // `ocr_status` is reloaded quietly on `clips:changed` (debounced 1 s), so "In the queue: N"
  // stays live. Recognition needs a language installed in Windows (`available`); without one the
  // switch says where to get it. Turning recognition off mid-reindex pauses it (no "cancelled"
  // event exists): the bar shows "paused" and resumes when it is turned back on. `unimplemented`
  // (only `?mock-unimpl=ocr` now) shows the calm "arrives in an update".
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { ocrReindex, ocrStatus } from "$lib/ipc/commands";
  import { errorCode, errorMessage } from "$lib/ipc/errors";
  import { onClipsChanged, onOcrProgress } from "$lib/ipc/events";
  import type { OcrProgress, OcrStatus } from "$lib/ipc/types";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { formatCount } from "../logic";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";

  let { part = "main" }: { part?: "main" | "again" } = $props();

  const s = $derived(settings.value!);
  let status = $state<OcrStatus | null>(null);
  let phase = $state<"loading" | "ready" | "unavailable" | "error">("loading");
  let progress = $state<OcrProgress | null>(null);
  let starting = $state(false);
  /** ocr_reindex accepted; waiting for the first ocr:progress (or a short timeout). */
  let awaiting = $state(false);
  let awaitTimer: ReturnType<typeof setTimeout> | undefined;

  async function load(quiet = false) {
    if (!quiet) phase = "loading";
    try {
      status = await ocrStatus();
      phase = "ready";
    } catch (e) {
      if (!quiet) phase = errorCode(e) === "unimplemented" ? "unavailable" : "error";
    }
  }

  $effect(() => {
    void load();
    // `progress` holds a reactive proxy of each payload, so "is it still the final one?" is
    // checked by a counter — `progress === p` was never true and the bar never went away.
    let seq = 0;
    let doneTimer: ReturnType<typeof setTimeout> | undefined;
    const off = onOcrProgress((p) => {
      awaiting = false;
      clearTimeout(awaitTimer);
      clearTimeout(doneTimer);
      const mine = ++seq;
      progress = p;
      if (p.done >= p.total) {
        doneTimer = setTimeout(() => {
          if (seq === mine) progress = null;
        }, 2500);
        void load(true);
      }
    });
    // Live queue: every recognised image emits clips:changed; refresh at most once a second.
    let refresh: ReturnType<typeof setTimeout> | undefined;
    const offClips = onClipsChanged(() => {
      clearTimeout(refresh);
      refresh = setTimeout(() => void load(true), 1000);
    });
    return () => {
      clearTimeout(awaitTimer);
      clearTimeout(doneTimer);
      clearTimeout(refresh);
      void off.then((f) => f());
      void offClips.then((f) => f());
    };
  });

  // Turned off → nothing runs (the queue stops); a pending "starting…" is dropped.
  $effect(() => {
    if (s.ocr.enabled) return;
    awaiting = false;
    clearTimeout(awaitTimer);
  });

  const unfinished = $derived(progress !== null && progress.done < progress.total);
  const running = $derived(s.ocr.enabled && (awaiting || unfinished));
  const paused = $derived(!s.ocr.enabled && unfinished);
  const canReindex = $derived(phase === "ready" && s.ocr.enabled && !!status?.available);

  // Display names of BCP-47 tags in the UI language ("ru-RU" → "русский (Россия)").
  const names = $derived.by(() => {
    try {
      return new Intl.DisplayNames([getLocale()], { type: "language" });
    } catch {
      return null;
    }
  });
  const langName = (tag: string) => names?.of(tag) ?? tag;

  const languages = $derived.by(() => {
    const tags = status?.languages ?? [];
    const opts = [{ value: "auto", label: t("settings.ocr.language.auto") }, ...tags.map((tag) => ({ value: tag, label: langName(tag) }))];
    if (!opts.some((o) => o.value === s.ocr.language)) opts.push({ value: s.ocr.language, label: langName(s.ocr.language) });
    return opts;
  });

  async function reindex() {
    starting = true;
    try {
      await ocrReindex();
      awaiting = true;
      clearTimeout(awaitTimer);
      awaitTimer = setTimeout(() => {
        awaiting = false;
        void load(true);
      }, 5000);
    } catch (e) {
      if (errorCode(e) === "unimplemented") phase = "unavailable";
      else toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      starting = false;
    }
  }

  const list = $derived((status?.languages ?? []).map(langName).join(", "));
  const none = $derived(phase === "ready" && (!status?.available || status.languages.length === 0));
  const againDesc = $derived(
    status && status.pending > 0 ? t("settings.ocr.status.pending", { n: formatCount(status.pending, getLocale()) }) : t("settings.ocr.reindex.desc"),
  );

  const pct = $derived(progress ? Math.round((progress.done / Math.max(1, progress.total)) * 100) : 0);
</script>

{#if part === "main"}
  <Group title={t("settings.ocr.group")}>
    <Row
      label={t("settings.ocr.enabled")}
      desc={t("settings.ocr.enabled.desc")}
      error={settings.message("ocr.enabled")}
      note={phase === "unavailable" ? t("settings.ocr.unavailable") : phase === "error" ? t("settings.ocr.status.error") : none ? t("settings.ocr.status.none") : null}
    >
      {#snippet control(ids)}
        <Toggle describedby={ids.describedby} checked={s.ocr.enabled} onChange={(v) => settings.set("ocr.enabled", v)} ariaLabel={t("settings.ocr.enabled")} />
      {/snippet}
    </Row>
    {#if s.ocr.enabled && !none}
      <Row label={t("settings.ocr.language")} desc={list ? t("settings.ocr.status.ready", { list }) : null} error={settings.message("ocr.language")}>
        {#snippet control(ids)}
          <div class="w-dd">
            <Dropdown
              describedby={ids.describedby}
              options={languages}
              value={s.ocr.language}
              onChange={(v) => settings.set("ocr.language", v)}
              ariaLabel={t("settings.ocr.language")}
            />
          </div>
        {/snippet}
      </Row>
    {/if}
  </Group>
{:else}
  <Row label={t("settings.ocr.reindex")} desc={againDesc} disabled={!canReindex && !running} note={none ? t("settings.ocr.reindex.needsLanguage") : null}>
    {#snippet control()}
      <Button variant="secondary" size="sm" loading={starting || running} disabled={!canReindex} onclick={reindex}>
        {running ? t("settings.ocr.reindex.running") : t("settings.ocr.reindex.button")}
      </Button>
    {/snippet}
    {#if progress}
      <div
        class="progress"
        class:progress--paused={paused}
        role="progressbar"
        aria-label={t("settings.ocr.reindex")}
        aria-valuemin={0}
        aria-valuemax={progress.total}
        aria-valuenow={progress.done}
        aria-valuetext={paused ? t("settings.ocr.reindex.paused") : undefined}
      >
        <div class="progress__bar"><span style:transform="translateX({pct - 100}%)"></span></div>
        <span class="progress__text">
          {#if paused}
            <Ico name="pause" size={12} />{t("settings.ocr.reindex.paused")}
          {:else if progress.done >= progress.total}
            {t("settings.ocr.reindex.done")}
          {:else}
            {t("settings.ocr.progress", { done: formatCount(progress.done, getLocale()), total: formatCount(progress.total, getLocale()) })}
          {/if}
        </span>
      </div>
    {/if}
  </Row>
{/if}

<style>
  .w-dd {
    width: 240px;
    max-width: 100%;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .progress__bar {
    flex: 1 1 auto;
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-track);
  }
  .progress__bar span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-ink);
    transition:
      transform var(--dur-progress) linear,
      opacity var(--dur-press) ease;
  }
  .progress--paused .progress__bar span {
    opacity: 0.35;
  }
  .progress__text {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 5px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }
</style>
