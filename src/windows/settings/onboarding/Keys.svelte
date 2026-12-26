<script lang="ts">
  // The key of a step, as large as the step is about it. It turns over when Liqlip has heard it.
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    keys: string[];
    works?: boolean;
    /** What the keys lie on: the white panel, a photo, the dark panel. */
    on?: "tile" | "photo" | "cap";
  }
  let { keys, works = false, on = "tile" }: Props = $props();
</script>

<div class="keys keys--{on}" class:works>
  {#each keys as k, i (i)}<kbd>{k}</kbd>{/each}
  <span class="tick" role="status" aria-label={works ? t("onboarding.works") : undefined}>{#if works}<Ico name="check" size={26} />{/if}</span>
</div>

<style>
  .keys {
    --face: var(--color-track);
    --glyph: var(--color-ink);
    --face-on: var(--color-ink);
    --glyph-on: var(--color-paper);
    display: flex;
    align-items: center;
    gap: 10px;
  }
  /* On a photo everything is white in both themes, like the capture overlay. */
  .keys--photo {
    --face: #ffffff;
    --glyph: #222222;
    --face-on: #222222;
    --glyph-on: #ffffff;
  }
  .keys--cap {
    --face: color-mix(in srgb, var(--color-on-cap) 12%, transparent);
    --glyph: var(--color-on-cap);
    --face-on: var(--color-on-cap);
    --glyph-on: #222222;
  }
  kbd,
  .tick {
    display: grid;
    place-items: center;
    min-width: 76px;
    height: 76px;
    border-radius: 999px;
    background: var(--face);
    color: var(--glyph);
    transition:
      background-color var(--dur-move) ease,
      color var(--dur-move) ease;
  }
  kbd {
    padding: 0 30px;
    font: 500 26px / 1 var(--font-mono);
    letter-spacing: -0.02em;
    white-space: nowrap;
  }
  .keys--photo kbd {
    box-shadow: var(--shadow-over);
  }
  .works kbd {
    background: var(--face-on);
    color: var(--glyph-on);
  }
  /* The tick grows out of the last key and takes no room before that. */
  .tick {
    min-width: 0;
    width: 0;
    margin-left: -10px;
    overflow: hidden;
    opacity: 0;
    scale: 0.6;
    transition:
      width var(--dur-flow) var(--ease-out),
      margin var(--dur-flow) var(--ease-out),
      scale var(--dur-flow) var(--ease-liquid),
      opacity var(--dur-move) ease;
  }
  .works .tick {
    width: 76px;
    margin-left: 0;
    opacity: 1;
    scale: 1;
  }
  @media (max-width: 859px), (max-height: 599px) {
    kbd,
    .tick {
      height: 60px;
    }
    kbd {
      min-width: 60px;
    }
    .works .tick {
      width: 60px;
    }
    kbd {
      padding: 0 24px;
      font-size: 20px;
    }
  }
</style>
