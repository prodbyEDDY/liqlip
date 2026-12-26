<script lang="ts">
  // One model as a quiet row: name, one line in plain words, size and the action; numbers and the
  // small print open on demand. `advice` puts the reason it is offered first.
  import Ico from "$lib/components/Ico.svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { textCopy } from "$lib/ipc/commands";
  import type { SttModel } from "$lib/ipc/types";
  import { formatCount } from "../logic";
  import { toasts } from "../ui.svelte";
  import { langName, langTitle } from "./dict.svelte";
  import { size } from "./format";
  import type { AdviceRole } from "./logic";
  import ModelActions from "./ModelActions.svelte";
  import ModelProgress from "./ModelProgress.svelte";
  import Scale from "./Scale.svelte";

  interface Props {
    model: SttModel;
    advice?: AdviceRole;
    /** The catalog is sorted by it, so the rating stands in the row. */
    rating?: "accuracy" | "speed";
    /** See ModelActions. */
    begin?: boolean;
  }
  let { model, advice, rating, begin = false }: Props = $props();
  const uid = $props.id();
  let open = $state(false);

  const codes = $derived(
    model.languages.includes(getLocale()) ? [getLocale() as string, ...model.languages.filter((l) => l !== getLocale())] : model.languages,
  );
  const note = $derived(getLocale() === "ru" ? model.noteRu : model.noteEn);
  /** The reason, unless the note begins with the same words. */
  const why = $derived.by(() => {
    if (!advice) return null;
    const text = t(`settings.dict.advice.${advice}`);
    return note.toLocaleLowerCase().startsWith(text.toLocaleLowerCase()) ? null : text;
  });
  const tag = $derived(model.reused ? "reused" : model.streaming ? "streaming" : null);

  async function copyLink() {
    try {
      await textCopy(model.sourceUrl);
      toasts.show({ message: t("settings.dict.linkCopied"), icon: "check" });
    } catch {
      toasts.show({ message: t("settings.dict.linkFailed"), icon: "warning" });
    }
  }
</script>

<li class="item" aria-labelledby="{uid}-n">
  <div class="main">
    <div class="text">
      {#if why}<span class="why">{why}</span>{/if}
      <span class="title">
        <span class="name" id="{uid}-n">{model.name}</span>
        {#if tag}<span class="tag" title={t(`settings.dict.tag.${tag}.desc`)}>{t(`settings.dict.tag.${tag}`)}</span>{/if}
      </span>
      <p class="note">{note}</p>
    </div>
    {#if rating}<Scale label={t(`settings.dict.${rating}`)} value={model[rating]} bare />{/if}
    <span class="size">{size(model.sizeBytes)}</span>
    <ModelActions {model} {begin} />
    <button type="button" class="more" aria-expanded={open} aria-controls="{uid}-d" aria-label={t("settings.dict.model.detailsName", { name: model.name })} title={t("settings.dict.model.details")} onclick={() => (open = !open)}>
      <span class="more__chev" class:more__chev--open={open}><Ico name="chevronDown" size={14} /></span>
    </button>
  </div>
  <ModelProgress {model} />
  {#if open}
    <dl class="details reveal" id="{uid}-d">
      <dt>{t("settings.dict.accuracy")}</dt>
      <dd><Scale label={t("settings.dict.accuracy")} value={model.accuracy} bare /></dd>
      <dt>{t("settings.dict.speed")}</dt>
      <dd><Scale label={t("settings.dict.speed")} value={model.speed} bare /></dd>
      <dt>{t("settings.dict.model.languages")}</dt>
      <dd>
        {codes.map((c, i) => (i === 0 ? langTitle(c) : langName(c))).join(", ")}{model.languageCount > model.languages.length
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
</li>

<style>
  .item {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 10px 10px 14px;
    border-radius: var(--r-tile-in);
    list-style: none;
  }
  .main {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-width: 0;
  }
  .why {
    margin-bottom: 1px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 8px;
  }
  .name {
    color: var(--color-ink);
    font-size: var(--text-row);
    font-weight: 600;
    line-height: var(--text-row--line-height);
  }
  .tag {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 7px;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font-size: var(--text-meta);
    font-weight: 500;
    white-space: nowrap;
  }
  .note {
    margin: 1px 0 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  /* Sizes share a right edge, so they can be compared down the list. */
  .size {
    flex: 0 0 auto;
    min-width: 56px;
    margin-right: 4px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .more {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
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
  .more:active {
    background: var(--color-selected);
  }
  .more__chev {
    display: inline-flex;
    transition: transform var(--dur-move) var(--ease-in-out);
  }
  .more__chev--open {
    transform: rotate(180deg);
  }
  .details {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 4px 16px;
    margin: 0 0 4px;
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .details dt {
    color: var(--color-ink-3);
  }
  .details dd {
    display: flex;
    align-items: center;
    margin: 0;
    color: var(--color-ink);
  }
  .src {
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
    margin: -5px 0;
  }
</style>
