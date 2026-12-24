<script lang="ts">
  // Dictation → Text: what happens to the words on this computer (docs/dictation.md §7) — the
  // switches, the replacement table and the vocabulary.
  import { onMount } from "svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import { dict } from "./dict.svelte";
  import ListFile from "./ListFile.svelte";
  import Replacements from "./Replacements.svelte";
  import Vocabulary from "./Vocabulary.svelte";

  onMount(() => dict.open());
  const d = $derived(settings.value!.dictation);
  const rules = ["punctuation", "capitalization", "removeFillers", "voiceCommands"] as const;
  /** The model gives bare words: the switch can keep signs, not invent them. */
  const bare = $derived(dict.activeReady && dict.active?.punctuation === false);
</script>

<Group title={t("settings.dict.rules")} desc={t("settings.dict.rules.desc")}>
  {#each rules as key (key)}
    <Row
      label={t(`settings.dict.${key}`)}
      desc={t(`settings.dict.${key}.desc`)}
      error={settings.message(`dictation.${key}`)}
      note={key === "punctuation" && bare && d.punctuation ? t("settings.dict.punctuation.bare", { name: dict.active!.name }) : null}
    >
      {#snippet control(ids)}
        <Toggle checked={d[key]} onChange={(v) => settings.set(`dictation.${key}`, v)} ariaLabel={t(`settings.dict.${key}`)} describedby={ids.describedby} />
      {/snippet}
    </Row>
  {/each}
</Group>

<Group title={t("settings.dict.replacements")} desc={t("settings.dict.replacements.desc")}>
  {#snippet aside()}<ListFile kind="replacements" />{/snippet}
  <Replacements />
</Group>

<Group title={t("settings.dict.vocabulary")} desc={t("settings.dict.vocabulary.desc")}>
  {#snippet aside()}<ListFile kind="vocabulary" />{/snippet}
  <Vocabulary />
</Group>

<p class="more">
  {t("settings.dict.rules.claude")}
  <button type="button" class="link" onclick={() => nav.follow({ section: "claude" })}>{t("settings.dict.rules.claudeLink")}</button>
</p>

<style>
  .more {
    margin: 16px 16px 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .link {
    padding: 0 2px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-decoration-color: var(--color-ink-3);
    text-underline-offset: 3px;
  }
  .link:hover {
    text-decoration-color: currentColor;
  }
  .link:active {
    color: var(--color-ink-2);
  }
</style>
