<script lang="ts">
  // QAO root (SPEC §9.4, ARCHITECTURE §18.8): the thumbnail stack after a shot. Rust (W6-B) builds
  // the `shots` window on the first shot, shows it without activation in the bottom corner of the
  // shot's monitor and sizes it from `shots_hud_layout({height})`; this page owns the stack
  // (`qao.ts`), its timers and the buttons. The window is never activated — no keys reach it in
  // Tauri. Window = stack + a transparent BLEED (24 px) on every side for the shadows (stack.ts).
  // First shot (INT-5): Rust keeps `shot:added` until this page has subscribed and asked
  // `shots_pending()` — the answer is every shot that came before.
  // Browser preview on the mock: /shots.html — small mock buttons add shots (also a failed save
  // and a shot kept out of history).
  import { onMount, untrack } from "svelte";
  import { flip } from "svelte/animate";
  import { quartInOut } from "svelte/easing";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import { refuseDrop } from "$lib/dropGuard";
  import { t } from "$lib/i18n/index.svelte";
  import {
    clipCopy,
    clipDetail,
    clipDragOut,
    clipOcr,
    clipsDelete,
    ocrStatus,
    recordFile,
    settingsGet,
    settingsOpen,
    shotCapture,
    shotEdit,
    shotPin,
    shotReveal,
    shotSave,
    shotsHudHide,
    shotsHudLayout,
    shotsPending,
    shotTempCopy,
    shotTempSaveAs,
    textCopy,
  } from "$lib/ipc/commands";
  import { onClipsChanged, onSettingsChanged, onShotAdded, onShotEnd, onShotSession } from "$lib/ipc/events";
  import { isTauri } from "$lib/ipc/runtime";
  import type { Settings, ShotAdded } from "$lib/ipc/types";
  import { drift, duration, motionDuration } from "$lib/motion";
  import { createQao, initialState } from "./qao";
  import ShotCard from "./ShotCard.svelte";
  import { BLEED, GAP } from "./stack";

  const qs = $state(initialState());

  /** The caption "drag into a chat · click to edit" teaches once (as the pin's tooltip does); whoever
   *  has done either sees the size of the shot there. */
  const LEARNED = "liqlip.shots.learned";
  let learned = $state(false);
  try {
    learned = localStorage.getItem(LEARNED) === "1";
  } catch {
    /* blocked storage: the hint stays */
  }
  function learn(): void {
    if (learned) return;
    learned = true;
    try {
      localStorage.setItem(LEARNED, "1");
    } catch {
      /* as above */
    }
  }

  const qao = createQao(qs, {
    clipCopy,
    clipDetail,
    clipDragOut: async (ids) => {
      const out = await clipDragOut(ids);
      if (out === "dropped") learn();
      return out;
    },
    clipOcr,
    clipsDelete,
    textCopy,
    shotEdit: async (id) => {
      await shotEdit(id);
      learn();
    },
    shotPin,
    shotSave,
    shotReveal,
    shotTempCopy,
    shotTempSaveAs,
    recordFile: async (id, action) => {
      const out = await recordFile(id, action);
      if (action === "open" || out === "dropped") learn();
      return out;
    },
    shotsHudLayout,
    shotsHudHide,
    settingsOpen,
    now: () => performance.now(),
    later: (fn, ms) => {
      const h = setTimeout(fn, ms);
      return () => clearTimeout(h);
    },
  });

  const mock = !isTauri();

  // ── settings and text recognition ──────────────────────────────────────────
  let ocrEnabled = true;
  let ocrAvailable = true;
  function gateOcr(): void {
    qs.ocr = !ocrEnabled ? "off" : ocrAvailable ? "ready" : "nolang";
  }
  function refreshOcr(): void {
    ocrStatus()
      .then((s) => {
        ocrAvailable = s.available;
        gateOcr();
      })
      .catch((e) => console.error("[shots] ocr_status", e));
  }
  function applySettings(s: Settings): void {
    qs.timeout = s.screenshot.timeout;
    qs.corner = s.screenshot.corner;
    ocrEnabled = s.ocr.enabled;
    gateOcr();
    refreshOcr();
  }

  // ── mock buttons (browser only) ────────────────────────────────────────────
  let devNext: "failed" | "temp" | "video" | null = null;
  let devSeq = 0;
  function devAdd(kind: "plain" | "failed" | "temp" | "video"): void {
    devNext = kind === "plain" ? null : kind;
    void shotCapture("screen").catch((e) => console.error("[shots] mock shot_capture", e));
  }
  function devShape(p: ShotAdded): ShotAdded {
    const kind = devNext;
    devNext = null;
    // a failed save leaves no saved path on the record either (Rust never sets it), so the card
    // offers Save, not Show in folder
    if (kind === "failed") return { ...p, clip: p.clip && { ...p.clip, meta: { ...p.clip.meta, shot: p.clip.meta.shot && { ...p.clip.meta.shot, savedPath: null } } }, savedPath: null, error: "save_failed" };
    if (kind === "temp") return { ...p, clip: null, savedPath: null, tempPath: `C:\\Users\\me\\AppData\\Local\\Temp\\Liqlip\\shots\\mock-${++devSeq}.png` };
    if (kind === "video") {
      const id = ++devSeq;
      return { ...p, clip: null, tempPath: `C:\\Users\\me\\AppData\\Local\\Temp\\Liqlip\\shots\\mock-${id}.png`, video: { id, path: "C:\\Users\\me\\Pictures\\Liqlip\\Liqlip.mp4", durationMs: 42_000, width: 1920, height: 1080 } };
    }
    return p;
  }

  onMount(() => {
    void settingsGet()
      .then(applySettings)
      .catch((e) => console.error("[shots] settings_get", e));
    const added = onShotAdded((p) => qao.add(mock ? devShape(p) : p));
    // Subscribed → claim what came before (Rust emits nothing until this call, so no shot is
    // lost or shown twice).
    void added
      .then(() => shotsPending())
      .then((list) => list.forEach((p) => qao.add(p)))
      .catch((e) => console.error("[shots] shots_pending", e));
    const offs = [
      added,
      onShotSession(() => qao.sessionStarted()),
      onShotEnd(() => qao.sessionEnded()),
      onClipsChanged((p) => void qao.clipsChanged(p)),
      onSettingsChanged(applySettings),
    ];
    const onVisibility = () => qao.setHidden(document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    onVisibility();
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      offs.forEach((p) => void p.then((off) => off()));
    };
  });

  // The timers tick only while there is a stack (the window lives hidden between shots).
  const ticking = $derived(qs.items.length > 0);
  $effect(() => {
    if (!ticking) return;
    untrack(() => qao.tick()); // the tick reads the stack — it must not become this effect's dependency
    const timer = setInterval(() => qao.tick(), 100);
    return () => {
      clearInterval(timer);
      qao.stopClock();
    };
  });

  /** WebView2 browser keys (reload, print, …) never run in this window (FIX-15). */
  function onKeydown(e: KeyboardEvent): void {
    if (isBrowserShortcut(e, { find: true })) e.preventDefault();
  }

  const side = $derived(qs.corner === "right" ? 1 : -1);
</script>

<!-- nothing drops here: a card released back over the stack is a cancelled drag, not "dropped" (W7-R4) -->
<svelte:window onkeydown={onKeydown} ondragenter={refuseDrop} ondragover={refuseDrop} ondrop={refuseDrop} />

<main class="stage" class:stage--right={qs.corner === "right"} style:--bleed="{BLEED}px" style:--gap="{GAP}px">
  {#if qs.items.length}
    <section
      class="stack"
      aria-label={t("shots.region")}
      onpointerenter={() => qao.enter()}
      onpointermove={() => qao.enter()}
      onpointerleave={() => qao.leave()}
    >
      {#each qs.items as shot (shot.key)}
        <div
          class="slot"
          animate:flip={{ duration: motionDuration(duration.move), easing: quartInOut }}
          in:drift|global={{ y: 24, duration: duration.notice }}
          out:drift|global={{ x: 24 * side }}
        >
          <ShotCard {shot} {qao} ocr={qs.ocr} dragging={qs.dragging === shot.key} many={qs.items.length > 1} {learned} />
        </div>
      {/each}
    </section>
  {/if}
</main>

{#if mock}
  <div class="dev" role="group" aria-label={t("shots.dev.tools")}>
    <span class="dev__label">{t("shots.dev.tools")}</span>
    <button type="button" onclick={() => devAdd("plain")}>{t("shots.dev.add")}</button>
    <button type="button" onclick={() => devAdd("failed")}>{t("shots.dev.addFailed")}</button>
    <button type="button" onclick={() => devAdd("temp")}>{t("shots.dev.addTemp")}</button>
    <button type="button" onclick={() => devAdd("video")}>{t("shots.dev.addVideo")}</button>
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  /* The window is the stack plus BLEED on every side (stack.ts → W6-B). The stack is anchored at
     the bottom: the window grows upward and a new card comes in at the bottom. */
  .stage {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-end;
    padding: var(--bleed);
    pointer-events: none;
  }
  .stage--right {
    align-items: flex-end;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-height: 0;
    max-height: 100%;
    pointer-events: auto;
  }
  /* The slot carries the list motion; the card inside it shrinks with the slot when the work area
     is shorter than the requested stack (flex), never below its own minimum. */
  .slot {
    display: flex;
    flex: 0 1 168px;
    flex-direction: column;
    min-height: 96px;
  }

  /* Browser preview only (the mock): a quiet capsule row at the top-left. */
  .dev {
    position: fixed;
    top: 12px;
    left: 12px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    font-size: var(--text-secondary);
  }
  .dev__label {
    padding: 0 8px 0 10px;
    color: var(--color-ink-3);
    font-family: var(--font-mono);
    font-size: var(--text-meta);
  }
  .dev button {
    height: var(--h-md);
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-weight: 600;
  }
  .dev button:hover {
    background: var(--color-hover);
  }
  .dev button:active {
    background: var(--color-selected);
  }
</style>
