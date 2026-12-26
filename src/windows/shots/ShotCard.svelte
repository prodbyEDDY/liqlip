<script lang="ts">
  // One QAO card (SPEC §9.4): a raised squircle r16 with a 4 px frame around the picture well
  // (r12 — concentric). The picture is the click target (→ editor) and the drag source (> 6 px →
  // PNG file into any app). On hover (v1.3): the two things a shot is taken for as words in the
  // middle — Copy · Save | In folder; the rest as icons along the bottom — Edit · Pin · Text ·
  // Delete; × in the top-left corner (24 px, inset 4: 12 + 4 = 16; Shift + × — every card, the
  // middle button anywhere on the card — this one) and beside it what is under the pointer. A shot kept out of history
  // (`clip: null`) shows its temp file (`liq://temp/<name>`) and only Copy · Save as… · ×
  // (INT-5); it can't be edited, pinned or dragged. A screen recording (§21) is its first picture with
  // the length in the corner: a click plays it, Copy · In folder · Play · Delete work on its file. The timer is a hairline in the card's own
  // frame, never over the picture; the toasts and the save notice live INSIDE the card, never over a neighbour (LT defect П-16). The window is
  // never activated, so there are no keys; every button has an `aria-label`.
  import Ico from "$lib/components/Ico.svelte";
  import type { IconName } from "$lib/icons";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { drift } from "$lib/motion";
  import type { OcrGate, Qao, ShotCmd } from "./qao";
  import { clock } from "../settings/transcribe/text";
  import { progress, type Shot } from "./stack";

  interface Props {
    shot: Shot;
    qao: Qao;
    ocr: OcrGate;
    dragging: boolean;
    /** more than one card: Shift + × closes them all */
    many: boolean;
    /** the user has already dragged a card out or clicked it to edit: no more teaching */
    learned: boolean;
  }
  let { shot, qao, ocr, dragging, many, learned }: Props = $props();

  const clip = $derived(shot.clip);
  const video = $derived(shot.video);
  const hasRecord = $derived(clip !== null);
  /** The picture answers a click and can be dragged out. */
  const live = $derived(hasRecord || video !== null);

  // ── the picture ────────────────────────────────────────────────────────────
  // Keyed by URL (not reset by an effect, which could run after a cached picture's `load`).
  let loadedSrc = $state<string | null>(null);
  let brokenSrc = $state<string | null>(null);
  const loaded = $derived(shot.preview !== null && loadedSrc === shot.preview);
  const broken = $derived(shot.preview !== null && brokenSrc === shot.preview);
  /** A picture already decoded before the listener was attached counts as loaded. */
  function settle(img: HTMLImageElement): void {
    if (img.complete && img.naturalWidth > 0) loadedSrc = img.getAttribute("src");
  }

  /** Well aspect 248 × 160; extreme shapes are shown whole (as the shelf's ImageCard does). */
  const BOX = 248 / 160;
  const fit = $derived.by(() => {
    const w = (clip ?? video)?.width;
    const h = (clip ?? video)?.height;
    if (!w || !h) return "cover";
    const r = w / h;
    return r > BOX * 2.2 || r < BOX / 2.6 || (w < 120 && h < 80) ? "contain" : "cover";
  });

  // ── the tools ──────────────────────────────────────────────────────────────
  interface Tool {
    cmd: ShotCmd;
    label: TranslationKey;
    /** the word on a big button, when the label is too long for it */
    word?: TranslationKey;
    icon: IconName;
    disabled?: boolean;
    hint?: TranslationKey;
  }
  /** What a shot is taken for — words in the middle, no aiming. */
  const main = $derived.by((): Tool[] =>
    hasRecord
      ? [
          { cmd: "copy", label: "shots.copy", icon: "copy" },
          shot.savedPath
            ? { cmd: "reveal", label: "shots.reveal", word: "shots.v13.folder", icon: "folderOpen" }
            : { cmd: "save", label: "shots.save", icon: "download" },
        ]
      : video
        ? [
            { cmd: "copy", label: "shots.copy", icon: "copy" },
            { cmd: "reveal", label: "shots.reveal", word: "shots.v13.folder", icon: "folderOpen" },
          ]
        : shot.tempPath
        ? [
            { cmd: "copy", label: "shots.copy", icon: "copy" },
            { cmd: "saveAs", label: "shots.saveAs", word: "shots.save", icon: "download" },
          ]
        : [],
  );
  /** The rest — icons along the bottom. */
  const rest = $derived.by((): Tool[] =>
    hasRecord
      ? [
          { cmd: "edit", label: "shots.edit", icon: "edit" },
          { cmd: "pin", label: "shots.pin", icon: "pin" },
          {
            cmd: "text",
            label: "shots.text",
            icon: "ocr",
            disabled: ocr !== "ready",
            hint: ocr === "off" ? "shots.textOff" : ocr === "nolang" ? "shots.textNoLang" : undefined,
          },
          { cmd: "delete", label: "shots.delete", icon: "trash" },
        ]
      : video
        ? [
            { cmd: "open", label: "shots.video.open", icon: "play" },
            { cmd: "delete", label: "shots.video.delete", icon: "trash" },
          ]
        : [],
  );
  /** The save notice takes the bottom of the card: everything goes into one row of icons above it. */
  const icons = $derived(shot.error ? [...main, ...rest] : rest);

  /** The caption beside ×: what the button under the pointer does; over the picture — what the
   *  picture itself does (drag it out, click to edit), and once that is known, its size. At once,
   *  unlike a native `title`. `""` — a button that already says it all. */
  let hot = $state<TranslationKey | "" | null>(null);
  const size = $derived.by(() => {
    const s = clip ?? video;
    return s?.width && s.height ? `${s.width} × ${s.height}` : null;
  });
  const caption = $derived(hot === "" ? null : hot ? t(hot === "shots.close" && many ? "shots.v13.closeAll" : hot) : live ? (learned && size ? size : t(video ? "shots.video.hint" : "editor.v12.qao.hint")) : null);

  function run(cmd: ShotCmd): void {
    void qao.act(shot.key, cmd);
  }

  // ── click vs drag-out (qao.ts owns the lifecycle) ──────────────────────────
  function onDown(e: PointerEvent): void {
    if (qao.press(shot.key, { button: e.button, pointerId: e.pointerId, x: e.clientX, y: e.clientY })) {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
  }
  function onMove(e: PointerEvent): void {
    if (qao.move(shot.key, { buttons: e.buttons, pointerId: e.pointerId, x: e.clientX, y: e.clientY })) {
      const el = e.currentTarget as HTMLElement;
      if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
    }
  }
  /** The middle button closes a card, as it closes a tab. */
  function onAux(e: MouseEvent): void {
    if (e.button !== 1) return;
    e.preventDefault();
    run("close");
  }
  function onUp(e: PointerEvent): void {
    qao.release(shot.key, { pointerId: e.pointerId, x: e.clientX, y: e.clientY });
  }
</script>

<!-- the middle button is a shortcut for ×, which is a real button -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="card squircle"
  class:card--dragging={dragging}
  class:card--notice={shot.error !== null}
  role="group"
  aria-label={t(video ? "shots.video.card" : "shots.card")}
  onmousedown={(e) => e.button === 1 && e.preventDefault()}
  onauxclick={onAux}
>
  <button
    type="button"
    class="thumb squircle"
    class:thumb--empty={!shot.preview || broken}
    disabled={!live}
    title={live ? undefined : t("shots.notKept.desc")}
    aria-label={video ? t("shots.video.thumb") : hasRecord ? t("shots.thumb") : t("shots.notKept")}
    onpointerdown={onDown}
    onpointermove={onMove}
    onpointerup={onUp}
    onpointercancel={() => qao.cancel()}
    onlostpointercapture={() => qao.cancel()}
    onclick={(e) => {
      if (e.detail === 0) run(video ? "open" : "edit"); // keyboard activation (browser preview only)
    }}
  >
    {#if shot.preview && !broken}
      {#if !loaded}<span class="skeleton" aria-hidden="true"></span>{/if}
      <img
        class="shot"
        class:shot--in={loaded}
        style:object-fit={fit}
        src={shot.preview}
        alt=""
        draggable="false"
        decoding="async"
        use:settle
        onload={(e) => (loadedSrc = (e.currentTarget as HTMLImageElement).getAttribute("src"))}
        onerror={(e) => (brokenSrc = (e.currentTarget as HTMLImageElement).getAttribute("src"))}
      />
    {:else}
      <span class="empty">
        <Ico name={video ? "video" : "image"} size={22} />
        {#if !live}<span class="empty__text">{t("shots.notKept")}</span>{/if}
      </span>
    {/if}
  </button>

  <span class="veil squircle" aria-hidden="true"></span>

  {#if video}
    <span class="length" class:length--away={shot.toast !== null}><Ico name="play" size={12} />{clock(video.durationMs)}</span>
  {/if}

  {#snippet glyph(tool: Tool)}
    {#if shot.busy === tool.cmd}
      <span class="spin"><Ico name="loaderCircle" size={16} /></span>
    {:else}
      <Ico name={tool.icon} size={16} />
    {/if}
  {/snippet}
  {#snippet button(tool: Tool, big: boolean)}
    <button
      type="button"
      class={big ? "word" : "tool"}
      class:word--main={big && tool.cmd === "copy"}
      class:tool--delete={tool.cmd === "delete"}
      disabled={tool.disabled || (shot.busy !== null && shot.busy !== tool.cmd)}
      aria-busy={shot.busy === tool.cmd || undefined}
      title={tool.hint ? `${t(tool.label)}. ${t(tool.hint)}` : undefined}
      aria-label={t(tool.label)}
      onpointerenter={() => (hot = big && !tool.word ? "" : tool.label)}
      onpointerleave={() => (hot = null)}
      onclick={() => run(tool.cmd)}
    >
      {@render glyph(tool)}{#if big}<span class="word__text">{t(tool.word ?? tool.label)}</span>{/if}
    </button>
  {/snippet}

  {#if main.length && !shot.error}
    <div class="words">
      {#each main as tool (tool.cmd)}{@render button(tool, true)}{/each}
    </div>
  {/if}
  {#if icons.length}
    <div class="tools" class:tools--away={shot.toast !== null && !shot.error}>
      {#each icons as tool (tool.cmd)}{@render button(tool, false)}{/each}
    </div>
  {/if}

  <button
    type="button"
    class="close"
    aria-label={t("shots.close")}
    onpointerenter={() => (hot = "shots.close")}
    onpointerleave={() => (hot = null)}
    onclick={(e) => (e.shiftKey ? qao.dismissAll() : run("close"))}
  >
    <Ico name="x" size={14} />
  </button>

  {#if shot.timeout > 0 && shot.error === null}
    <span class="timer" aria-hidden="true"
      ><span class="timer__track"><span class="timer__fill" style:transform="scaleX({progress(shot)})"></span></span></span
    >
  {/if}

  {#if caption && !(shot.toast && shot.error)}
    <div class="caption" aria-hidden="true"><span class="caption__text">{caption}</span></div>
  {/if}

  {#if shot.toast}
    <div class="toast-dock" out:drift={{ y: 8 }}>
      <div class="toast" class:toast--error={shot.toast.error} role={shot.toast.error ? "alert" : "status"}>
        <Ico name={shot.toast.icon} size={14} />
        <span class="toast__text">{t(shot.toast.key)}</span>
      </div>
    </div>
  {/if}

  {#if shot.error === "save_failed"}
    <div class="notice squircle" role="alert">
      <span class="notice__msg"><Ico name="warning" size={14} /><span>{t("shots.saveFailed")}</span></span>
      <button type="button" class="notice__action" onclick={() => run("folder")}>{t("shots.changeFolder")}</button>
    </div>
  {/if}
</div>

<style>
  /* Card = raised squircle r16 (--r-card) + 4 px frame (--pad-card) → the well is r12. It fills
     its slot (Shots.svelte), which shrinks when the work area is shorter than the stack. */
  .card {
    position: relative;
    flex: 1 1 auto;
    min-height: 0;
    width: 256px;
    padding: var(--pad-card);
    border-radius: var(--r-card);
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    transition: opacity var(--dur-press) ease;
  }
  .card--dragging {
    opacity: 0.45;
  }

  .thumb {
    --press: 1; /* pressed to be dragged out: the picture stays put */
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    overflow: hidden; /* the picture follows the well's squircle; nothing with a shadow is inside */
    border: 0;
    border-radius: var(--r-card-in);
    background: var(--color-card);
    cursor: pointer;
  }
  .thumb:disabled {
    cursor: default;
  }
  .thumb:focus-visible {
    outline-offset: -2px;
  }
  .skeleton {
    position: absolute;
    inset: 0;
    background: var(--color-track);
    animation: pulse var(--dur-pulse) ease-in-out infinite;
  }
  .shot {
    display: block;
    width: 100%;
    height: 100%;
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--dur-press) ease;
  }
  .shot--in {
    opacity: 1;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 100%;
    color: var(--color-ink-3);
  }
  .empty__text {
    font-size: var(--text-secondary);
    font-weight: 500;
  }
  /* the words take the middle on hover (a temp card whose picture is gone) */
  .card:hover .empty,
  .card:focus-within .empty {
    visibility: hidden;
  }

  /* Hover: a light veil over the picture (half the scrim) so the tools read on any shot. */
  .veil {
    position: absolute;
    inset: var(--pad-card);
    border-radius: var(--r-card-in);
    background: var(--color-scrim);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--dur-press) ease;
  }
  .card:hover .veil,
  .card:focus-within .veil {
    opacity: 0.5;
  }

  /* The length of a recording — a 24 px capsule in the corner: that is how a film is told from a picture. */
  .length {
    position: absolute;
    right: calc(2 * var(--pad-card));
    bottom: calc(2 * var(--pad-card));
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--h-sm);
    padding: 0 9px 0 7px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 500;
    pointer-events: none;
    transition: opacity var(--dur-press) ease;
  }
  .length--away {
    opacity: 0;
  }

  /* Tools: a raised capsule (40 px, padding 4, 32 px circles), centred. */
  .words,
  .tools,
  .close,
  .caption {
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--dur-press) ease;
  }
  .card:hover .words,
  .card:focus-within .words,
  .card:hover .tools,
  .card:focus-within .tools,
  .card:hover .close,
  .card:focus-within .close {
    opacity: 1;
    pointer-events: auto;
  }
  .card:hover .caption {
    opacity: 1;
  }
  .card--dragging .words,
  .card--dragging .tools,
  .card--dragging .caption,
  .card--dragging .close {
    opacity: 0;
    pointer-events: none;
  }
  /* a toast speaks where the icons are: they step aside for it, the words stay */
  .card .tools.tools--away {
    opacity: 0;
    pointer-events: none;
  }

  /* The words: 32 px capsules in the middle of the picture. */
  .words {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    pointer-events: none; /* between the words is the picture: drag it, click it */
  }
  .card:hover .words,
  .card:focus-within .words {
    pointer-events: none;
  }
  .word {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: var(--h-md);
    padding: 0 13px 0 10px;
    border: 0;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .card:hover .word,
  .card:focus-within .word {
    pointer-events: auto;
  }
  .word:hover:not(:disabled) {
    background: color-mix(in srgb, var(--color-ink) 8%, var(--color-raised));
  }
  .word--main {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .word--main:hover:not(:disabled) {
    background: var(--color-ink-hover);
  }
  .word:active:not(:disabled) {
    --press: 0.96;
  }
  .word:disabled:not([aria-busy="true"]) {
    opacity: 0.6;
  }

  /* The icons: a raised capsule (36 px, padding 4, 28 px circles) along the bottom of the picture. */
  .tools {
    position: absolute;
    bottom: calc(2 * var(--pad-card));
    left: 50%;
    z-index: 2;
    display: flex;
    align-items: center;
    padding: var(--pad-card);
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    transform: translateX(-50%);
  }
  /* With the save notice at the bottom they move into the free space above it. */
  .card--notice .tools {
    top: 34px;
    bottom: auto;
  }
  .tool,
  .close {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    transition: var(--tr-control);
  }
  .tool {
    width: 28px;
    height: 28px;
    margin: 0 2px;
  }
  .tool--delete {
    margin-left: 6px; /* destructive action set apart by space (no dividers) */
  }
  .tool:hover:not(:disabled) {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .tool:active:not(:disabled) {
    background: var(--color-hover);
    --press: 0.95;
  }
  .tool:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .tool[aria-busy="true"] {
    opacity: 1;
    color: var(--color-ink);
  }
  .tool:focus-visible,
  .word:focus-visible,
  .close:focus-visible {
    outline-offset: -2px;
  }

  /* × — a raised circle 24 px in the top-left corner, inset 4 (12 + 4 = 16: concentric). */
  .close {
    position: absolute;
    top: var(--pad-card);
    left: var(--pad-card);
    z-index: 2;
    width: calc(2 * var(--r-card-in));
    height: calc(2 * var(--r-card-in));
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
  }
  .close:hover {
    background: color-mix(in srgb, var(--color-ink) 8%, var(--color-raised));
    color: var(--color-ink);
  }
  .close:active {
    --press: 0.95;
  }

  /* Timer: a 2 px line in the middle of the card's bottom frame (4 px) — on the card's own
     surface, so it reads in both themes and never covers the shot. */
  .timer {
    position: absolute;
    right: var(--r-card);
    bottom: 1px;
    left: var(--r-card);
    height: 2px;
    pointer-events: none;
  }
  .timer__track {
    display: block;
    height: 100%;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-track);
  }
  .timer__fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-ink-3);
    transform-origin: left center;
    transition: transform var(--dur-live) linear; /* = the tick in Shots.svelte */
  }

  /* What the thing under the pointer does — a 24 px capsule in the row of ×, as far from the edge. */
  .caption {
    position: absolute;
    top: var(--pad-card);
    right: var(--pad-card);
    left: calc(var(--pad-card) + 2 * var(--r-card-in) + 4px);
    z-index: 1;
    display: flex;
    justify-content: flex-end;
  }
  .caption__text {
    overflow: hidden;
    max-width: 100%;
    height: 24px;
    padding: 0 10px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    line-height: 24px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Toast — a 32 px capsule inside the card. */
  .toast-dock {
    position: absolute;
    right: 12px;
    bottom: 12px;
    left: 12px;
    z-index: 3;
    display: flex;
    justify-content: center;
    pointer-events: none;
  }
  .toast {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    height: var(--h-md);
    padding: 0 14px 0 10px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition:
      opacity var(--dur-notice) var(--ease-out),
      transform var(--dur-notice) var(--ease-out);
  }
  .toast--error :global(.ico) {
    color: var(--color-danger);
  }
  .toast__text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @starting-style {
    .toast,
    .notice {
      opacity: 0;
      transform: translateY(8px) scale(0.97);
    }
  }

  /* Save failed — a raised squircle at the bottom, inset 4 (r12: concentric with the card);
     it stays until the card is closed (an unseen failed save must not vanish). */
  .notice {
    position: absolute;
    right: calc(2 * var(--pad-card));
    bottom: calc(2 * var(--pad-card));
    left: calc(2 * var(--pad-card));
    z-index: 3;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 8px;
    padding: 8px 8px 8px 12px;
    border-radius: calc(var(--r-card-in) - var(--pad-card));
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
    transition:
      opacity var(--dur-notice) var(--ease-out),
      transform var(--dur-notice) var(--ease-out);
  }
  .notice__msg {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .notice__msg :global(.ico) {
    color: var(--color-danger);
  }
  .notice__action {
    height: var(--h-sm);
    margin-left: auto;
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font: inherit;
    font-weight: 600;
    transition: var(--tr-control);
  }
  .notice__action:hover {
    background: var(--color-ink-hover);
  }
  .notice__action:active {
    background: var(--color-ink-active);
  }
  .notice__action:focus-visible {
    outline-offset: 2px;
  }
</style>
