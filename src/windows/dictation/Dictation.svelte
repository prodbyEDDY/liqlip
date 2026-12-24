<script lang="ts">
  // Dictation overlay (docs/dictation.md §6): the liquid cap at the screen edge, the live text or
  // one sentence next to it. The window never takes a click or the focus; Rust shows and hides it
  // (`dictation/overlay.rs`), this page only plays the entry and the exit. Between dictations
  // nothing runs here: no loop, no timer, no animation.
  // In a browser (mock) the state switcher `DevStage.svelte` sends the events.
  import { onMount, type Component } from "svelte";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationState, settingsGet } from "$lib/ipc/commands";
  import { onDictationLevel, onDictationPartial, onDictationState, onSettingsChanged } from "$lib/ipc/events";
  import { isTauri } from "$lib/ipc/runtime";
  import type { DictationState, Settings } from "$lib/ipc/types";
  import Cap from "$lib/overlay/Cap.svelte";
  import LiveText from "$lib/overlay/LiveText.svelte";
  import { EXIT_MS, READ_MS, capState, isTimed, isVisible, messageOf, type Message } from "$lib/overlay/view";

  /** The last state worth showing; it stays while the overlay leaves. */
  let state_ = $state<DictationState | null>(null);
  /** In place (true) or gone / leaving (false). */
  let present = $state(false);
  /** Something is on screen, the exit included. */
  let awake = $state(false);
  let level = $state(0);
  let text = $state({ committed: "", tentative: "" });
  /** Kept through the fade-out. */
  let message = $state<Message | null>(null);
  let top = $state(false);
  let Dev = $state<Component | null>(null);

  let timer: ReturnType<typeof setTimeout> | undefined;

  function leave(): void {
    if (!present) return;
    present = false;
    clearTimeout(timer);
    timer = setTimeout(() => {
      awake = false;
      text = { committed: "", tentative: "" };
      level = 0;
      state_ = null;
    }, EXIT_MS);
  }

  function onState(s: DictationState): void {
    if (!isVisible(s)) return leave();
    clearTimeout(timer);
    if (state_?.session !== s.session) {
      text = { committed: "", tentative: "" };
      level = 0;
    }
    state_ = s;
    message = messageOf(s) ?? message;
    awake = present = true;
    if (isTimed(s)) timer = setTimeout(leave, READ_MS);
  }

  onMount(() => {
    const place = (s: Settings) => (top = s.dictation.overlay === "top");
    const off = [
      onDictationState(onState),
      onDictationLevel((l) => {
        if (present && l.session === state_?.session) level = l.level;
      }),
      onDictationPartial((p) => {
        if (present && p.session === state_?.session) text = { committed: p.committed, tentative: p.tentative };
      }),
      onSettingsChanged(place),
    ];
    void settingsGet().then(place).catch(() => {});
    // Fonts load on first use: have both alphabets ready before the first dictation.
    void document.fonts.load('500 14px "Inter Variable"', "Aя").catch(() => {});
    // A dictation that started before this page was ready.
    if (isTauri()) void dictationState().then((s) => !awake && onState(s)).catch(() => {});
    else void import("./DevStage.svelte").then((m) => (Dev = m.default));
    return () => {
      clearTimeout(timer);
      for (const p of off) void p.then((f) => f());
    };
  });

  const talking = $derived(state_ !== null && messageOf(state_) !== null);
  const live = $derived(!talking && (text.committed + text.tentative).trim() !== "");

  /** The overlay is never focused; should it ever get a key, no browser feature runs. */
  function onKeydown(e: KeyboardEvent): void {
    if (isBrowserShortcut(e, { find: true })) e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if Dev}<Dev />{/if}

<div class="stage" class:stage--top={top} class:stage--awake={awake}>
  <div class="words" role="status">
    <div class="capsule capsule--live" class:on={present && live}>
      <LiveText committed={text.committed} tentative={text.tentative} />
    </div>
    <div class="capsule capsule--message" class:on={present && talking}>
      {#if message}
        <Ico name={message.icon} size={16} />
        <span class="sentence">{t(message.key)}</span>
      {/if}
    </div>
  </div>
  <div class="dock" class:on={present}>
    <Cap phase={state_ ? capState(state_.phase) : "idle"} {level} icon={state_?.target?.iconUrl} active={awake} />
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  /* The window (overlay.rs SIZE 480 × 136) is flush with the work area: 12 px gap, cap 36,
     8 px, capsule 36; the rest is room for --shadow-lift. */
  .stage {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 40px;
    pointer-events: none;
  }
  .stage--top {
    flex-direction: column-reverse;
  }
  /* Out of the screen edge and back into it. */
  .dock {
    --from: 48px;
    transform: translate3d(0, var(--from), 0) scale(0.6);
    transform-origin: 50% 100%;
    opacity: 0;
    transition:
      transform 260ms var(--ease-in-out),
      opacity 200ms var(--ease-in-out) 60ms;
  }
  .dock.on {
    transform: none;
    opacity: 1;
    transition:
      transform 320ms var(--ease-pill),
      opacity 160ms var(--ease-out-soft);
  }
  .stage--top .dock {
    --from: -48px;
    transform-origin: 50% 0;
  }
  .stage--awake .dock {
    will-change: transform, opacity;
  }
  .words {
    display: grid;
    /* One column of exactly the stage width: a long text must not widen it. */
    grid-template-columns: minmax(0, 1fr);
    width: 100%;
    justify-items: center;
  }
  .capsule {
    grid-area: 1 / 1;
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    height: 36px;
    max-width: 100%;
    padding: 0 16px;
    border-radius: 999px;
    background: var(--color-raised);
    color: var(--color-ink);
    box-shadow: var(--shadow-lift);
    font-size: var(--text-panel);
    font-weight: 500;
    line-height: 20px;
    white-space: nowrap;
    opacity: 0;
    transform: translate3d(0, 10px, 0) scale(0.96);
    transition:
      transform 200ms var(--ease-out-soft),
      opacity 160ms var(--ease-out-soft);
  }
  .stage--top .capsule {
    transform: translate3d(0, -10px, 0) scale(0.96);
  }
  .capsule.on,
  .stage--top .capsule.on {
    opacity: 1;
    transform: none;
  }
  .capsule--live {
    width: 100%;
  }
  .capsule--message {
    padding-left: 12px;
    font-size: var(--text-row);
  }
  .sentence {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @media (prefers-reduced-motion: reduce) {
    .dock,
    .dock.on,
    .capsule,
    .capsule.on,
    .stage--top .capsule {
      transform: none;
    }
  }
</style>
