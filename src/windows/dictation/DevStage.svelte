<script lang="ts">
  // Browser only (never loaded in the app): sends the dictation events through the mock bus, so
  // the page under it runs exactly as with Rust. /dictation.html · ?state=<name>&theme=dark&pos=top
  // for one still state (screenshots), otherwise the buttons.
  import { onMount } from "svelte";
  import { applyThemePref } from "$lib/theme.svelte";
  import { settingsGet, settingsSet } from "$lib/ipc/commands";
  import { EVENTS } from "$lib/ipc/events";
  import { mockEmit } from "$lib/ipc/mock/bus";
  import type { DictationErrorCode, DictationPhase, DictationState, DictationOverlayPosition } from "$lib/ipc/types";

  const TEXT =
    "Привет! Давай перенесём встречу на четверг, потому что в среду я весь день в дороге и смогу нормально ответить только вечером. Скажи, пожалуйста, удобно ли тебе после обеда, часов в пять.";
  const ERRORS: DictationErrorCode[] = ["no_model", "model_loading", "model_failed", "no_mic", "mic_denied", "mic_lost", "too_short", "no_speech", "insert_failed", "elevated", "failed"];
  const PHASES: DictationPhase[] = ["starting", "listening", "transcribing", "polishing", "inserting", "idle"];
  const NOTICES = ["polish_failed", "polish_timeout", "copied"];

  const q = new URLSearchParams(location.search);
  const still = q.get("state");
  let session = 1;
  let withIcon = $state(q.get("icon") !== "0");
  let speaking: ReturnType<typeof setInterval> | undefined;

  const ICON = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18"><rect width="18" height="18" rx="4" fill="#2a7de1"/><path d="M5 6h8M5 9h8M5 12h5" stroke="#fff" stroke-width="1.5"/></svg>')}`;

  function send(phase: DictationPhase, extra: Partial<DictationState> = {}): void {
    mockEmit<DictationState>(EVENTS.dictationState, {
      phase,
      session,
      error: null,
      target: withIcon ? { exe: "c:\\notes.exe", name: "Notes", title: "", iconUrl: ICON, elevated: false } : null,
      triggerMode: "auto",
      startedAt: phase === "listening" ? Date.now() : null,
      notice: null,
      ...extra,
    });
  }

  /** Voice and words like the engine sends them: 30 levels a second, a partial every ~240 ms. */
  function speak(fast = false): void {
    clearInterval(speaking);
    const words = TEXT.split(" ");
    let n = 0;
    const partial = () => {
      const sure = Math.max(0, n - 3);
      mockEmit(EVENTS.dictationPartial, {
        session,
        committed: words.slice(0, sure).join(" ") + (sure ? " " : ""),
        tentative: words.slice(sure, n).join(" "),
      });
    };
    if (fast) {
      n = Number(q.get("words") ?? 14);
      partial();
    }
    let i = 0;
    speaking = setInterval(() => {
      i += 1;
      const s = i / 30;
      const level = Math.max(0.004, 0.09 + 0.09 * Math.sin(s * 7) * Math.sin(s * 2.3));
      mockEmit(EVENTS.dictationLevel, { session, level });
      if (!fast && i > 20 && i % 7 === 0 && n < words.length) {
        n += 1;
        partial();
      }
    }, 33);
  }

  function run(phase: DictationPhase): void {
    if (phase === "starting") session += 1;
    if (phase !== "listening") clearInterval(speaking);
    send(phase);
    if (phase === "listening") speak(still !== null);
  }

  let timers: ReturnType<typeof setTimeout>[] = [];
  function whole(): void {
    timers.forEach(clearTimeout);
    const steps: [number, DictationPhase][] = [[0, "starting"], [250, "listening"], [7000, "transcribing"], [8200, "polishing"], [10000, "inserting"], [10300, "idle"]];
    timers = steps.map(([ms, phase]) => setTimeout(() => run(phase), ms));
  }

  async function place(overlay: DictationOverlayPosition): Promise<void> {
    const s = await settingsGet();
    await settingsSet({ ...s, dictation: { ...s.dictation, overlay } });
  }

  onMount(() => {
    const theme = q.get("theme");
    if (theme === "dark" || theme === "light") setTimeout(() => applyThemePref(theme), 150);
    if (still) {
      const pos = q.get("pos");
      if (pos === "top") void place("top");
      if ((ERRORS as string[]).includes(still)) send("error", { error: still as DictationErrorCode });
      else if (NOTICES.includes(still)) send("idle", { notice: still });
      else run(still as DictationPhase);
    }
    return () => {
      clearInterval(speaking);
      timers.forEach(clearTimeout);
    };
  });
</script>

<div class="backdrop"></div>
{#if !still}
  <div class="panel">
    <button onclick={whole}>whole dictation</button>
    {#each PHASES as p (p)}<button onclick={() => run(p)}>{p}</button>{/each}
    {#each ERRORS as error (error)}<button onclick={() => send("error", { error })}>{error}</button>{/each}
    {#each NOTICES as notice (notice)}<button onclick={() => send("idle", { notice })}>{notice}</button>{/each}
    <button onclick={() => applyThemePref("light")}>light</button>
    <button onclick={() => applyThemePref("dark")}>dark</button>
    <button onclick={() => place("bottom")}>bottom</button>
    <button onclick={() => place("top")}>top</button>
    <button onclick={() => (withIcon = !withIcon)}>app icon: {withIcon ? "on" : "off"}</button>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--color-page);
  }
  .panel {
    position: fixed;
    inset: 40% 24px auto;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  button {
    height: var(--h-md);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
  }
  button:hover {
    background: var(--color-hover);
  }
</style>
