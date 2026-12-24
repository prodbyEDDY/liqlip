<script lang="ts" module>
  /** What the panel's own buttons ask the host to do. */
  export type PanelAction = "text" | "pin" | "save_as" | "cancel" | "save" | "copy" | "done";
</script>

<script lang="ts">
  // The stage-2 panel (SPEC §9.2, ARCHITECTURE §18.7): the editor's Toolbar and PropsBar (the
  // host passes them as snippets — the overlay imports the editor in one place) plus the host's
  // actions. The three that finish a shot are words with their keys — Save · Copy · Done (primary);
  // the rest are icons — Text · Pin · Save as… · Cancel. Docked by the host
  // (`dockPanel`); while a gesture runs under it, it turns see-through and lets the pointer pass.
  // Buttons never keep the focus after a click (mousedown is prevented), so Enter/Space go to the
  // overlay's keys, not back to the last button (LT defect П-25); keyboard focus still works.
  // Layout (INT-5, with the real editor bars): two rows — tools · Save / Copy / Done on
  // top, the properties bar · the icons under them — so the panel keeps its size while the properties bar
  // grows ("changes the last object") and never jumps to another dock; the actions on a third
  // row on a narrow monitor.
  // Hints (W7-R4): the editor's own `Tip` (name + keycaps, opening away from the frame like the
  // tool tips), as in the editor window — not the browser's `title` bubble.
  import type { Snippet } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Tip from "$lib/editor/Tip.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { IconName } from "$lib/icons";

  interface Props {
    tools: Snippet | null;
    props: Snippet | null;
    x: number;
    y: number;
    /** where the hints open (away from the frame; the host flips them at the monitor edge) */
    tips: "below" | "above";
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
  let { tools, props, x, y, tips, ghost, passthrough, busy, ocrOff, doneHint, measuring, width = $bindable(0), height = $bindable(0), onaction }: Props = $props();

  interface IconAction {
    id: PanelAction;
    icon: IconName;
    label: string;
    keys?: string[];
    disabled?: boolean;
  }
  const actions = $derived<IconAction[]>([
    { id: "text", icon: "ocr", label: ocrOff ? t("capture.action.textOff") : t("capture.action.text"), disabled: ocrOff },
    { id: "pin", icon: "pin", label: t("capture.action.pin"), keys: ["Ctrl", "P"] },
    { id: "save_as", icon: "download", label: t("capture.action.saveAs"), keys: ["Ctrl", "Shift", "S"] },
    { id: "cancel", icon: "x", label: t("common.cancel"), keys: ["Esc"] },
  ]);
  const main = $derived([
    { id: "save", label: t("common.save"), hint: t("capture.v12.saveHint"), keys: ["Ctrl", "S"], short: "Ctrl S" },
    { id: "copy", label: t("common.copy"), hint: t("capture.v12.copyHint"), keys: ["Ctrl", "C"], short: "Ctrl C" },
    { id: "done", label: t("common.done"), hint: doneHint, keys: ["Enter"], short: "↵" },
  ] as const);
  const ariaKeys = (keys?: readonly string[]) => (keys ? ` (${keys.join("+")})` : "");
</script>

<div
  class="panel squircle"
  class:panel--ghost={ghost}
  class:panel--through={passthrough}
  class:panel--busy={busy}
  class:panel--measuring={measuring}
  style="left:{x}px; top:{y}px"
  role="toolbar"
  aria-label={t("capture.panel")}
  bind:clientWidth={width}
  bind:clientHeight={height}
>
  {#if tools}<div class="panel__group panel__tools">{@render tools()}</div>{/if}
  {#if props}<div class="panel__group panel__props">{@render props()}</div>{/if}
  <div class="panel__group panel__main">
    {#each main as a (a.id)}
      <span class="main">
        <Button
          variant={a.id === "done" ? "primary" : "secondary"}
          size="sm"
          loading={busy && a.id === "done"}
          disabled={busy}
          aria-label={a.label + ariaKeys(a.keys)}
          onmousedown={(e: MouseEvent) => e.preventDefault()}
          onclick={() => onaction(a.id)}
        >
          {a.label}<span class="main__key" class:main__key--always={a.id === "done"} aria-hidden="true">{a.short}</span>
        </Button>
        <Tip label={a.hint} keys={[...a.keys]} side={tips} />
      </span>
    {/each}
  </div>
  <div class="panel__group panel__more">
    {#each actions as a (a.id)}
      <button
        type="button"
        class="act"
        aria-label={a.label + ariaKeys(a.keys)}
        disabled={busy}
        aria-disabled={a.disabled || undefined}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => !a.disabled && onaction(a.id)}
      >
        <Ico name={a.icon} size={16} />
        <Tip label={a.label} keys={a.keys} side={tips} />
      </button>
    {/each}
  </div>
</div>

<style>
  /* popover pair: r24 / pad 8 → 32 px capsules concentric in the corners (design-system §3.2) */
  .panel {
    position: fixed;
    z-index: 5;
    display: grid;
    grid-template-columns: auto auto;
    grid-template-areas:
      "tools main"
      "props more";
    align-items: center;
    justify-items: start;
    gap: 8px 12px;
    max-width: calc(100vw - 16px);
    padding: var(--pad-popover);
    border-radius: var(--r-popover);
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    color: var(--color-ink);
    transition: opacity var(--dur-fast) var(--ease-out-soft);
  }
  .panel--ghost {
    opacity: 0.25;
  }
  .panel--through {
    pointer-events: none;
  }
  .panel--busy {
    cursor: wait;
  }
  .panel--busy :global(button) {
    cursor: wait;
  }
  .panel--measuring {
    visibility: hidden;
  }
  .panel__group {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .panel__tools {
    grid-area: tools;
  }
  .panel__props {
    grid-area: props;
  }
  .panel__main {
    grid-area: main;
    justify-self: end;
    gap: 4px;
  }
  .panel__more {
    grid-area: more;
    justify-self: end;
  }
  /* No room for the keys on Save / Copy (the full panel is 920 px + 2 × 8): the hints keep them. */
  @media (max-width: 936px) {
    .main__key:not(.main__key--always) {
      display: none;
    }
  }
  /* a monitor narrower than tools + Save / Copy / Done: the actions get a row of their own */
  @media (max-width: 848px) {
    .panel {
      grid-template-areas:
        "tools tools"
        "props props"
        "more main";
    }
    .panel__more {
      justify-self: start;
    }
  }
  .act {
    position: relative; /* anchors its Tip */
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: var(--h-md);
    height: var(--h-md);
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    transition:
      background-color var(--dur-fast) var(--ease-out-soft),
      color var(--dur-fast) var(--ease-out-soft),
      transform var(--dur-fast) var(--ease-out-soft);
  }
  .act:hover:not(:disabled, [aria-disabled="true"]) {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .act:active:not(:disabled, [aria-disabled="true"]) {
    background: var(--color-hover);
    transform: scale(0.97);
  }
  /* OCR off is aria-disabled (not disabled), so its tooltip still explains why */
  .act:disabled,
  .act[aria-disabled="true"] {
    opacity: 0.45;
  }
  .main {
    position: relative; /* anchors its Tip */
    display: inline-flex;
  }
  .main__key {
    margin-left: 7px;
    font-family: var(--font-mono);
    font-size: var(--text-micro);
    font-weight: 500;
    opacity: 0.6;
  }
</style>
