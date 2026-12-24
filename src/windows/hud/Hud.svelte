<script lang="ts">
  // HUD toast (SPEC §1, ARCHITECTURE §7): a monochrome capsule at the cursor, never focused
  // (Rust shows the window with SWP_NOACTIVATE; it is click-through). Each `hud:show` shows
  // the toast for ~1.4 s, then the exit transition runs and Rust hides the window at 1.66 s.
  // `text` (FIX-07) is the paste chord of the target app for the {keys} chip; without it the
  // chip says Ctrl+V. A `countdown` (W6-F) draws its seconds as a large digit at the capsule's
  // end instead of the chip; ticks only swap the digit. Browser preview on the mock:
  // /hud.html?kind=copied (static) · &text=Shift%2BInsert · ?kind=countdown&text=3 · ?demo=1.
  import { onMount } from "svelte";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import Ico from "$lib/components/Ico.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { onHudShow } from "$lib/ipc/events";
  import type { HudShow } from "$lib/ipc/types";
  import { triggerParts } from "../settings/dictation/logic";
  import { HUD_KINDS, KIND_ICON, KIND_KEY, VISIBLE_MS, countdownDigit, isSameToast, keysLabel, previewFromQuery, segments } from "./toast";

  const preview = typeof location !== "undefined" ? previewFromQuery(location.search) : { toast: null, demo: false };

  let toast = $state<HudShow | null>(preview.toast);
  let visible = $state(preview.toast !== null);
  /** Re-keys the capsule so a different toast plays its entry again. */
  let seq = $state(0);
  let hideTimer: ReturnType<typeof setTimeout> | undefined;

  function present(next: HudShow, autoHide = true): void {
    // The same toast keeps its capsule (no second entry) but takes the new payload — a
    // countdown's next second.
    if (!isSameToast(toast, visible, next)) seq += 1;
    toast = next;
    visible = true;
    clearTimeout(hideTimer);
    if (autoHide) hideTimer = setTimeout(() => (visible = false), VISIBLE_MS);
  }

  // onMount, not $effect: present() reads state, which an effect would track and re-run on.
  onMount(() => {
    const off = onHudShow((p) => present(p));
    // ?demo=1 — every kind in turn with the real timing (checks the motion in a browser).
    let i = 0;
    const demoToast = (kind: HudShow["kind"]): HudShow => (kind === "countdown" ? { kind, text: "3" } : { kind });
    const demo = preview.demo ? setInterval(() => present(demoToast(HUD_KINDS[i++ % HUD_KINDS.length])), 2200) : undefined;
    if (preview.demo) present(demoToast(HUD_KINDS[i++]));
    return () => {
      clearTimeout(hideTimer);
      clearInterval(demo);
      void off.then((f) => f());
    };
  });

  const parts = $derived(toast ? segments(t(KIND_KEY[toast.kind])) : []);
  /** "RAlt" → "Right Alt", as the settings call it. */
  const keyWords = (input: string) => triggerParts(input).map((p) => ("key" in p ? t(p.key) : p.text)).join(" + ");
  const keys = $derived(!toast ? "" : toast.kind === "dictation_ready" ? keyWords(toast.text ?? "") : keysLabel(toast, t("hud.pasteKeys")));
  const digit = $derived(toast ? countdownDigit(toast) : null);
  const countdown = $derived(toast?.kind === "countdown");

  /** The HUD is never focused; should it ever get a key, no browser feature runs (FIX-15). */
  function onKeydown(e: KeyboardEvent): void {
    if (isBrowserShortcut(e, { find: true })) e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="stage">
  {#if toast}
    {#key seq}
      <div
        class="hud"
        class:out={!visible}
        class:hud--keys-end={parts.at(-1)?.kind === "keys" && !countdown}
        class:hud--digit-end={parts.at(-1)?.kind === "keys" && countdown && digit !== null}
        role="status"
        aria-live="polite"
      >
        <span class="hud__icon"><Ico name={KIND_ICON[toast.kind]} size={16} /></span>
        <span class="msg">
          {#each parts as part, i (i)}
            {#if part.kind === "keys"}
              {#if countdown}
                {#if digit !== null}
                  {#key digit}<span class="hud__digit">{digit}</span>{/key}
                {/if}
              {:else}<Kbd>{keys}</Kbd>{/if}
            {:else}<span class="msg__text">{part.text.trim()}</span>{/if}
          {/each}
        </span>
      </div>
    {/key}
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  /* The window is larger than the capsule (picker/geometry.rs HUD_SIZE 440×112): the
     transparent margin (36 px above/below, ≥ 24 px at the sides) holds --shadow-pop, so the
     shadow is never visibly cut by the window edge (at 24 px its 38 px blur is under 2 %
     alpha). The capsule is 40 px tall, centred, at most 392 px wide — the longest message
     (RU "Окно администратора — нажмите" + "Ctrl+Shift+V", 379 px) fits without an ellipsis
     (W3-D; it was cut to "нажм…" at 376). Its icon circle (32 px) and a trailing keycap
     (24 px) are inset so they stay concentric with the capsule ends (16 + 4 = 20,
     12 + 8 = 20). */
  .stage {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }
  .hud {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    max-width: calc(100% - 48px);
    box-sizing: border-box;
    padding: 4px 18px 4px 4px;
    border-radius: 999px;
    background: var(--color-raised);
    color: var(--color-ink);
    box-shadow: var(--shadow-pop);
    font-size: var(--text-row);
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
    transition:
      opacity var(--dur-notice) var(--ease-out),
      transform var(--dur-notice) var(--ease-out);
  }
  @starting-style {
    .hud {
      opacity: 0;
      transform: translateY(6px) scale(0.96);
    }
  }
  .hud--keys-end {
    padding-right: 8px;
  }
  /* Countdown: the seconds in an ink circle as large as the icon's, at the other end and
     inset the same 4 px (16 + 4 = 20, concentric); each tick pops the new digit in. */
  .hud--digit-end {
    padding-right: 4px;
  }
  .hud__digit {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    margin-left: 4px;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font-family: var(--font-mono);
    font-size: 18px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1;
    transition: transform var(--dur-notice) var(--ease-liquid);
  }
  @starting-style {
    .hud__digit {
      transform: scale(0.85);
    }
  }
  .hud.out {
    opacity: 0;
    transform: translateY(6px) scale(0.97); /* back the way it came, faster */
    transition-duration: var(--dur-exit);
  }
  .hud__icon {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .msg {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  /* Room for descenders: `overflow` cuts at the line box ("Recording" lost its tail at 1). */
  .msg__text {
    min-width: 0;
    line-height: 1.4;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
