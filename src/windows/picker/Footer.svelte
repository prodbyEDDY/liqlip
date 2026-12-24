<script lang="ts">
  // Hint row (SPEC §3.1): what happens next, for the hand that is on the shelf. Keyboard (as it
  // opens): "Enter Paste into <icon> <app>" for the real target (no target → "Enter Copy"; elevated →
  // "Copy · administrator window"), Ctrl K actions, Space preview, Shift Enter plain text. The mouse
  // moves: "Click Paste into …", "Right-click Actions", "Ctrl-click Select several" (`shelf.pointing`).
  // Several cards selected: how many go where, the actions, how to let go of them. The hints are in
  // order of importance; the ones that don't fit are left out whole.
  // On the right "Stack N" (click → the stack popover, again → closes it; also a drop target for
  // dragged cards; shown at 0 while "Collect new copies" is on, with a dot). A 32 px row with 4 px side padding: its 24 px keycaps / status capsules sit
  // 16 px from the panel's bottom corners — concentric (12 + 16 = 28). Hidden when
  // `settings.picker.hints` is off.
  import Ico from "$lib/components/Ico.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import { getLocale, t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { shelf } from "./shelf.svelte";
  import { selection } from "./selection.svelte";
  import { overlays } from "./overlays.svelte";
  import { drag } from "./drag.svelte";
  import { feed } from "./feed.svelte";
  import { clickPastes } from "./actions.svelte";
  import { pluralCategory } from "./format";
  import { keyLabel } from "./keyNames";
  import { elsewhereLabel, offerLabel } from "./offer";

  let iconFailed = $state(false);
  $effect(() => {
    void shelf.target?.iconUrl;
    iconFailed = false;
  });

  const target = $derived(shelf.target);
  const stackCount = $derived(shelf.stack.items.length);
  /** "Collect new copies" is on: the stack indicator stays visible (even at 0) and pulses a dot. */
  const collecting = $derived(shelf.capture.collectToStack);
  /** The grid is known to be empty (nothing found, first run, an error). */
  const nothing = $derived(!feed.pending && (feed.status === "error" || (feed.status === "ready" && feed.count === 0)));
  const selected = $derived(selection.ids.size);
  const many = $derived(selected > 1);
  /** The mouse is in the hand (and no selection waits for Enter): say what its buttons do. */
  const mouse = $derived(shelf.pointing && !many);
  /** What the main key / a click does: paste into the target, or only copy. */
  const pastes = $derived(!!target && !target.elevated && (!mouse || clickPastes()));
  const count = $derived(many ? t(`picker.count.items.${pluralCategory(selected, getLocale())}` as TranslationKey, { n: selected }) : "");
</script>

<footer class="footer">
  <div class="hints">
    {#if drag.active}
      <!-- The one moment to say where a card can go. -->
      <span class="hint hint--main"><span class="hint__label hint__subtext">{t(shelf.manual && drag.ids.length === 1 ? "picker.use.hint.place" : "picker.v12.hint.drop")}</span></span>
    {:else if nothing}
      <!-- No record to act on: only what Enter would really do. -->
      {#if shelf.otherLayout !== null}
        <span class="hint hint--main"><Kbd>Enter</Kbd><span class="hint__label hint__subtext">{t("picker.v12.otherLayout", { text: shelf.otherLayout })}</span></span>
      {:else if shelf.offeredFilter && !shelf.searchEmpty}
        <span class="hint hint--main"><Kbd>Enter</Kbd><span class="hint__label hint__subtext">{offerLabel(shelf.offeredFilter)}</span></span>
      {:else if shelf.elsewhere}
        <span class="hint hint--main"><Kbd>Enter</Kbd><span class="hint__label hint__subtext">{elsewhereLabel(shelf.elsewhere)}</span></span>
      {/if}
    {:else}
      <span class="hint hint--main">
        <Kbd>{mouse ? t("picker.v12.mouse.click") : "Enter"}</Kbd>
        {#if pastes && target}
          <span class="hint__label">{many ? t("picker.v12.hint.pasteMany", { count }) : t("picker.hint.pasteInto")}</span>
          <span class="target" title={target.title}>
            {#if target.iconUrl && !iconFailed}
              <img src={target.iconUrl} alt="" onerror={() => (iconFailed = true)} />
            {:else}
              <Ico name="appWindow" size={14} />
            {/if}
            <span class="target__name">{target.name}</span>
          </span>
        {:else}
          <span class="hint__label">{many ? t("picker.v12.hint.copyMany", { count }) : t("picker.hint.copy")}</span>
          {#if target?.elevated}
            <span class="hint__sub" title={`${t("picker.hint.elevated")} · ${target.title}`}
              ><Ico name="shield" size={13} /><span class="hint__subtext">{t("picker.hint.elevated")}</span></span
            >
          {/if}
        {/if}
      </span>
      {#if mouse}
        <span class="hint hint--actions"><Kbd>{t("picker.v12.mouse.right")}</Kbd><span class="hint__label">{t("picker.hint.actions")}</span></span>
        {#if !clickPastes()}
          <span class="hint hint--second"><Kbd>{t("picker.v12.mouse.double")}</Kbd><span class="hint__label">{t("picker.preview.paste")}</span></span>
        {/if}
        {#if feed.mode === "clips"}
          <span class="hint hint--second"><Kbd>{t("picker.v12.mouse.ctrl")}</Kbd><span class="hint__label">{t("picker.v12.hint.selectMany")}</span></span>
        {/if}
      {:else}
        <span class="hint hint--actions"><Kbd>{keyLabel("Ctrl K")}</Kbd><span class="hint__label">{t("picker.hint.actions")}</span></span>
        {#if many}
          <span class="hint hint--second"><Kbd>Esc</Kbd><span class="hint__label">{t("picker.v12.hint.deselect")}</span></span>
        {:else}
          <!-- While something is typed Space is a space: the preview is on Ctrl+Y. -->
          <span class="hint hint--second"><Kbd>{keyLabel(shelf.draft ? "Ctrl Y" : "Space")}</Kbd><span class="hint__label">{t("picker.hint.preview")}</span></span>
          {#if feed.mode === "clips"}
            <span class="hint hint--second"><Kbd>{keyLabel("⇧ ↵")}</Kbd><span class="hint__label">{t("picker.hint.plain")}</span></span>
          {/if}
        {/if}
      {/if}
    {/if}
  </div>

  <div class="status">
    {#if stackCount > 0 || drag.active || collecting}
      <button
        type="button"
        class="status__btn"
        class:status__btn--collect={collecting && !drag.active}
        class:status__btn--drop={drag.active}
        class:status__btn--over={drag.active && drag.over === "stack"}
        data-drop={drag.active ? "stack" : undefined}
        title={t(collecting ? "picker.hint.stackCollecting" : "picker.hint.stackTitle")}
        aria-haspopup="dialog"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => (overlays.isOpen("stack") ? overlays.close(overlays.layers.find((l) => l.kind === "stack")) : overlays.open("stack"))}
      >
        {#if collecting}<span class="status__dot" aria-hidden="true"></span>{/if}
        <Ico name="stack" size={12} />
        <span class="status__label">{t("picker.hint.stack")}</span>
        <span class="status__n">{stackCount}</span>
      </button>
    {/if}
  </div>
</footer>

<style>
  .footer {
    container-type: inline-size;
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: space-between;
    height: var(--h-md);
    margin-top: 4px;
    padding: 0 4px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    white-space: nowrap;
  }
  /* Hints in priority order (target first). One that doesn't fit wraps onto a second line
     that is clipped away whole — a hint shows completely or not at all, and the target app's
     name never gets squeezed to make room for a secondary hint. The 4 px block padding keeps
     the first line where a single line would sit (24 px keycaps centred in the 32 px row). */
  .hints {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
    min-width: 0;
    height: var(--h-md);
    padding-block: calc((var(--h-md) - var(--h-sm)) / 2);
    overflow: hidden;
  }
  .hint {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .hint--main {
    flex: 0 1 auto;
    max-width: 100%;
  }
  .hint__label {
    color: var(--color-ink-2);
  }
  .hint__sub {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    color: var(--color-ink-2);
  }
  /* The ellipsis needs the text in its own box (a flex container never shows one). */
  .hint__subtext {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .target {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 16px;
    /* Squeezed by "N selected": the name ellipsizes, nothing spills onto the next hint. */
    overflow: hidden;
    color: var(--color-ink);
    font-weight: 600;
  }
  .target img {
    flex: 0 0 auto;
    width: 16px;
    height: 16px;
    object-fit: contain;
  }
  .target__name {
    min-width: 0;
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .status {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 6px;
  }
  .status:has(button) {
    margin-left: 12px;
  }
  .status__btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: var(--h-sm);
    padding: 0 10px 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    transition: var(--tr-control);
  }
  .status__btn:hover {
    background: var(--color-hover);
  }
  .status__n {
    font-variant-numeric: tabular-nums;
  }
  .status__dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--color-ink);
  }
  .status__btn--drop {
    transform: scale(1.04);
  }
  .status__btn--over {
    background: var(--color-ink);
    color: var(--color-paper);
  }

  /* An edge panel: the main hint and the way to everything else, in full — bare keycaps without
     their words would teach nothing. */
  @container (max-width: 600px) {
    .hint--second,
    .hints:has(~ .status > button) .hint--actions {
      display: none;
    }
    .hints {
      column-gap: 10px;
    }
    .hint {
      gap: 6px;
    }
    .hints :global(.kbd) {
      padding: 0 6px;
    }
  }
  @container (max-width: 330px) {
    .hint--actions,
    .status__label {
      display: none;
    }
    .target__name {
      max-width: 120px;
    }
  }
</style>
