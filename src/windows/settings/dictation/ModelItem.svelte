<script lang="ts">
  // One model: a compact row of the catalog, or (`starter`) a card of the first-run setup.
  import Ico from "$lib/components/Ico.svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { textCopy } from "$lib/ipc/commands";
  import type { SttModel } from "$lib/ipc/types";
  import { formatCount } from "../logic";
  import { toasts } from "../ui.svelte";
  import { dict, langName, langTitle } from "./dict.svelte";
  import { size } from "./format";
  import { languageSummary } from "./logic";
  import ModelActions from "./ModelActions.svelte";
  import ModelProgress from "./ModelProgress.svelte";
  import Scale from "./Scale.svelte";

  interface Props {
    model: SttModel;
    starter?: boolean;
    onUse?: (id: string) => void;
    onDownload?: (id: string) => void;
  }
  let { model, starter = false, onUse, onDownload }: Props = $props();
  const uid = $props.id();
  let open = $state(false);

  const active = $derived(!starter && dict.activeId === model.id && dict.stateOf(model.id) === "ready");
  const langs = $derived.by(() => {
    const { codes, more } = languageSummary(model, getLocale());
    const list = codes.map((c, i) => (i === 0 ? langTitle(c) : langName(c))).join(", ");
    return more > 0 ? t("settings.dict.model.languagesMore", { list, n: formatCount(more, getLocale()) }) : list;
  });
  const tags = $derived(
    [
      model.reused && "reused",
      !starter && model.recommended && "recommended",
      model.streaming && "streaming",
      !starter && model.gpu && "gpu",
    ].filter((x): x is "reused" | "recommended" | "streaming" | "gpu" => !!x),
  );

  async function copyLink() {
    try {
      await textCopy(model.sourceUrl);
      toasts.show({ message: t("settings.dict.linkCopied"), icon: "check" });
    } catch {
      toasts.show({ message: t("settings.dict.linkFailed"), icon: "warning" });
    }
  }
</script>

<svelte:element this={starter ? "div" : "li"} class="item squircle" class:item--on={active} class:item--card={starter} role={starter ? "group" : undefined} aria-labelledby="{uid}-n">
  <div class="head">
    <div class="title">
      <span class="name" id="{uid}-n">{model.name}</span>
      {#each tags as tag (tag)}<span class="tag" title={t(`settings.dict.tag.${tag}.desc`)}>{t(`settings.dict.tag.${tag}`)}</span>{/each}
    </div>
    {#if !starter}<ModelActions {model} />{/if}
  </div>
  <p class="note">{getLocale() === "ru" ? model.noteRu : model.noteEn}</p>
  <div class="facts">
    <span class="fact" title={langs}>{langs}</span>
    <span class="fact">{size(model.sizeBytes)}</span>
    <span class="scales">
      <Scale label={t("settings.dict.accuracy")} value={model.accuracy} />
      <Scale label={t("settings.dict.speed")} value={model.speed} />
    </span>
    {#if !starter}
      <button type="button" class="more" aria-expanded={open} aria-controls="{uid}-d" aria-label={t("settings.dict.model.detailsName", { name: model.name })} title={t("settings.dict.model.details")} onclick={() => (open = !open)}>
        <span class="more__chev" class:more__chev--open={open}><Ico name="chevronDown" size={14} /></span>
      </button>
    {/if}
  </div>
  <ModelProgress {model} />
  {#if starter}<ModelActions {model} starter {onUse} {onDownload} />{/if}
  {#if open}
    <dl class="details reveal" id="{uid}-d">
      <dt>{t("settings.dict.model.languages")}</dt>
      <dd>
        {model.languages.map((c, i) => (i === 0 ? langTitle(c) : langName(c))).join(", ")}{model.languageCount > model.languages.length
          ? ` ${t("settings.dict.model.andMore", { n: formatCount(model.languageCount - model.languages.length, getLocale()) })}`
          : ""}
      </dd>
      <dt>{t("settings.dict.model.punctuation")}</dt>
      <dd>{t(model.punctuation ? "settings.dict.model.punctuation.yes" : "settings.dict.model.punctuation.no")}</dd>
      <dt>{t("settings.dict.model.runsOn")}</dt>
      <dd>{t(model.gpu ? "settings.dict.model.runsOn.both" : "settings.dict.model.runsOn.cpu")}</dd>
      <dt>{t("settings.dict.model.license")}</dt>
      <dd>{model.license}</dd>
      <dt>{t("settings.dict.model.source")}</dt>
      <dd class="src">
        <span class="src__url selectable" title={model.sourceUrl}>{model.sourceUrl.replace(/^https?:\/\//, "")}</span>
        <button type="button" class="more" aria-label={t("settings.dict.copyLink")} title={t("settings.dict.copyLink")} onclick={copyLink}><Ico name="copy" size={14} /></button>
      </dd>
    </dl>
  {/if}
</svelte:element>

<style>
  .item {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--r-tile-in);
    list-style: none;
  }
  .item--on {
    background: var(--color-track);
  }
  /* A first-run card: its own tile on the window ground; the 32 px button sits 12 px from the
     corner, close to concentric with r16. */
  .item--card {
    gap: 8px;
    padding: 16px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: var(--h-md);
  }
  .item--card .head {
    min-height: 0;
  }
  .title {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    min-width: 0;
  }
  .name {
    margin-right: 2px;
    color: var(--color-ink);
    font-size: var(--text-row);
    font-weight: 600;
    line-height: var(--text-row--line-height);
  }
  .item--card .name {
    font-size: var(--text-panel);
  }
  .tag {
    display: inline-flex;
    align-items: center;
    height: var(--h-xs);
    padding: 0 8px;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font-size: var(--text-meta);
    font-weight: 600;
    white-space: nowrap;
  }
  .note {
    margin: 0;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
    min-height: var(--h-sm);
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
  }
  .fact {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Catalog rows share columns, so sizes and ratings can be compared down the list. */
  .item:not(.item--card) .facts {
    display: grid;
    grid-template-columns: 180px 56px max-content 1fr;
  }
  .scales {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px 16px;
  }
  .item--card .facts {
    flex: 1 1 auto;
    align-content: flex-start;
  }
  .more {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--h-sm);
    height: var(--h-sm);
    margin-left: auto;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-3);
    transition: var(--tr-control);
  }
  .more:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .more__chev {
    display: inline-flex;
    transition: transform var(--dur-move) var(--ease-in-out);
  }
  .more__chev--open {
    transform: rotate(180deg);
  }
  .more:active {
    background: var(--color-selected);
  }
  .details {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 4px 16px;
    margin: 4px 0 2px;
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .details dt {
    color: var(--color-ink-3);
  }
  .details dd {
    margin: 0;
    color: var(--color-ink);
  }
  .src {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .src__url {
    min-width: 0;
    overflow: hidden;
    font-family: var(--font-mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .src .more {
    flex: 0 0 auto;
    margin: -2px 0;
  }
</style>
