<script lang="ts">
  // "Shortcuts" on the page of a feature: the chords in use (at most three) and the way to the
  // Keys page. Chords are edited in one place only; here a conflict is only announced.
  import Kbd from "$lib/components/Kbd.svelte";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { globalKeycap } from "$lib/platform";
  import { comboKeys, type HotkeyAction } from "../logic";
  import { settings } from "../settings.svelte";
  import { shotStatusStore } from "../shotStatus.svelte";
  import LinkRow from "./LinkRow.svelte";

  interface Props {
    /** The group of the Keys page. */
    group: TranslationKey;
    /** Global shortcuts of this feature… */
    actions?: readonly HotkeyAction[];
    /** …or chords already split into words (dictation). */
    chords?: readonly string[][];
  }
  let { group, actions = [], chords: given }: Props = $props();

  const chords = $derived(
    given ?? actions.map((a) => comboKeys(settings.value?.hotkeys[a] ?? "").map(globalKeycap)).filter((c) => c.length > 0),
  );
  const conflict = $derived(actions.some((a) => settings.error(`hotkeys.${a}`) || (settings.value?.hotkeys[a] && shotStatusStore.hotkeyErrors.some((e) => e.field === `hotkeys.${a}`))));

  $effect(() => settings.watchConflicts());
</script>

<LinkRow label={t("settings.keys.link")} desc={conflict ? t("settings.keys.link.taken") : null} alert={conflict} to={{ section: "hotkeys", label: group }}>
  {#each chords.slice(0, 3) as chord, i (i)}
    <span class="chord">{#each chord as k, j (j)}{#if j > 0}<span class="plus">+</span>{/if}<Kbd>{k}</Kbd>{/each}</span>
  {:else}
    {t("settings.hotkey.none")}
  {/each}
</LinkRow>

<style>
  .chord {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .plus {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
  }
</style>
