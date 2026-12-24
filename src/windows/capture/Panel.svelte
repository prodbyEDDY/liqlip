<script lang="ts" module>
  /** What the panel's own buttons ask the host to do. */
  export type PanelAction = "text" | "pin" | "save_as" | "cancel" | "save" | "copy" | "done";
</script>

<script lang="ts">
  // The stage-2 panel (SPEC §9.2, ARCHITECTURE §18.7): the editor's one bar (`EditorBar`, the same
  // in the editor window) floating at the frame, docked by the host (`dockPanel`). While a gesture
  // runs under it, it turns see-through and lets the pointer pass.
  import { EditorBar, type EditorState } from "$lib/editor";
  import type { BarAction, TipSide } from "$lib/editor/ui";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    /** `null` — no picture to draw on: actions only */
    editor: EditorState | null;
    x: number;
    y: number;
    /** where the hints of the two rows open */
    tips: [TipSide, TipSide];
    /** see-through: a gesture passes under the panel */
    ghost: boolean;
    /** the pointer passes through (any gesture is running) */
    passthrough: boolean;
    /** committing: every button is inactive */
    busy: boolean;
    /** OCR can't run (no Windows language pack) */
    ocrOff: boolean;
    /** what Done does with the current settings ("After the shot") */
    doneHint: string;
    measuring: boolean;
    width?: number;
    height?: number;
    onaction: (a: PanelAction) => void;
  }
  let { editor, x, y, tips, ghost, passthrough, busy, ocrOff, doneHint, measuring, width = $bindable(0), height = $bindable(0), onaction }: Props = $props();

  const main = $derived<BarAction[]>([
    { id: "copy", label: t("common.copy"), hint: t("capture.v12.copyHint"), keys: ["Ctrl", "C"], disabled: busy },
    { id: "save", label: t("common.save"), hint: t("capture.v12.saveHint"), keys: ["Ctrl", "S"], disabled: busy },
    { id: "done", label: t("common.done"), hint: doneHint, keys: ["Enter"], busy, disabled: busy },
  ]);
  const more = $derived<BarAction[]>([
    { id: "pin", icon: "pin", label: t("capture.action.pin"), keys: ["Ctrl", "P"], disabled: busy },
    { id: "save_as", icon: "download", label: t("capture.action.saveAs"), keys: ["Ctrl", "Shift", "S"], disabled: busy },
    { id: "text", icon: "ocr", label: ocrOff ? t("capture.action.textOff") : t("capture.action.text"), off: ocrOff, disabled: busy },
    { id: "cancel", icon: "x", label: t("common.cancel"), keys: ["Esc"], disabled: busy },
  ]);
</script>

<div
  class="panel squircle"
  class:panel--ghost={ghost}
  class:panel--through={passthrough}
  class:panel--busy={busy}
  class:panel--measuring={measuring}
  style="left:{x}px; top:{y}px"
  role="group"
  aria-label={t("capture.panel")}
  bind:clientWidth={width}
  bind:clientHeight={height}
>
  <EditorBar state={editor} {main} {more} {tips} onaction={(id) => onaction(id as PanelAction)} />
</div>

<style>
  /* popover pair: r24 / pad 8 → 32 px capsules concentric in the corners (design-system §3.2) */
  .panel {
    position: fixed;
    z-index: 5;
    width: max-content;
    max-width: calc(100vw - 16px);
    padding: var(--pad-popover);
    border-radius: var(--r-popover);
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    transition:
      opacity var(--dur-press) ease,
      transform var(--dur-pop) var(--ease-out);
  }
  .panel--ghost {
    opacity: 0.25;
  }
  .panel--through {
    pointer-events: none;
  }
  .panel--busy,
  .panel--busy :global(button) {
    cursor: wait;
  }
  /* not placed yet; from here it settles in at the frame */
  .panel--measuring {
    opacity: 0;
    transform: translateY(8px) scale(0.985);
    pointer-events: none;
  }
</style>
