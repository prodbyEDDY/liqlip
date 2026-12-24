<script lang="ts">
  // The card surface: ONE squircle tile (r16 = panel radius − panel padding) — the content on
  // top, untouched, and a 32 px meta row at the bottom that carries everything else: the source
  // (app icon · name, or the title given with F2), ♥ and one quiet fact the content doesn't show
  // (a file's format, how many files). Nothing ever lies over the content: the digits of a held
  // Ctrl and the ✓ of a selection stand in the place of the app icon, the hover tools
  // (`CardActions`) in the place of the fact.
  // States are tone + lift: hover → card-hover; current (keyboard cursor, what Enter acts on) →
  // lifted card whose meta row is an ink capsule, like the active pill — it reads over a picture
  // or a colour as well as over text; multi-selected → wash + ✓, or, with several, the number the
  // card is pasted at. The capsule is inset 4 px: concentric with the card (12 + 4 = 16).
  // It is a listbox `option`: focus stays in the search field (combobox) and the current card
  // is announced through `aria-activedescendant`. Interactive extras (hover tools, the rename
  // field) are rendered by `Card.svelte` as siblings, not inside the option.
  import type { Snippet } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import type { IconName } from "$lib/icons";
  import { t } from "$lib/i18n/index.svelte";
  import Hl from "./Hl.svelte";

  interface Props {
    id: number;
    title: string;
    terms: readonly string[];
    /** Accessible name of the card (kind + title + preview start). */
    label: string;
    tooltip: string;
    appIcon: string | null;
    /** Glyph when there is no app icon (snippets: a document, screenshots: a camera). */
    fallbackIcon?: IconName;
    /** What the content doesn't show: a file's format, how many files. */
    fact?: string | null;
    favorite?: boolean;
    /** Keyboard cursor (what Enter acts on). */
    current?: boolean;
    /** Member of the multi-selection (✓). */
    checked?: boolean;
    /** Its place among several selected ones (1…): they are pasted in this order. */
    place?: number | null;
    hovered?: boolean;
    /** The hover tools lie over the end of the meta row: keep it free. */
    tools?: boolean;
    dragging?: boolean;
    /** Digit 1…9 while Ctrl is held. */
    digit?: number | null;
    /** Insertion marker while reordering Favorites. */
    dropSide?: "start" | "end" | null;
    /** Hide the title (the rename field covers the meta row). */
    renaming?: boolean;
    children: Snippet;
    onpointerdown?: (e: PointerEvent) => void;
    onclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }
  let {
    id,
    title,
    terms,
    label,
    tooltip,
    appIcon,
    fallbackIcon = "appWindow",
    fact = null,
    favorite = false,
    current = false,
    checked = false,
    place = null,
    hovered = false,
    tools = false,
    dragging = false,
    digit = null,
    dropSide = null,
    renaming = false,
    children,
    onpointerdown,
    onclick,
    oncontextmenu,
  }: Props = $props();

  let iconFailed = $state(false);
  $effect(() => {
    void appIcon;
    iconFailed = false;
  });
</script>

<!-- Keyboard users act through the search field (combobox) and the window key map; the
     option itself is never focused (aria-activedescendant). -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="card squircle"
  class:is-current={current}
  class:is-checked={checked}
  class:is-hovered={hovered}
  class:is-dragging={dragging}
  id={`card-${id}`}
  role="option"
  tabindex="-1"
  aria-selected={current || checked}
  aria-label={label}
  data-card={id}
  {onpointerdown}
  {onclick}
  {oncontextmenu}
  onmousedown={(e) => e.preventDefault()}
>
  <div class="card__preview">
    {@render children()}
  </div>
  <div class="meta" class:meta--tools={tools} title={tooltip}>
    <span class="meta__app">
      {#if digit}
        <span class="meta__mark meta__mark--digit" aria-hidden="true">{digit}</span>
      {:else if checked && place !== null && place < 100}
        <span class="meta__mark meta__mark--digit" class:meta__mark--two={place > 9} aria-hidden="true">{place}</span>
      {:else if checked}
        <span class="meta__mark" aria-hidden="true"><Ico name="check" size={13} /></span>
      {:else if appIcon && !iconFailed}
        <img class="meta__appimg" src={appIcon} alt="" loading="lazy" decoding="async" draggable="false" onerror={() => (iconFailed = true)} />
      {:else}
        <Ico name={fallbackIcon} size={14} />
      {/if}
    </span>
    <span class="meta__title" class:meta__title--hidden={renaming}><Hl text={title} {terms} /></span>
    {#if !tools}
      {#if favorite}
        <span class="meta__fav" title={t("picker.card.favorite")}><Ico name="heart" size={12} /></span>
      {/if}
      {#if fact}<span class="meta__fact">{fact}</span>{/if}
    {/if}
  </div>
  {#if dropSide}
    <span class="card__drop card__drop--{dropSide}" aria-hidden="true"></span>
  {/if}
</div>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: 100%;
    overflow: clip;
    border-radius: var(--r-card);
    background: var(--color-card);
    outline: none;
    cursor: grab;
    /* No transition: hovering and the arrow keys sweep over cards all day long — the state
       must be where the eye and the finger already are. */
  }
  .card.is-hovered {
    background: var(--color-card-hover);
  }
  .card.is-checked {
    background: color-mix(in srgb, var(--color-ink) 9%, var(--color-card));
  }
  /* Keyboard cursor: lifted (shadow; the tile moves up 2 px in Grid.svelte), a brighter face and
     the ink capsule of the meta row. No ring. */
  .card.is-current {
    background: var(--color-card-lift);
    box-shadow: var(--shadow-lift);
  }
  .card.is-current.is-checked {
    background: color-mix(in srgb, var(--color-ink) 6%, var(--color-card-lift));
  }
  .card.is-dragging {
    opacity: 0.45;
    box-shadow: none;
  }
  .card:active {
    cursor: grabbing;
  }

  .card__preview {
    position: relative;
    flex: 1 1 auto;
    min-height: 0;
    overflow: hidden;
  }

  .meta {
    position: relative;
    display: flex;
    flex: 0 0 32px; /* = layout.ts CARD_FOOTER */
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 0 12px 0 8px; /* the icon's centre is the capsule's end centre (4 + 12 = 16) */
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
  }
  /* The end of the row belongs to the tools (3 × 28 px, `CardActions`). */
  .meta--tools {
    padding-right: calc(var(--pad-card) + var(--tools-w, 84px) + 4px);
  }
  .meta > * {
    position: relative;
  }
  .is-current .meta {
    color: color-mix(in srgb, var(--color-paper) 66%, transparent);
  }
  .is-current .meta::before {
    position: absolute;
    inset: var(--pad-card);
    border-radius: 999px;
    background: var(--color-ink);
    content: "";
  }
  .meta__app {
    display: flex;
    flex: 0 0 16px;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
  }
  .meta__appimg {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  /* A Ctrl digit or ✓: a 20 px ink circle in the icon's place, 6 px from the card's corner (10 + 6 =
     16). On the current card (already ink) it is the inverse, 18 px — inset 3 px in the capsule. */
  .meta__mark {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .is-current .meta__mark {
    width: 18px;
    height: 18px;
    background: var(--color-paper);
    color: var(--color-ink);
  }
  .meta__mark--digit {
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
    font-weight: 600;
    line-height: 1;
  }
  .meta__mark--two {
    font-size: var(--text-micro);
    letter-spacing: -0.04em;
  }
  .meta__title {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--color-ink-2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .is-current .meta__title {
    color: var(--color-paper);
    font-weight: 500;
  }
  .meta__title :global(.hl) {
    color: inherit;
  }
  .is-current .meta__title :global(.hl) {
    background: color-mix(in srgb, var(--color-paper) 26%, transparent);
  }
  .meta__title--hidden {
    visibility: hidden;
  }
  .meta__fav {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--color-ink);
  }
  .is-current .meta__fav {
    color: var(--color-paper);
  }
  .meta__fav :global(path) {
    fill: currentColor;
  }
  .meta__fact {
    flex: 0 0 auto;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--text-meta);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .card__drop {
    position: absolute;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 999px;
    background: var(--color-ink);
  }
  .card__drop--start {
    left: 2px;
  }
  .card__drop--end {
    right: 2px;
  }
</style>
