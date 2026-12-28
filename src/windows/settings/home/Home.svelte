<script lang="ts">
  // "All settings": every page as a live card. A click grows the card into its page. The search of
  // the sidebar leaves the cards that have what is looked for, under the name of what was found.
  // Arrows move between the cards by their places, Enter opens.
  import { en } from "$lib/i18n/en";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { moveFocus } from "$lib/arrowNav";
  import { nav } from "../nav.svelte";
  import { searchPlaces } from "../search";
  import { CARDS, sectionTitleKey, type SectionKey } from "../sections";
  import Mini from "./Mini.svelte";

  const descOf = (key: TranslationKey) => (`${key}.desc` in en ? t(`${key}.desc` as TranslationKey) : "");
  /** Section → the best place in it. */
  const hits = $derived.by(() => {
    if (nav.query.trim() === "") return null;
    const best = new Map<SectionKey, TranslationKey>();
    for (const p of searchPlaces(nav.query, t, descOf)) if (!best.has(p.section)) best.set(p.section, p.label);
    return best;
  });
  const cards = $derived(hits ? CARDS.filter((k) => hits.has(k)) : CARDS);

  let grid = $state<HTMLElement>();

  function open(key: SectionKey, e: MouseEvent) {
    const label = hits?.get(key);
    nav.query = "";
    if (label) return nav.go({ section: key, label });
    // detail 0 — Enter or Space: what answers a key is not animated.
    if (e.detail === 0) return nav.go({ section: key, label: sectionTitleKey(key) });
    nav.enter(key, (e.currentTarget as HTMLElement).getBoundingClientRect());
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (arrow keys only move the focus between the cards) -->
<div class="grid" bind:this={grid} onkeydown={(e) => grid && moveFocus(e, grid, ".card__open")}>
  {#each cards as key (key)}
    {@const name = t(hits?.get(key) ?? sectionTitleKey(key))}
    <div class="card card--{key} squircle">
      <button type="button" class="card__open squircle" data-card={key} aria-label={name} onclick={(e) => open(key, e)}></button>
      <Mini of={key} />
      <span class="card__name" aria-hidden="true">{name}</span>
    </div>
  {:else}
    <p class="none">{t("settings.home.none")}</p>
  {/each}
</div>

<style>
  .grid {
    display: grid;
    grid-auto-rows: 136px;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--gap-float);
  }
  .card {
    position: relative;
    border-radius: var(--r-live);
    background: var(--color-tile);
    transition:
      box-shadow var(--dur-move) ease,
      translate var(--dur-move) var(--ease-out);
  }
  .card:hover {
    box-shadow: var(--shadow-float);
    translate: 0 -2px;
  }
  .card > :global(.mini) {
    pointer-events: none;
  }
  .card > :global(.mini--general) {
    pointer-events: auto;
  }
  .card__open {
    position: absolute;
    z-index: 1;
    inset: 0;
    border: 0;
    border-radius: inherit;
    background: transparent;
  }
  .card > :global(.mini--screenshot) {
    overflow: hidden;
    border-radius: inherit;
    corner-shape: squircle;
  }
  .card--dictation {
    grid-column: span 2;
    background: var(--color-cap);
    color: var(--color-on-cap);
  }
  /* It closes the grid: the last row is never one card and two holes. */
  .card--about {
    grid-column: 1 / -1;
  }
  .card__name {
    position: absolute;
    right: 18px;
    bottom: 13px;
    left: 18px;
    overflow: hidden;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.3;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
  .card--dictation .card__name {
    color: inherit;
  }
  /* On the photo: a white plate, like the size beside the frame. */
  .card--screenshot .card__name {
    right: auto;
    bottom: 12px;
    left: 12px;
    max-width: calc(100% - 24px);
    padding: 4px 10px;
    border-radius: 999px;
    background: #ffffff;
    color: #222222;
  }
  .none {
    grid-column: 1 / -1;
    align-self: center;
    margin: 0;
    color: var(--color-ink-2);
    text-align: center;
  }
  @media (min-width: 1240px) {
    .grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
    .card--about {
      grid-column: auto;
    }
  }
  @media (max-width: 799px) {
    .grid {
      grid-auto-rows: 124px;
    }
  }
</style>
