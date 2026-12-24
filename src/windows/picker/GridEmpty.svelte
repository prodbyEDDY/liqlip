<script lang="ts">
  // Empty / error states of the grid (SPEC §3.13): load error + "Try again"; no results +
  // the other keyboard layout, the filter the word names or where else it is found (one of them, also
  // on Enter) / "Clear search"; first
  // run (the three steps: copy, open, paste); and a
  // dedicated text for every pill. Each state has a small icon composition (the kind's icon
  // with two quieter neighbours) instead of a lone glyph floating in the middle. A button
  // that changes the feed hands the keyboard back to the search (it unmounts with the state).
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Button from "$lib/components/Button.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import { settingsOpen } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import type { IconName } from "$lib/icons";
  import { comboLabel } from "../settings/logic";
  import { feed } from "./feed.svelte";
  import { shelf } from "./shelf.svelte";
  import { overlays } from "./overlays.svelte";
  import { folderIdOf } from "./pills";
  import { captureScreen } from "./actions.svelte";
  import { keyLabel } from "./keyNames";
  import { elsewhereLabel, offerIcon, offerLabel } from "./offer";
  import { menuKeys } from "./overlays/menuModel";

  const PILL_EMPTY: Record<string, { icon: IconName; key: string; around: [IconName, IconName] }> = {
    text: { icon: "text", key: "text", around: ["document", "at"] },
    link: { icon: "link", key: "link", around: ["text", "document"] },
    image: { icon: "image", key: "image", around: ["file", "palette"] },
    file: { icon: "file", key: "file", around: ["folder", "archive"] },
    code: { icon: "code", key: "code", around: ["text", "document"] },
    color: { icon: "palette", key: "color", around: ["image", "code"] },
    favorites: { icon: "heart", key: "favorites", around: ["text", "image"] },
    frequent: { icon: "chart", key: "frequent", around: ["text", "link"] },
    snippets: { icon: "document", key: "snippets", around: ["text", "code"] },
  };

  // While a new query is being answered the state on screen still belongs to the previous one:
  // clearing the search must not flash "Copy something" before the records are back.
  let shown: "error" | "noResults" | "firstRun" | "pill" = "noResults";
  const kind = $derived.by(() => {
    if (feed.pending) return shown;
    return (shown = current());
  });
  function current(): typeof shown {
    if (feed.status === "error") return "error";
    if (shelf.source.mode === "none" || shelf.parsed.text || shelf.chips.length || shelf.parsed.exclude.length) return "noResults";
    if (shelf.pill === "all") return "firstRun";
    return "pill";
  }
  const pillEmpty = $derived(
    folderIdOf(shelf.pill) !== null
      ? { icon: "folderOpen" as IconName, key: "folder", around: ["text", "image"] as [IconName, IconName] }
      : (PILL_EMPTY[shelf.pill] ?? PILL_EMPTY.text),
  );
  const hotkey = $derived(shelf.settings?.hotkeys.summon ?? "Alt + V");
  /** The region-screenshot chord the Screenshots pill teaches (SPEC §9.6); "" — unset. */
  const shotHotkey = $derived(comboLabel(shelf.settings?.hotkeys.shotRegion ?? "PrtSc"));

  /** A pill or a chip narrows the search (else: only the words). */
  const narrowed = $derived(shelf.pill !== "all" || shelf.chips.length > 0 || shelf.parsed.exclude.length > 0);
  /** Run a button's action, then give the keyboard back to the search field. */
  function andSearch(run: () => void) {
    run();
    shelf.focusSearch(false);
  }
</script>

<div class="empty-wrap" class:empty-wrap--strip={shelf.horizontal}>
  {#if kind === "error"}
    <EmptyState icon="warning" title={t("picker.error.title")} desc={errorMessage(feed.error)} compact={shelf.horizontal}>
      <Button variant="secondary" size="sm" icon="refresh" onclick={() => andSearch(() => shelf.retry())}>{t("common.retry")}</Button>
    </EmptyState>
  {:else if kind === "noResults"}
    <EmptyState icon="search" companions={["text", "image"]} title={t("picker.noResults.title")} desc={t(narrowed ? "picker.noResults.desc" : "picker.v12.noResults.where")} compact={shelf.horizontal}>
      {#if shelf.otherLayout !== null}
        <!-- "ghbdtn" → "привет": Enter takes it too -->
        <Button variant="primary" size="sm" icon="keyboard" title={t("picker.v12.otherLayout.title")} onclick={() => andSearch(() => shelf.useOtherLayout())}>
          {t("picker.v12.otherLayout", { text: shelf.otherLayout })}
        </Button>
      {:else if shelf.offeredFilter}
        <!-- "telegram" is not in any text, but it is an app: Enter takes it too -->
        <Button variant="primary" size="sm" icon={offerIcon(shelf.offeredFilter)} onclick={() => andSearch(() => shelf.takeOfferedFilter())}>{offerLabel(shelf.offeredFilter)}</Button>
      {:else if shelf.elsewhere}
        <!-- it is in another tab, or among the snippets: Enter goes there too -->
        <Button variant="primary" size="sm" icon={shelf.elsewhere.where === "all" ? "grid" : "document"} onclick={() => andSearch(() => shelf.goElsewhere())}>{elsewhereLabel(shelf.elsewhere)}</Button>
      {/if}
      {#if !shelf.searchEmpty}
        <Button variant="secondary" size="sm" icon="x" onclick={() => andSearch(() => shelf.clearSearch())}>{t("picker.noResults.clear")}</Button>
      {/if}
    </EmptyState>
  {:else if kind === "firstRun"}
    <EmptyState
      icon="clipboard"
      companions={["text", "image"]}
      title={t("picker.empty.title")}
      desc={hotkey ? undefined : t("picker.empty.descNoHotkey")}
      compact={shelf.horizontal}
    >
      {#if hotkey}
        <ol class="steps" class:steps--row={shelf.horizontal}>
          <li><Kbd>{keyLabel("Ctrl C")}</Kbd><span>{t("picker.v12.start.copy")}</span></li>
          <li><Kbd>{keyLabel(menuKeys(hotkey))}</Kbd><span>{t("picker.v12.start.open")}</span></li>
          <li><Kbd>Enter</Kbd><span>{t("picker.v12.start.paste")}</span></li>
        </ol>
      {:else}
        <Button variant="secondary" size="sm" icon="keyboard" onclick={() => void settingsOpen("hotkeys").catch(() => {})}>{t("picker.shot.empty.assign")}</Button>
      {/if}
    </EmptyState>
  {:else if shelf.pill === "screenshot"}
    <!-- Teaches the real chord from the settings (or how to get one) and offers a shot now. -->
    <EmptyState
      icon="camera"
      companions={["image", "edit"]}
      title={t("picker.shot.empty.title")}
      desc={shotHotkey ? t("picker.shot.empty.desc", { hotkey: shotHotkey }) : t("picker.shot.empty.descNoHotkey")}
      compact={shelf.horizontal}
    >
      <Button variant="secondary" size="sm" icon="camera" onclick={() => void captureScreen()}>{t("picker.shot.empty.capture")}</Button>
      {#if !shotHotkey}
        <Button variant="ghost" size="sm" icon="keyboard" onclick={() => void settingsOpen("hotkeys").catch(() => {})}>{t("picker.shot.empty.assign")}</Button>
      {/if}
    </EmptyState>
  {:else}
    <EmptyState
      icon={pillEmpty.icon}
      companions={pillEmpty.around}
      title={t((pillEmpty.key === "frequent" ? "picker.use.empty.title" : `picker.empty.${pillEmpty.key}.title`) as TranslationKey)}
      desc={t((pillEmpty.key === "frequent" ? "picker.use.empty.desc" : `picker.empty.${pillEmpty.key}.desc`) as TranslationKey)}
      compact={shelf.horizontal}
    >
      {#if shelf.pill === "snippets"}
        <Button variant="secondary" size="sm" icon="plus" onclick={() => overlays.open("snippet", { mode: "new" })}>{t("picker.menu.snippetNew")}</Button>
      {/if}
    </EmptyState>
  {/if}
</div>

<style>
  .empty-wrap {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    min-height: 0;
    padding-right: var(--pad-panel);
  }
  .empty-wrap--strip {
    padding: 0 var(--pad-panel);
  }
  /* The three steps: keys in a column, right-aligned to one line, what they do beside them. */
  .steps {
    display: grid;
    grid-template-columns: auto auto;
    gap: 8px 12px;
    align-items: center;
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
  .steps li {
    display: contents;
    color: var(--color-ink-2);
    font-size: var(--text-row);
  }
  .steps li > :global(.kbd) {
    justify-self: end;
  }
  .steps li > span {
    text-align: left;
  }
  /* A strip has the width, not the height: the steps read as one line. */
  .steps--row {
    display: flex;
    gap: 6px 20px;
    white-space: nowrap;
  }
  .steps--row li {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-secondary);
  }
  .empty-wrap--strip :global(.empty) {
    max-width: none;
  }
</style>
