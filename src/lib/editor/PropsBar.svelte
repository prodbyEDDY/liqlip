<script lang="ts">
  // The properties bar (SPEC §9.3 "Свойства"): only what the current tool / selection has —
  // colour (the 8 presets in one click; "+" opens palette + recent + HEX), size (5 steps), outline/fill, rounded corners and
  // the style of arrows, text, "hide" and spotlight. A change goes to the selection, else to the
  // just-created object, and always becomes the tool's default (rule 4) — the caption says
  // which. One capsule of 32 px controls, like the toolbar; the host places it.
  import { t } from "$lib/i18n/index.svelte";
  import ColorPopover from "./ColorPopover.svelte";
  import Glyph from "./glyphs/Glyph.svelte";
  import Tip from "./Tip.svelte";
  import { ARROW_STYLES, REDACT_MODES, SPOT_SHAPES, TEXT_STYLES } from "./ui";
  import { SIZES } from "./doc";
  import { PRESETS, PRESET_KEYS } from "./defaults";
  import Ico from "$lib/components/Ico.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import type { EditorState } from "./state.svelte";
  import type { ToolStyle } from "./defaults";
  import type { StyleProp } from "./tools/transform";

  interface Props {
    state: EditorState;
    tips?: "below" | "above";
  }
  let { state: st, tips = "below" }: Props = $props();

  const style = $derived(st.style);
  const allowed = $derived(new Set<StyleProp>(st.props));
  /** not one of the presets: the palette button shows it */
  const custom = $derived(!!style && !(PRESETS as readonly string[]).includes(style.color));
  const target = $derived(st.target);
  const selCount = $derived(st.ed.sel.length);
  const keep = (e: MouseEvent) => e.preventDefault();
  const set = <P extends StyleProp>(p: P, v: ToolStyle[P]) => st.setProp(p, v);
</script>

<div class="pb" role="toolbar" aria-label={t("editor.props")}>
  {#if st.tool === "crop"}
    {@const c = st.ed.crop}
    <span class="pb__size">{c ? `${Math.round(c.w)} × ${Math.round(c.h)}` : ""}</span>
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
  {:else if !style}
    <span class="pb__hint" title={t("editor.target.none")}>{t("editor.target.none")}</span>
  {:else}
    {#if allowed.has("color")}
      <span class="pb__presets" role="group" aria-label={t("editor.color.presets")}>
        {#each PRESETS as c, i (c)}
          <button type="button" class="pb__preset" class:is-on={style.color === c} aria-pressed={style.color === c} aria-label={t(`editor.color.${PRESET_KEYS[i]}`)} onmousedown={keep} onclick={() => set("color", c)}>
            <span class="pb__chip" style:--sw={c}></span>
            <Tip label={t(`editor.color.${PRESET_KEYS[i]}`)} keys={["Shift", String(i + 1)]} side={tips} />
          </button>
        {/each}
      </span>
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
          {#if custom}<span class="pb__swatch" style:--sw={style.color}></span>{:else}<Ico name="plus" size={16} />{/if}
          <Tip label={t("editor.v12.moreColors")} side={tips} />
        </button>
        {#if st.colorOpen}
          <ColorPopover value={style.color} recent={st.recent} onpick={(c, live) => st.setProp("color", c, { recent: !live })} onclose={() => (st.colorOpen = false)} />
        {/if}
      </span>
    {/if}
    {#if allowed.has("size")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.size")}>
        {#each SIZES as n (n)}
          <button type="button" class="pb__btn" class:is-on={style.size === n} aria-pressed={style.size === n} aria-label={t("editor.prop.sizeN", { n })} onmousedown={keep} onclick={() => set("size", n)}>
            <span class="pb__dot" style:--d={`${3 + n * 2.4}px`}></span>
            <Tip label={t("editor.prop.sizeN", { n })} keys={[String(n)]} side={tips} />
          </button>
        {/each}
      </span>
    {/if}
    {#if allowed.has("fill")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.fill")}>
        <button type="button" class="pb__btn" class:is-on={!style.fill} aria-pressed={!style.fill} aria-label={t("editor.prop.outline")} onmousedown={keep} onclick={() => set("fill", false)}>
          <Glyph name="outline" />
          <Tip label={t("editor.prop.outline")} keys={["F"]} side={tips} />
        </button>
        <button type="button" class="pb__btn" class:is-on={style.fill} aria-pressed={style.fill} aria-label={t("editor.prop.fill")} onmousedown={keep} onclick={() => set("fill", true)}>
          <Glyph name="fill" />
          <Tip label={t("editor.prop.fill")} keys={["F"]} side={tips} />
        </button>
      </span>
    {/if}
    {#if allowed.has("round")}
      <button type="button" class="pb__btn" class:is-on={style.round} aria-pressed={style.round} aria-label={t("editor.prop.round")} onmousedown={keep} onclick={() => set("round", !style.round)}>
        <Glyph name={style.round ? "cornerRound" : "cornerSquare"} />
        <Tip label={t("editor.prop.round")} side={tips} />
      </button>
    {/if}
    {#if allowed.has("arrowStyle")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.arrowStyle")}>
        {#each ARROW_STYLES as a (a.v)}
          <button type="button" class="pb__btn" class:is-on={style.arrowStyle === a.v} aria-pressed={style.arrowStyle === a.v} aria-label={t(a.label)} onmousedown={keep} onclick={() => set("arrowStyle", a.v)}>
            <Glyph name={a.glyph} />
            <Tip label={t(a.label)} keys={["Shift", "A"]} side={tips} />
          </button>
        {/each}
      </span>
    {/if}
    {#if allowed.has("textStyle")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.textStyle")}>
        {#each TEXT_STYLES as a (a.v)}
          <button type="button" class="pb__btn" class:is-on={style.textStyle === a.v} aria-pressed={style.textStyle === a.v} aria-label={t(a.label)} onmousedown={keep} onclick={() => set("textStyle", a.v)}>
            <Glyph name={a.glyph} />
            <Tip label={t(a.label)} keys={["Shift", "T"]} side={tips} />
          </button>
        {/each}
      </span>
    {/if}
    {#if allowed.has("redactMode")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.redactMode")}>
        {#each REDACT_MODES as a (a.v)}
          <button type="button" class="pb__btn" class:is-on={style.redactMode === a.v} aria-pressed={style.redactMode === a.v} aria-label={t(a.label)} onmousedown={keep} onclick={() => set("redactMode", a.v)}>
            <Glyph name={a.glyph} />
            <Tip label={t(a.label)} keys={["Shift", "B"]} side={tips} />
          </button>
        {/each}
      </span>
      {#if style.redactMode !== "solid"}<span class="pb__hint pb__hint--warn" title={t("editor.redact.hint")}>{t("editor.redact.hint")}</span>{/if}
    {/if}
    {#if allowed.has("spotShape")}
      <span class="pb__seg" role="group" aria-label={t("editor.prop.spotShape")}>
        {#each SPOT_SHAPES as a (a.v)}
          <button type="button" class="pb__btn" class:is-on={style.spotShape === a.v} aria-pressed={style.spotShape === a.v} aria-label={t(a.label)} onmousedown={keep} onclick={() => set("spotShape", a.v)}>
            <Glyph name={a.glyph} />
            <Tip label={t(a.label)} keys={["Shift", "S"]} side={tips} />
          </button>
        {/each}
      </span>
    {/if}
    {#if target === "last"}
      <!-- the object just drawn: how to adjust it without leaving the tool -->
      <span class="pb__hint pb__keys" title={t("editor.target.last")}>
        <Kbd size="sm">Ctrl</Kbd><span class="pb__cap">{t("editor.v12.last.move")}</span>
        <Kbd size="sm">Del</Kbd><span class="pb__cap">{t("editor.v12.last.remove")}</span>
      </span>
    {:else if target === "selection"}
      <span class="pb__hint">{t("editor.target.selection", { n: selCount })}</span>
    {/if}
  {/if}
</div>

<style>
  .pb {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    height: 40px;
    padding: 4px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-card);
  }
  .pb__anchor {
    position: relative;
    display: inline-flex;
  }
  .pb__seg {
    display: inline-flex;
    gap: 2px;
    padding: 0;
    border-radius: 999px;
  }
  .pb__btn {
    position: relative;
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
    transition:
      background-color var(--dur-fast) var(--ease-out-soft),
      color var(--dur-fast) var(--ease-out-soft),
      transform var(--dur-fast) var(--ease-out-soft);
  }
  .pb__btn:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .pb__btn:active {
    background: var(--color-hover);
    transform: scale(0.94);
  }
  .pb__btn.is-on {
    background: var(--color-selected);
    color: var(--color-ink);
  }
  .pb__swatch {
    width: 20px;
    height: 20px;
    border-radius: 999px;
    background: var(--sw);
    /* user colour on the capsule: a faint inner tone keeps black (dark theme) / white (light)
       from vanishing into the bar */
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-ink) 16%, transparent);
  }
  .pb__presets {
    display: inline-flex;
    margin-left: 4px;
  }
  .pb__preset {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: var(--h-md);
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
  }
  .pb__chip {
    width: 14px;
    height: 14px;
    border-radius: 999px;
    background: var(--sw);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-ink) 16%, transparent);
    transition: transform var(--dur-fast) var(--ease-liquid);
  }
  .pb__preset:hover .pb__chip,
  .pb__preset.is-on .pb__chip {
    transform: scale(1.35);
  }
  .pb__preset:active .pb__chip {
    transform: scale(1.1);
  }
  @media (prefers-reduced-motion: reduce) {
    .pb__chip {
      transition: none;
    }
  }
  .pb__size {
    min-width: 92px;
    padding: 0 4px 0 12px;
    color: var(--color-ink-2);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .pb__text {
    position: relative;
    flex: none;
    height: var(--h-md);
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition:
      background-color var(--dur-fast) var(--ease-out-soft),
      transform var(--dur-fast) var(--ease-out-soft);
  }
  .pb__text:hover {
    background: var(--color-hover);
  }
  .pb__text:active {
    transform: scale(0.97);
  }
  .pb__text--main {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .pb__text--main:hover {
    background: var(--color-ink-hover);
  }
  .pb__keys {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  /* no room for a hint next to the controls: the cheatsheet has it */
  @media (max-width: 819px) {
    .pb__keys {
      display: none;
    }
  }
  .pb__cap {
    overflow: hidden;
    margin-right: 4px;
    text-overflow: ellipsis;
  }
  .pb__dot {
    width: var(--d);
    height: var(--d);
    border-radius: 999px;
    background: currentColor;
  }
  .pb__hint {
    padding: 0 8px 0 4px;
    overflow: hidden;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb__hint:first-child {
    padding-left: 12px;
  }
  .pb__hint--warn {
    max-width: 260px;
  }
</style>
