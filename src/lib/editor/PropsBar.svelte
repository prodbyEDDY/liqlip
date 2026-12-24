<script lang="ts">
  // The properties row (SPEC §9.3 "Свойства"): only what the current tool / selection has —
  // colour (8 presets in one click, "+" — any other, the eyedropper), size (5 steps), then the
  // tool's own variants. "Hide" is the exception: its variant decides whether there is a colour
  // at all, so it comes first and never moves under the pointer. A change goes to the selection,
  // else to the just-created object, and always becomes the tool's default (rule 4). 32 px
  // controls on the bar's surface (`EditorBar`); chosen — an ink wash, the same for all of them.
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import ColorPopover from "./ColorPopover.svelte";
  import Glyph from "./glyphs/Glyph.svelte";
  import type { GlyphName } from "./glyphs/glyphs";
  import Tip from "./Tip.svelte";
  import { ARROW_STYLES, REDACT_MODES, SPOT_SHAPES, TEXT_STYLES, type TipSide } from "./ui";
  import { SIZES } from "./doc";
  import { PRESETS, PRESET_KEYS } from "./defaults";
  import type { EditorState } from "./state.svelte";
  import type { ToolStyle } from "./defaults";
  import type { StyleProp } from "./tools/transform";

  interface Props {
    state: EditorState;
    tips?: TipSide;
  }
  let { state: st, tips = "below" }: Props = $props();

  const style = $derived(st.style);
  const allowed = $derived(new Set<StyleProp>(st.props));
  /** not one of the presets: the palette button shows it */
  const custom = $derived(!!style && !(PRESETS as readonly string[]).includes(style.color));
  const picking = $derived(st.tool === "eyedropper");
  const keep = (e: MouseEvent) => e.preventDefault();
  const set = <P extends StyleProp>(p: P, v: ToolStyle[P]) => st.setProp(p, v);

  interface Variant<V> {
    v: V;
    glyph: GlyphName;
    label: TranslationKey;
  }
  const FILLS: readonly Variant<boolean>[] = [
    { v: false, glyph: "outline", label: "editor.prop.outline" },
    { v: true, glyph: "fill", label: "editor.prop.fill" },
  ];
</script>

{#snippet variants<P extends StyleProp>(prop: P, title: TranslationKey, list: readonly Variant<ToolStyle[P]>[], keys: string[])}
  <span class="pb__seg" role="group" aria-label={t(title)}>
    {#each list as a (a.v)}
      {@const on = style?.[prop] === a.v}
      <button type="button" class="pb__btn" class:is-on={on} aria-pressed={on} aria-label={t(a.label)} onmousedown={keep} onclick={() => set(prop, a.v)}>
        <Glyph name={a.glyph} />
        <Tip label={t(a.label)} {keys} side={tips} />
      </button>
    {/each}
  </span>
{/snippet}

<div class="pb" role="toolbar" aria-label={t("editor.props")}>
  {#if st.tool === "crop"}
    {@const c = st.ed.crop}
    <button type="button" class="pb__text pb__text--main" onmousedown={keep} onclick={() => st.crop("apply")}>
      {t("editor.v12.crop.apply")}
      <Tip label={t("editor.v12.crop.apply")} keys={["Enter"]} side={tips} />
    </button>
    <button type="button" class="pb__text" onmousedown={keep} onclick={() => st.crop("full")}>
      {t("editor.v12.crop.full")}
      <Tip label={t("editor.v12.crop.full")} keys={["C"]} side={tips} />
    </button>
    <button type="button" class="pb__text" onmousedown={keep} onclick={() => st.crop("cancel")}>
      {t("common.cancel")}
      <Tip label={t("common.cancel")} keys={["Esc"]} side={tips} />
    </button>
    {#if c}<span class="pb__size">{Math.round(c.w)} × {Math.round(c.h)}</span>{/if}
  {:else if !style}
    <span class="pb__hint">{t("editor.target.none")}</span>
  {:else}
    {#if allowed.has("redactMode")}{@render variants("redactMode", "editor.prop.redactMode", REDACT_MODES, ["Shift", "B"])}{/if}
    {#if allowed.has("color")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.color")}>
        {#each PRESETS as c, i (c)}
          {@const on = style.color === c}
          <button type="button" class="pb__btn pb__btn--color" class:is-on={on} aria-pressed={on} aria-label={t(`editor.color.${PRESET_KEYS[i]}`)} onmousedown={keep} onclick={() => set("color", c)}>
            <span class="pb__chip" style:--sw={c}></span>
            <Tip label={t(`editor.color.${PRESET_KEYS[i]}`)} keys={["Shift", String(i + 1)]} side={tips} />
          </button>
        {/each}
        <span class="pb__anchor">
          <button
            type="button"
            class="pb__btn"
            class:is-on={custom}
            data-color-trigger
            aria-haspopup="dialog"
            aria-expanded={st.colorOpen}
            aria-label={t("editor.v12.moreColors")}
            onmousedown={keep}
            onclick={() => (st.colorOpen = !st.colorOpen)}
          >
            {#if custom}<span class="pb__chip" style:--sw={style.color}></span>{:else}<Ico name="plus" size={16} />{/if}
            <Tip label={t("editor.v12.moreColors")} side={tips} />
          </button>
          {#if st.colorOpen}
            <ColorPopover value={style.color} recent={st.recent} onpick={(c, live) => st.setProp("color", c, { recent: !live })} onclose={() => (st.colorOpen = false)} />
          {/if}
        </span>
        <button type="button" class="pb__btn" class:is-on={picking} aria-pressed={picking} aria-label={`${t("editor.tool.eyedropper")} (I)`} onmousedown={keep} onclick={() => st.setTool(picking ? st.ed.prevTool : "eyedropper")}>
          <Glyph name="eyedropper" />
          <Tip label={t("editor.tool.eyedropper")} keys={["I"]} side={tips} />
        </button>
      </span>
    {/if}
    {#if allowed.has("size")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.size")}>
        {#each SIZES as n (n)}
          {@const on = style.size === n}
          <button type="button" class="pb__btn pb__btn--size" class:is-on={on} aria-pressed={on} aria-label={t("editor.prop.sizeN", { n })} onmousedown={keep} onclick={() => set("size", n)}>
            <span class="pb__dot" style:--d={`${2 + n * 2.4}px`}></span>
            <Tip label={t("editor.prop.sizeN", { n })} keys={[String(n)]} side={tips} />
          </button>
        {/each}
      </span>
    {/if}
    {#if allowed.has("fill")}{@render variants("fill", "editor.prop.fill", FILLS, ["F"])}{/if}
    {#if allowed.has("round")}
      <button type="button" class="pb__btn" class:is-on={style.round} aria-pressed={style.round} aria-label={t("editor.prop.round")} onmousedown={keep} onclick={() => set("round", !style.round)}>
        <Glyph name={style.round ? "cornerRound" : "cornerSquare"} />
        <Tip label={t("editor.prop.round")} side={tips} />
      </button>
    {/if}
    {#if allowed.has("arrowStyle")}{@render variants("arrowStyle", "editor.prop.arrowStyle", ARROW_STYLES, ["Shift", "A"])}{/if}
    {#if allowed.has("textStyle")}{@render variants("textStyle", "editor.prop.textStyle", TEXT_STYLES, ["Shift", "T"])}{/if}
    {#if allowed.has("spotShape")}{@render variants("spotShape", "editor.prop.spotShape", SPOT_SHAPES, ["Shift", "S"])}{/if}
    {#if allowed.has("redactMode") && style.redactMode !== "solid"}<span class="pb__hint">{t("editor.redact.hint")}</span>{/if}
  {/if}
</div>

<style>
  .pb {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: var(--h-md);
  }
  .pb__anchor {
    position: relative;
    display: inline-flex;
  }
  .pb__seg {
    display: inline-flex;
    flex: none;
    gap: 2px;
  }
  .pb__btn {
    position: relative; /* anchors its Tip */
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: var(--h-md);
    height: var(--h-md);
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    transition: var(--tr-control);
  }
  /* the wash is a 28 px circle: eight colours read as one row, not as eight buttons */
  .pb__btn--color,
  .pb__btn--size {
    width: 28px;
    height: 28px;
    margin: 2px 0;
  }
  .pb__btn--color {
    margin-right: -2px;
  }
  .pb__btn:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .pb__btn:active {
    background: var(--color-hover);
    --press: 0.95;
  }
  .pb__btn.is-on {
    background: var(--color-selected);
    color: var(--color-ink);
  }
  .pb__chip {
    width: 16px;
    height: 16px;
    border-radius: 999px;
    background: var(--sw);
    /* user colour on the bar: a faint inner tone keeps black (dark theme) / white (light)
       from vanishing into it */
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-ink) 18%, transparent);
  }
  .pb__dot {
    width: var(--d);
    height: var(--d);
    border-radius: 999px;
    background: currentColor;
  }
  .pb__size {
    color: var(--color-ink-3);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .pb__text {
    position: relative;
    flex: none;
    height: var(--h-md);
    margin-right: -6px;
    padding: 0 13px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .pb__text:hover {
    background: var(--color-hover);
  }
  .pb__text--main {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .pb__text--main:hover {
    background: var(--color-ink-hover);
  }
  .pb__size {
    margin-left: 6px;
  }
  .pb__hint {
    overflow: hidden;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb__hint:first-child {
    padding-left: 8px;
  }
</style>
