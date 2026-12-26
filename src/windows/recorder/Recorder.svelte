<script lang="ts">
  // The bar of a screen recording (SPEC §9.11, ARCHITECTURE §21): the time, pause, stop. Rust builds the
  // window for each recording, shows it without activation and keeps it out of the picture; it says
  // when the phase changes (`record:state`), the seconds run here. No keys reach the bar: the shortcut
  // of the recording and the tray stop it too. Drag it by any free place.
  // Browser preview on the mock: /recorder.html (?mock-record=recording|paused|saving, ?mock-mic=0)
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { refuseDrop } from "$lib/dropGuard";
  import { t } from "$lib/i18n/index.svelte";
  import { recordPause, recordState, recordStop } from "$lib/ipc/commands";
  import { onRecordState } from "$lib/ipc/events";
  import { isTauri } from "$lib/ipc/runtime";
  import type { RecordState } from "$lib/ipc/types";
  import { clock } from "../settings/transcribe/text";

  let s = $state.raw<RecordState | null>(null);
  /** When `s` was right, and now. */
  let at = 0;
  let now = $state(0);
  /** Stop or cancel was pressed: one press is enough. */
  let leaving = $state(false);

  const runs = $derived(s?.phase === "recording");
  const elapsed = $derived((s?.elapsedMs ?? 0) + (runs ? Math.max(0, now - at) : 0));

  function apply(next: RecordState): void {
    at = now = performance.now();
    s = next;
  }

  $effect(() => {
    if (!runs) return;
    const timer = setInterval(() => (now = performance.now()), 200);
    return () => clearInterval(timer);
  });

  onMount(() => {
    let alive = true;
    let heard = false;
    let off: (() => void) | null = null;
    void onRecordState((p) => {
      heard = true;
      apply(p);
    })
      .then((f) => (alive ? (off = f) : f()))
      .then(() => recordState())
      .then((p) => alive && !heard && apply(p))
      .catch((e) => console.error("[recorder] record_state", e));
    return () => {
      alive = false;
      off?.();
    };
  });

  function stop(): void {
    leaving = true;
    void recordStop().catch((e) => {
      leaving = false;
      console.error("[recorder] record_stop", e);
    });
  }

  function pause(): void {
    void recordPause(runs).catch((e) => console.error("[recorder] record_pause", e));
  }

  function onDown(e: PointerEvent): void {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button") || !isTauri()) return;
    e.preventDefault();
    void getCurrentWindow()
      .startDragging()
      .catch((err) => console.error("[recorder] startDragging", err));
  }
</script>

<svelte:window ondragenter={refuseDrop} ondragover={refuseDrop} ondrop={refuseDrop} oncontextmenu={(e) => e.preventDefault()} />

{#if s && s.phase !== "idle"}
  <div class="bar" role="toolbar" tabindex="-1" aria-label={t("recorder.label")} onpointerdown={onDown}>
    {#if s.phase === "countdown"}
      {#key s.countdown}<span class="count" role="timer">{s.countdown}</span>{/key}
      <span class="words">{t("recorder.soon")}</span>
      <button type="button" class="word word--quiet" disabled={leaving} onclick={stop}>{t("common.cancel")}</button>
    {:else if s.phase === "saving"}
      <span class="spin lead"><Ico name="loaderCircle" size={18} /></span>
      <span class="words" role="status">{t("recorder.saving")}</span>
    {:else}
      <i class="dot" class:dot--runs={runs} aria-hidden="true"></i>
      <span class="time" role="timer" class:time--paused={!runs}>{clock(elapsed)}</span>
      {#if s.mic}<span class="mic" role="img" aria-label={t("recorder.mic")} title={t("recorder.mic")}><Ico name="mic" size={16} /></span>{/if}
      <span class="gap"></span>
      <button type="button" class="round" disabled={leaving} aria-label={t(runs ? "recorder.pause" : "recorder.resume")} title={t(runs ? "recorder.pause" : "recorder.resume")} onclick={pause}>
        <Ico name={runs ? "pause" : "play"} size={18} />
      </button>
      <button type="button" class="word" disabled={leaving} onclick={stop}><i class="square" aria-hidden="true"></i>{t("recorder.stop")}</button>
    {/if}
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  /* The window is the bar and its shadow margin (src-tauri/src/record/window.rs: BAR, BLEED). */
  .bar {
    --w: 292px;
    --h: 52px;
    --bleed: 24px;
    position: fixed;
    top: var(--bleed);
    left: var(--bleed);
    display: flex;
    align-items: center;
    gap: 8px;
    width: var(--w);
    height: var(--h);
    padding: 0 8px 0 20px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    cursor: grab;
  }
  .bar:active {
    cursor: grabbing;
  }
  .count,
  .time {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .count {
    min-width: 16px;
    font-size: var(--text-panel);
    text-align: center;
    transition:
      opacity var(--dur-notice) var(--ease-out),
      transform var(--dur-notice) var(--ease-out);
  }
  @starting-style {
    .count {
      opacity: 0;
      transform: scale(1.4);
    }
  }
  .time {
    font-size: var(--text-row);
  }
  .time--paused {
    color: var(--color-ink-3);
  }
  .words {
    flex: 1;
    min-width: 0;
    font-size: var(--text-row);
    font-weight: 500;
  }
  .lead,
  .mic {
    display: inline-flex;
  }
  .mic {
    color: var(--color-ink-2);
  }
  .gap {
    flex: 1;
  }
  .dot {
    width: 10px;
    height: 10px;
    margin-right: 2px;
    border-radius: 999px;
    background: var(--color-ink-3);
  }
  .dot--runs {
    background: var(--color-ink);
    animation: pulse var(--dur-pulse) ease-in-out infinite;
  }
  .round,
  .word {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    height: var(--h-lg);
    padding: 0;
    border: 0;
    border-radius: 999px;
    font: inherit;
    font-size: var(--text-row);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .round {
    width: var(--h-lg);
    background: transparent;
    color: var(--color-ink-2);
  }
  .round:hover:not(:disabled) {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .round:active:not(:disabled) {
    background: var(--color-hover);
  }
  .word {
    gap: 8px;
    padding: 0 16px 0 14px;
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .word:hover:not(:disabled) {
    background: var(--color-ink-hover);
  }
  .word:active:not(:disabled) {
    background: var(--color-ink-active);
  }
  .word--quiet {
    padding: 0 16px;
    background: var(--color-track);
    color: var(--color-ink);
  }
  .word--quiet:hover:not(:disabled) {
    background: var(--color-hover);
  }
  .word--quiet:active:not(:disabled) {
    background: var(--color-selected);
  }
  .round:disabled,
  .word:disabled {
    opacity: 0.45;
  }
  .square {
    width: 10px;
    height: 10px;
    border-radius: 2.5px;
    background: currentColor;
  }
</style>
