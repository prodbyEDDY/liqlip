<script lang="ts">
  // Hover tools (SPEC §3.2): Copy · Favorite · ⋯ at the end of the card's meta row — over the
  // quiet fact, never over the content. Only for the card under a moving pointer: the keyboard has
  // its keys (hint row). Plain icons on a card, paper icons on the current card's ink capsule; the
  // pressable area is the full height of the row (28 × 32).
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    favorite: boolean;
    /** Snippets have no favorite flag. */
    canFavorite?: boolean;
    /** Over the ink capsule of the current card. */
    inverse?: boolean;
    oncopy: () => void;
    onfavorite?: () => void;
    onmore: (e: MouseEvent) => void;
  }
  let { favorite, canFavorite = true, inverse = false, oncopy, onfavorite, onmore }: Props = $props();

  const favLabel = $derived(t(favorite ? "picker.card.unfavorite" : "picker.card.favoriteAdd"));
</script>

<div class="actions" class:actions--inverse={inverse} role="toolbar" aria-label={t("picker.card.actions")}>
  <button type="button" title={t("picker.card.copy")} aria-label={t("picker.card.copy")} onmousedown={(e) => e.preventDefault()} onclick={oncopy}>
    <Ico name="copy" size={14} />
  </button>
  {#if canFavorite && onfavorite}
    <button
      type="button"
      class:active={favorite}
      title={favLabel}
      aria-label={favLabel}
      aria-pressed={favorite}
      onmousedown={(e) => e.preventDefault()}
      onclick={onfavorite}
    >
      <Ico name="heart" size={14} />
    </button>
  {/if}
  <button type="button" title={t("picker.card.more")} aria-label={t("picker.card.more")} aria-haspopup="menu" onmousedown={(e) => e.preventDefault()} onclick={onmore}>
    <Ico name="more" size={14} />
  </button>
</div>

<style>
  .actions {
    position: absolute;
    right: var(--pad-card);
    bottom: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    height: 32px; /* = layout.ts CARD_FOOTER */
  }
  .actions button {
    position: relative;
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--color-ink-2);
  }
  /* The visible answer is a 24 px circle: concentric in the card's corner (12 + 4 = 16). */
  .actions button::before {
    position: absolute;
    top: 4px;
    left: 2px;
    width: 24px;
    height: 24px;
    border-radius: 999px;
    background: transparent;
    content: "";
    transition: var(--tr-control);
  }
  .actions button :global(.ico) {
    position: relative;
  }
  .actions button:hover {
    color: var(--color-ink);
  }
  .actions button:hover::before {
    background: var(--color-hover);
  }
  .actions button:active {
    --press: 0.95;
  }
  .actions button:focus-visible {
    border-radius: 999px;
    outline-offset: -4px;
  }
  .actions .active {
    color: var(--color-ink);
  }
  .actions .active :global(path) {
    fill: currentColor;
  }
  .actions--inverse button {
    color: color-mix(in srgb, var(--color-paper) 78%, transparent);
  }
  .actions--inverse button:hover,
  .actions--inverse .active {
    color: var(--color-paper);
  }
  .actions--inverse button:hover::before {
    background: color-mix(in srgb, var(--color-paper) 20%, transparent);
  }
  .actions--inverse button:focus-visible {
    outline-color: var(--color-paper);
  }
</style>
