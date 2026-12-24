<script lang="ts">
  // The tools (SPEC §9.3 table) + undo/redo: a row of 32 px circle buttons on the bar's surface
  // (`EditorBar`), grouped by space. Each button: its own glyph, a tooltip with its key, the full set
  // of states; the current tool is inverted ink. Buttons never keep focus after a mouse click
  // (mousedown → preventDefault), so Space/Enter never "press it again" (LT defect П-25).
  import { t } from "$lib/i18n/index.svelte";
  import { keycap } from "$lib/platform";
  import Glyph from "./glyphs/Glyph.svelte";
  import Tip from "./Tip.svelte";
  import { TOOL_META, type TipSide } from "./ui";
  import type { EditorState } from "./state.svelte";

  interface Props {
    state: EditorState;
    tips?: TipSide;
  }
  let { state: st, tips = "below" }: Props = $props();

  const tools = $derived(TOOL_META.filter((m) => !m.aside && (m.id !== "crop" || st.mode === "window")));
  /** the eyedropper belongs to the tool it takes a colour for */
  const current = $derived(st.tool === "eyedropper" ? st.ed.prevTool : st.tool);
  const keep = (e: MouseEvent) => e.preventDefault();
</script>

<div class="tb" role="toolbar" aria-label={t("editor.toolbar")}>
  {#each tools as m (m.id)}
    <button
      type="button"
      class="tb__btn"
      class:is-on={current === m.id}
      aria-pressed={current === m.id}
      aria-label={`${t(m.label)} (${m.key})`}
      onmousedown={keep}
      onclick={() => st.setTool(m.id)}
    >
      <Glyph name={m.glyph} />
      <Tip label={t(m.label)} note={m.note && t(m.note)} keys={[m.key]} side={tips} />
    </button>
    {#if m.gap}<span class="tb__gap" aria-hidden="true"></span>{/if}
  {/each}
  <span class="tb__gap" aria-hidden="true"></span>
  <button type="button" class="tb__btn" disabled={!st.canUndo} aria-label={`${t("editor.undo")} (${keycap("Ctrl+Z")})`} onmousedown={keep} onclick={() => st.undo()}>
    <Glyph name="undo" />
    <Tip label={t("editor.undo")} keys={["Ctrl", "Z"]} side={tips} />
  </button>
  <button type="button" class="tb__btn" disabled={!st.canRedo} aria-label={`${t("editor.redo")} (${keycap("Ctrl+Shift+Z")})`} onmousedown={keep} onclick={() => st.redo()}>
    <Glyph name="redo" />
    <Tip label={t("editor.redo")} keys={["Ctrl", "Shift", "Z"]} side={tips} />
  </button>
</div>

<style>
  .tb {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
  .tb__gap {
    width: 8px;
    flex: none;
  }
  .tb__btn {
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
    transition: var(--tr-control);
  }
  .tb__btn:hover:not(:disabled) {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .tb__btn:active:not(:disabled) {
    background: var(--color-hover);
    --press: 0.95;
  }
  .tb__btn.is-on {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .tb__btn.is-on:hover {
    background: var(--color-ink-hover);
    color: var(--color-paper);
  }
  .tb__btn.is-on:focus-visible {
    outline-color: var(--color-ink);
  }
  .tb__btn:disabled {
    opacity: 0.45;
  }
</style>
