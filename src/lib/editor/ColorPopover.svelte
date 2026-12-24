<script lang="ts">
  // "Other colours" of the properties row (SPEC §9.3 "Свойства"): the system palette, a HEX field
  // and the 3 most recent custom colours. The 8 presets are in the row itself — not repeated here.
  // The swatches are user content — the only colour in the editor's chrome. A raised popover
  // (r24 / pad 8 → 32 px capsules inside); Esc closes it without reaching the editor's Esc ladder.
  import { onMount } from "svelte";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import { t } from "$lib/i18n/index.svelte";
  import { popSide } from "./ui";

  interface Props {
    value: string;
    recent: readonly string[];
    /** `live` — the system picker is still being dragged (applied, but not "recent" yet) */
    onpick: (color: string, live?: boolean) => void;
    onclose: () => void;
  }
  let { value, recent, onpick, onclose }: Props = $props();

  let hex = $state("");
  let hexBad = $state(false);
  let root: HTMLDivElement;
  /** opens below its swatch; above when the window/monitor edge leaves no room (overlay panel low on screen) */
  let side = $state<"below" | "above">("below");
  $effect(() => {
    hex = value.replace(/^#/, "").toUpperCase();
    hexBad = false;
  });

  onMount(() => {
    const anchor = root.parentElement?.getBoundingClientRect();
    if (anchor) side = popSide(anchor, root.offsetHeight + 8, window.innerHeight);
  });

  const HEX = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i;
  function parseHex(v: string): string | null {
    const m = HEX.exec(v.trim());
    if (!m) return null;
    const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
    return `#${h.toLowerCase()}`;
  }
  function commitHex(): void {
    const c = parseHex(hex);
    hexBad = c === null;
    if (c && c !== value) onpick(c);
  }

  function onKeydown(e: KeyboardEvent): void {
    // nothing typed here reaches the editor's shortcuts — nor WebView2's (F5 would reload the window)
    e.stopPropagation();
    if (isBrowserShortcut(e, { find: true })) e.preventDefault();
    if (e.code === "Escape") {
      e.preventDefault();
      onclose();
    } else if ((e.code === "Enter" || e.code === "NumpadEnter") && (e.target as HTMLElement).tagName === "INPUT") {
      e.preventDefault();
      commitHex();
    }
  }

  function onWindowDown(e: PointerEvent): void {
    if (root && !root.contains(e.target as Node) && !(e.target as HTMLElement).closest?.("[data-color-trigger]")) onclose();
  }

  const keep = (e: MouseEvent) => {
    if ((e.target as HTMLElement).tagName !== "INPUT") e.preventDefault();
  };
</script>

<svelte:window onpointerdown={onWindowDown} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="pop squircle" class:pop--above={side === "above"} role="dialog" aria-label={t("editor.prop.color")} tabindex="-1" bind:this={root} onkeydown={onKeydown} onmousedown={keep}>
  <label class="any">
    <input
      type="color"
      {value}
      oninput={(e) => onpick((e.currentTarget as HTMLInputElement).value.toLowerCase(), true)}
      onchange={(e) => onpick((e.currentTarget as HTMLInputElement).value.toLowerCase())}
    />
    <span class="any__chip" style:--sw={value} aria-hidden="true"></span>{t("editor.color.custom")}
  </label>
  <span class="hex" class:hex--bad={hexBad}>
    <span class="hex__hash" aria-hidden="true">#</span>
    <input class="hex__field" type="text" spellcheck="false" maxlength="7" aria-label={t("editor.color.hex")} aria-invalid={hexBad} bind:value={hex} onblur={commitHex} />
  </span>
  {#if recent.length}
    <div class="recent" role="group" aria-label={t("editor.color.recent")}>
      <span class="recent__cap">{t("editor.color.recent")}</span>
      {#each recent as c (c)}
        <button type="button" class="recent__btn" class:is-on={value.toLowerCase() === c} style:--sw={c} aria-pressed={value.toLowerCase() === c} aria-label={c.toUpperCase()} title={c.toUpperCase()} onclick={() => onpick(c)}></button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .pop {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 184px;
    padding: var(--pad-popover);
    border-radius: var(--r-popover);
    background: var(--color-raised);
    box-shadow: var(--shadow-pop);
    transform-origin: 16px 0; /* its 32 px button */
    transition:
      opacity var(--dur-pop) var(--ease-out),
      transform var(--dur-pop) var(--ease-out);
  }
  .pop--above {
    top: auto;
    bottom: calc(100% + 8px);
    transform-origin: 16px 100%;
  }
  @starting-style {
    .pop {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  /* the whole capsule opens the system palette */
  .any {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px 0 8px;
    border-radius: 999px;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 500;
    cursor: pointer;
    transition: var(--tr-control);
  }
  .any:hover {
    background: var(--color-track);
  }
  .any:active {
    background: var(--color-hover);
  }
  .any input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
  }
  .any:has(input:focus-visible),
  .hex:has(input:focus) {
    outline: var(--focus-ring);
    outline-offset: var(--focus-offset);
  }
  .any__chip,
  .recent__btn::before {
    width: 16px;
    height: 16px;
    border-radius: 999px;
    background: var(--sw);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-ink) 18%, transparent);
  }
  .hex {
    display: flex;
    align-items: center;
    height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    background: var(--color-track);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
  }
  .hex--bad {
    color: var(--color-danger);
  }
  .hex__hash {
    color: var(--color-ink-3);
  }
  .hex__field {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-transform: uppercase;
    outline: none;
  }
  .recent {
    display: flex;
    align-items: center;
    height: 32px;
    padding-left: 12px;
  }
  .recent__cap {
    margin-right: auto;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
  }
  .recent__btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    transition: var(--tr-control);
  }
  .recent__btn::before {
    content: "";
  }
  .recent__btn:hover {
    background: var(--color-track);
  }
  .recent__btn.is-on {
    background: var(--color-selected);
  }
</style>
