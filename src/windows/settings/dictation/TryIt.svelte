<script lang="ts" module>
  export type TryPhase = "idle" | "starting" | "listening" | "working" | "done" | "error";
</script>

<script lang="ts">
  // The "Try it" row: speak and see the text; nothing is inserted anywhere (`dictation_try_*`). The
  // words come live (`dictation:partial`) when the settings show them. The session may also end
  // by itself — the time limit or silence (→ fetch the text), Esc or the tray (→ start over).
  import { onDestroy } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationCancel, dictationTryStart, dictationTryStop } from "$lib/ipc/commands";
  import { onDictationPartial, onDictationState } from "$lib/ipc/events";
  import type { DictationErrorCode, DictationPartial, DictationResult } from "$lib/ipc/types";
  import { seconds } from "./format";
  import Row from "../ui/Row.svelte";
  import LevelMeter from "./LevelMeter.svelte";
  import { dictErrorCode } from "./logic";

  interface Props {
    /** Why it cannot run yet (no model); the button is off while this is set. */
    blocked?: string | null;
    /** Lets the page free the microphone . */
    onPhase?: (phase: TryPhase) => void;
  }
  let { blocked = null, onPhase }: Props = $props();

  let phase = $state<TryPhase>("idle");
  let partial = $state.raw<DictationPartial | null>(null);
  let result = $state.raw<DictationResult | null>(null);
  let error = $state<DictationErrorCode | null>(null);
  let elapsed = $state(0);
  let silent = $state(false);
  /** Session of this attempt (events of other dictations are not ours). */
  let mine: number | null = null;
  let run = 0;

  function set(next: TryPhase) {
    if (next === "idle") partial = null;
    phase = next;
    onPhase?.(next);
  }
  function fail(code: DictationErrorCode) {
    error = code;
    set("error");
  }

  $effect(() => {
    const offs = [
      onDictationState((s) => {
        if (phase === "starting" && (s.phase === "starting" || s.phase === "listening")) mine = s.session;
        if (phase !== "listening" || s.session !== mine) return;
        if (s.phase === "error") {
          run++;
          void dictationTryStop().catch(() => {});
          fail(s.error ?? "failed");
        } else if (s.phase === "idle") {
          run++;
          set("idle");
        } else if (s.phase !== "listening" && s.phase !== "starting") void stop();
      }),
      onDictationPartial((p) => {
        if (phase === "listening" && (mine === null || p.session === mine)) partial = p;
      }),
    ];
    return () => offs.forEach((o) => void o.then((f) => f()));
  });

  $effect(() => {
    if (phase !== "listening") return;
    const from = Date.now();
    elapsed = 0;
    const timer = setInterval(() => (elapsed = Math.floor((Date.now() - from) / 1000)), 250);
    return () => clearInterval(timer);
  });

  async function start() {
    const id = ++run;
    partial = null;
    result = null;
    error = null;
    mine = null;
    silent = false;
    set("starting");
    try {
      await dictationTryStart();
      if (id === run) set("listening");
    } catch (e) {
      if (id === run) fail(dictErrorCode(e));
    }
  }

  async function stop() {
    if (phase !== "listening") return;
    const id = run;
    set("working");
    try {
      const r = await dictationTryStop();
      if (id !== run) return;
      if (r.error) return fail(r.error);
      if (!r.text.trim()) return fail("no_speech");
      result = r;
      set("done");
    } catch (e) {
      if (id === run) fail(dictErrorCode(e));
    }
  }

  function cancel() {
    run++;
    void dictationCancel().catch(() => {});
    set("idle");
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || (phase !== "listening" && phase !== "starting")) return;
    e.preventDefault();
    e.stopPropagation();
    cancel();
  }

  onDestroy(() => {
    if (phase === "listening" || phase === "starting" || phase === "working") cancel();
  });

  const clock = $derived(`${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, "0")}`);
</script>

<svelte:window onkeydown={onKey} />

<Row label={t("settings.dict.try")} desc={blocked ?? t("settings.dict.try.desc")}>
  {#snippet control()}
    {#if phase === "listening"}
      <LevelMeter on onSilence={(s) => (silent = s)} />
      <span class="clock">{clock}</span>
      <Button variant="primary" onclick={stop}>{t("settings.dict.try.stop")}</Button>
    {:else}
      <Button variant="secondary" icon="mic" loading={phase === "starting" || phase === "working"} disabled={!!blocked} onclick={start}>
        {t(phase === "done" || phase === "error" ? "settings.dict.try.again" : phase === "working" ? "settings.dict.try.recognizing" : "settings.dict.try.start")}
      </Button>
    {/if}
  {/snippet}
  {#if phase !== "idle"}
    <div class="screen squircle reveal" class:screen--quiet={!result && !partial} aria-live="polite" aria-busy={phase === "working"}>
      {#if phase === "error" && error}
        <span class="screen__err"><Ico name="warning" size={16} />{t(`settings.dict.error.${error}`)}</span>
      {:else if result}
        <span class="selectable">{result.text}</span>
        <span class="meta">
          {t("settings.dict.try.time", { rec: seconds(result.recognitionMs), audio: seconds(result.audioMs) })}
          {#if result.polishMs > 0}<span>{t("settings.dict.try.polish", { n: seconds(result.polishMs) })}</span>{/if}
        </span>
      {:else if partial && (partial.committed || partial.tentative)}
        <span>{partial.committed} <span class="screen__guess">{partial.tentative}</span></span>
      {:else if phase === "working"}
        {t("settings.dict.try.working")}
      {:else}
        {t(silent ? "settings.dict.try.silent" : "settings.dict.try.listening")}
      {/if}
    </div>
  {/if}
</Row>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 68px;
    padding: 12px 14px;
    border-radius: var(--r-field);
    background: var(--color-track);
    color: var(--color-ink);
    font-size: var(--text-panel);
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .screen--quiet {
    color: var(--color-ink-2);
    font-size: var(--text-row);
  }
  .screen__guess {
    color: var(--color-ink-3);
  }
  .screen__err {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--color-ink);
    font-weight: 600;
  }
  .screen__err :global(.ico) {
    margin-top: 2px;
  }
  .clock {
    min-width: 34px;
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 12px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }
</style>
