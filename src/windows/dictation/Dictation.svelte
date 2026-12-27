<script lang="ts">
  // Dictation overlay (docs/dictation.md §6): the parts and the events. All motion is
  // `$lib/overlay/stage.ts`. The window never takes the focus, and a click only on an open card (the
  // text had nowhere to go, docs/dictation.md §3.10); Rust shows and hides it
  // (`dictation/overlay.rs`). Between dictations nothing runs here: no loop, no timer.
  // In a browser (mock) the scenario buttons are `DevStage.svelte`.
  import { flushSync, onMount, type Component } from "svelte";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { scrollFade } from "$lib/scrollFade";
  import { dictationCardClose, dictationCardCopy, dictationCardReplace, dictationCardShown, dictationState, settingsGet } from "$lib/ipc/commands";
  import { onDictationLevel, onDictationPartial, onDictationState, onSettingsChanged } from "$lib/ipc/events";
  import { isTauri } from "$lib/ipc/runtime";
  import type { DictationCard, DictationState, Settings } from "$lib/ipc/types";
  import { prefersReducedMotion } from "$lib/motion";
  import { BODY, Stage, type CardParts, type Parts } from "$lib/overlay/stage";
  import { messageOf, type Message } from "$lib/overlay/view";

  const el = $state({} as Parts);
  const cardEl = $state({} as CardParts);
  /** Kept through the fade-out. */
  let message = $state<Message | null>(null);
  let card = $state<DictationCard | null>(null);
  let copyFailed = $state(false);
  /** The selection is gone: only copying is left. */
  let replaceFailed = $state(false);
  let busy = $state(false);
  const canReplace = $derived(!!card?.canReplace && !replaceFailed);
  let top = $state(false);
  let Dev = $state<Component | null>(null);

  onMount(() => {
    const stage = new Stage({ ...el, card: { ...cardEl } }, prefersReducedMotion());
    let seen = false;
    const show = (s: DictationState) => {
      seen = true;
      stage.setState(s, () => {
        if (s.card) [card, copyFailed, replaceFailed] = [s.card, false, false];
        else message = messageOf(s);
        flushSync();
        if (!s.card) return el.message.offsetWidth;
        cardEl.words.scrollTop = 0;
        const height = cardEl.words.offsetHeight;
        void dictationCardShown(BODY.height + height).catch(() => {});
        return height;
      });
    };
    const place = (s: Settings) => {
      top = s.dictation.overlay === "top";
      stage.setTop(top);
    };
    const off = [
      onDictationState(show),
      onDictationLevel((l) => stage.setLevel(l.session, l.level)),
      onDictationPartial((p) => stage.setText(p.session, p.committed + p.tentative)),
      onSettingsChanged(place),
    ];
    void settingsGet().then(place).catch(() => {});
    // Fonts load on first use: have both alphabets ready before the first dictation.
    void document.fonts.load('450 14px "Inter Variable"', "Aя").catch(() => {});
    // A dictation that started before this page was ready.
    if (isTauri()) void dictationState().then((s) => !seen && show(s)).catch(() => {});
    else void import("./DevStage.svelte").then((m) => (Dev = m.default));
    return () => {
      stage.destroy();
      for (const p of off) void p.then((f) => f());
    };
  });

  /** Both close the card, with the check mark. */
  async function take(how: "copy" | "replace"): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await (how === "copy" ? dictationCardCopy() : dictationCardReplace());
    } catch {
      if (how === "copy") copyFailed = true;
      else replaceFailed = true;
    } finally {
      busy = false;
    }
  }

  /** The overlay is never focused; should it ever get a key, no browser feature runs. */
  function onKeydown(e: KeyboardEvent): void {
    if (isBrowserShortcut(e, { find: true })) e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if Dev}<Dev />{/if}

<div class="group" class:group--top={top} bind:this={el.group}>
  <canvas class="halo" bind:this={el.halo}></canvas>
  <div class="half half--left"><div class="pill" bind:this={el.leftPill}></div></div>
  <div class="half half--right"><div class="pill" bind:this={el.rightPill}></div></div>
  <div class="text" bind:this={el.textRight}>
    <div class="text-start" bind:this={el.textLeft}>
      <span class="line" bind:this={el.line}></span>
      <div class="beam" bind:this={el.beam}></div>
      <div class="veil veil--start" bind:this={el.startVeil}></div>
    </div>
    <div class="veil veil--end" bind:this={el.endVeil}></div>
  </div>

  <canvas class="rim" bind:this={el.rim}></canvas>
  <div class="disc" bind:this={el.disc}><canvas bind:this={el.liquid}></canvas></div>

  <div class="clip" bind:this={el.messageRight}>
    <div class="clip" bind:this={el.messageLeft}>
      <div class="message" role="status" bind:this={el.message}>
        {#if message}
          <Ico name={message.icon} size={16} />
          <span class="sentence">{t(message.key)}</span>
        {/if}
      </div>
    </div>
  </div>

  <div class="sheet" bind:this={cardEl.sheet}>
    <div class="words" dir="auto" use:scrollFade bind:this={cardEl.words}>{card?.text ?? ""}</div>
  </div>
  <div class="row" bind:this={cardEl.row}>
    <span class="caption" role="status">{card ? t(replaceFailed ? "dictation.card.replaceFailed" : `dictation.card.${card.kind}`) : ""}</span>
    <button class="close" aria-label={t("dictation.card.close")} onclick={() => void dictationCardClose()}><Ico name="x" size={16} /></button>
    {#if canReplace}
      <button class="second" disabled={busy} onclick={() => take("copy")}>{t(copyFailed ? "dictation.card.copyFailed" : "dictation.card.copy")}</button>
    {/if}
    <button class="main" disabled={busy} bind:this={cardEl.main} onclick={() => take(canReplace ? "replace" : "copy")}>
      <Ico name={canReplace ? "check" : "copy"} size={16} />
      {t(canReplace ? "dictation.card.replace" : copyFailed ? "dictation.card.copyFailed" : "dictation.card.copy")}
    </button>
  </div>

  <div class="check" bind:this={el.check}>
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M2 8.6 6.1 12.7 14 3.6" pathLength="1" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" bind:this={el.tick} />
    </svg>
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  /* The window (overlay.rs SIZE 480 × 400) is flush with the work area: a 24 px gap, the 44 px
     capsule, the rest is room for the shadow, the light and the card the capsule grows into. The capsule is a dark object in both
     themes, like the cap of Liquid Tools: it is read over any window. */
  .group {
    --body: var(--color-ink);
    --light: var(--color-ink);
    --lift: 0 2px 6px rgb(0 0 0 / 0.06), 0 8px 20px rgb(0 0 0 / 0.12);
    position: fixed;
    left: calc(50% - 200px);
    bottom: 24px;
    width: 400px;
    height: 44px;
    color: var(--color-white);
    pointer-events: none;
    will-change: transform, opacity;
  }
  .group--top {
    top: 24px;
    bottom: auto;
  }
  :global([data-theme="dark"]) .group {
    --body: var(--color-card-lift);
    --light: var(--color-white);
    --lift: 0 2px 6px rgb(0 0 0 / 0.3), 0 8px 20px rgb(0 0 0 / 0.4);
  }
  .halo {
    position: absolute;
    inset: -24px;
    width: 448px;
    height: 92px;
    color: var(--light);
  }
  /* Two halves of one pill, each seen up to the centre: apart = narrow, together = full. */
  .half {
    position: absolute;
    top: calc(68px - 100vh);
    bottom: -28px;
    width: 240px;
    overflow: hidden;
  }
  .half--left {
    left: -40px;
  }
  .half--right {
    left: 200px;
  }
  .group--top .half {
    top: -28px;
    bottom: calc(68px - 100vh);
  }
  /* The radius of the capsule is the radius of the card: growing, it only gets longer. */
  .pill {
    position: absolute;
    bottom: 28px;
    width: 400px;
    height: 44px;
    border-radius: 22px;
    background: var(--body);
    box-shadow: var(--lift);
    will-change: transform;
  }
  .group--top .pill {
    top: 28px;
    bottom: auto;
  }
  .half--left .pill {
    left: 40px;
  }
  .half--right .pill {
    left: -200px;
  }
  /* Over the text, so the fading edges do not cut it. */
  .rim {
    position: absolute;
    inset: 0;
    width: 400px;
    height: 44px;
  }
  /* Wider than the text by 4 px a side: the overshoot and the blur of a letter are not cut. */
  .text {
    position: absolute;
    left: 0;
    top: 0;
    width: 360px;
    height: 44px;
    overflow: hidden;
    font-size: var(--text-panel);
    color: color-mix(in srgb, var(--color-white) 88%, var(--body));
    font-weight: 450;
    line-height: 44px;
    will-change: transform, opacity;
  }
  .text-start {
    position: absolute;
    inset: 0 0 0 14px;
    overflow: hidden;
    will-change: transform;
  }
  .line {
    position: absolute;
    left: 4px;
    top: 0;
    white-space: pre;
    will-change: transform;
  }
  .line:global([dir="rtl"]) {
    left: auto;
    right: 4px;
  }
  /* The body's own colour over the line: a fading edge without a mask layer. */
  .veil {
    position: absolute;
    top: 10px;
    bottom: 10px;
    width: 26px;
    opacity: 0;
  }
  .veil--start {
    left: 0;
    background: linear-gradient(to right, var(--body), transparent);
  }
  .veil--end {
    right: 0;
    background: linear-gradient(to left, var(--body), transparent);
  }
  /* Claude reads the line: dimmed, except under the light. */
  .beam {
    position: absolute;
    left: -396px;
    top: 10px;
    bottom: 10px;
    width: 1138px;
    opacity: 0;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--body) 52%, transparent) calc(50% - 110px),
      transparent calc(50% - 24px),
      transparent calc(50% + 24px),
      color-mix(in srgb, var(--body) 52%, transparent) calc(50% + 110px)
    );
    will-change: transform, opacity;
  }
  .disc {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: rgb(255 255 255 / 0.13);
    will-change: transform, opacity;
  }
  .disc canvas {
    display: block;
    width: 28px;
    height: 28px;
  }
  .clip {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  .message {
    position: absolute;
    left: 0;
    top: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    height: 44px;
    max-width: 400px;
    padding: 0 18px 0 14px;
    font-size: var(--text-row);
    font-weight: 500;
    line-height: 20px;
    white-space: nowrap;
  }
  .sentence {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sheet {
    position: absolute;
    left: 0;
    bottom: 44px;
    width: 400px;
    height: 0;
    overflow: hidden;
  }
  .group--top .sheet {
    top: 44px;
    bottom: auto;
  }
  /* Hangs on the edge that moves. */
  .words {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    box-sizing: border-box;
    max-height: min(300px, 100vh - 92px);
    padding: 16px 18px 6px;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: rgb(255 255 255 / 0.24) transparent;
    font-size: var(--text-panel);
    font-weight: 450;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: color-mix(in srgb, var(--color-white) 92%, var(--body));
  }
  .group--top .words {
    top: auto;
    bottom: 0;
    padding: 6px 18px 16px;
  }
  .row {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px 0 18px;
  }
  .caption {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-secondary);
    color: color-mix(in srgb, var(--color-white) 60%, var(--body));
  }
  .row button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 28px;
    border: 0;
    border-radius: 999px;
    font: inherit;
    font-size: var(--text-row);
    font-weight: 500;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .row button:focus-visible {
    outline: 2px solid var(--color-white);
    outline-offset: 2px;
  }
  .row button:active {
    transform: scale(0.97);
  }
  .row button:disabled {
    opacity: 0.6;
  }
  .second {
    padding: 0 12px;
    background: rgb(255 255 255 / 0.13);
    color: var(--color-white);
  }
  .second:hover {
    background: rgb(255 255 255 / 0.2);
  }
  .main {
    padding: 0 12px 0 10px;
    background: var(--color-white);
    color: var(--body);
  }
  .main:hover {
    background: color-mix(in srgb, var(--color-white) 88%, var(--body));
  }
  .close {
    width: 28px;
    background: transparent;
    color: color-mix(in srgb, var(--color-white) 60%, var(--body));
  }
  .close:hover {
    background: rgb(255 255 255 / 0.13);
    color: var(--color-white);
  }
  .check {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }
  .check path {
    stroke-dasharray: 1;
  }
</style>
