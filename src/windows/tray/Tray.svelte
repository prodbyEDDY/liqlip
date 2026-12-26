<script lang="ts">
  // The tray menu of Windows (ARCHITECTURE §16.3): floating pieces over the icon. The last copies,
  // dictation, four round buttons, a line of the rest; "More" and "Pause" take the place of the
  // copies, so what is under the cursor never moves. Rust places the window and hides it when it
  // loses the focus; on every `tray:open` the page reads the state, draws it and asks to be shown.
  // Keys: arrows, Enter, Esc (a step back, then away). Preview: /tray.html?mock-tray=top,rec,stack
  import { onMount, tick } from "svelte";
  import { moveFocus } from "$lib/arrowNav";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import Ico from "$lib/components/Ico.svelte";
  import LiquidDisc from "$lib/components/LiquidDisc.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { refuseDrop } from "$lib/dropGuard";
  import type { IconName } from "$lib/icons";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { captureStatus, clipCopy, clipsList, recordState, settingsGet, settingsOpen, trayAction, trayClose, trayShow, trayState } from "$lib/ipc/commands";
  import { onTrayOpen } from "$lib/ipc/events";
  import { isImageKind, type Clip, type Settings, type TrayMenu } from "$lib/ipc/types";
  import { colorValue } from "../picker/format";
  import { baseName } from "../picker/preview";
  import { triggerParts } from "../settings/dictation/logic";
  import { comboLabel } from "../settings/logic";
  import { DELAYS, DELETES, DICTATE, HISTORY, LAST, PAUSES, QUIT, RECORD, RESUME, SCREEN, SETTINGS, SHOT, SHOTS, SKIP, STACK, TEXT, type Item } from "./items";

  /** The word "Copied" is read, then the menu goes. */
  const READ_MS = 650;

  let menu = $state.raw<TrayMenu | null>(null);
  let clips = $state.raw<Clip[]>([]);
  let settings = $state.raw<Settings | null>(null);
  let filming = $state(false);
  let view = $state<"copies" | "more" | "pause">("copies");
  let shown = $state(false);
  let copied = $state(0);
  let failed = $state(false);
  let root = $state<HTMLElement>();
  let opening = 0;

  const paused = $derived(menu?.status.pausedUntil ?? null);
  const until = $derived(
    paused === null || paused < 0 ? t("tray.paused") : new Date(paused).toLocaleTimeString(getLocale(), { hour: "2-digit", minute: "2-digit" }),
  );
  const trigger = $derived(settings?.dictation.triggers[0]?.input ?? "");
  const triggerText = $derived(trigger ? triggerParts(trigger).map((p) => ("key" in p ? t(p.key) : p.text)).join(" + ") : "");
  const chord = (combo: string | undefined) => (combo ? comboLabel(combo) : undefined);

  async function open(): Promise<void> {
    const mine = ++opening;
    shown = false;
    [view, copied, failed] = ["copies", 0, false];
    const none = { text: "", exclude: [], filter: {}, cursor: null, limit: 3 };
    // A part that fails leaves its place empty; the menu still opens.
    const [m, page, s, rec] = await Promise.all([trayState().catch(() => null), clipsList(none).catch(() => null), settingsGet().catch(() => null), recordState().catch(() => null)]);
    if (mine !== opening) return;
    [menu, clips, settings, filming] = [m, page?.items ?? [], s, rec !== null && rec.phase !== "idle"];
    await tick();
    await trayShow().catch((e) => console.error("[tray] show", e));
    if (mine !== opening) return;
    shown = true;
    root?.focus();
  }

  function close(): void {
    shown = false;
    void trayClose().catch((e) => console.error("[tray] close", e));
  }

  async function run(item: Item): Promise<void> {
    try {
      menu = await trayAction(item.id);
      failed = false;
      if (view === "pause") view = "copies";
    } catch (e) {
      console.error("[tray]", item.id, e);
      failed = true;
    }
  }

  async function copy(clip: Clip): Promise<void> {
    try {
      await clipCopy({ ids: [clip.id], mode: "auto" });
      copied = clip.id;
      const mine = opening;
      setTimeout(() => mine === opening && close(), READ_MS);
    } catch (e) {
      console.error("[tray] copy", e);
      failed = true;
    }
  }

  function dictate(): void {
    if (menu?.dictation != null) return void run(DICTATE);
    close();
    void settingsOpen("dictation").catch((e) => console.error("[tray] settings_open", e));
  }

  const words = (c: Clip) => (c.kind === "file" ? baseName(c.preview.split("\n")[0]) : c.title || c.preview.trim());

  function onKeydown(e: KeyboardEvent): void {
    if (isBrowserShortcut(e)) return e.preventDefault();
    if (e.key === "Escape") {
      e.preventDefault();
      if (view === "copies") close();
      else view = "copies";
    } else if (root) moveFocus(e, root, "button:not(:disabled)");
  }

  onMount(() => {
    void open();
    const off = onTrayOpen(() => void open());
    // A pause that ends while the menu is open.
    const timer = setInterval(() => {
      if (shown && paused !== null && paused > 0) void captureStatus().then((status) => menu && (menu = { ...menu, status }), () => {});
    }, 5000);
    return () => {
      clearInterval(timer);
      void off.then((f) => f());
    };
  });
</script>

<svelte:window onkeydown={onKeydown} onblur={() => (shown = false)} ondragenter={refuseDrop} ondragover={refuseDrop} ondrop={refuseDrop} oncontextmenu={(e) => e.preventDefault()} />

{#snippet pick(item: Item, cls: string, label = t(item.text, { n: item.n ?? 0 }))}
  <button type="button" class={cls} onclick={() => void run(item)}>{label}</button>
{/snippet}

{#snippet round(icon: IconName, label: string, onclick: () => void, keys?: string, on = false)}
  <button type="button" class="round" class:round--on={on} title={keys} {onclick}>
    <Ico name={icon} size={22} /><span>{label}</span>
  </button>
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (beside the pieces = away; Esc does it from the keyboard) -->
<div class="stage" onpointerdown={(e) => e.target === e.currentTarget && close()}>
  {#if menu}
    <div class="menu" class:menu--down={!menu.up} class:menu--shown={shown} style:--origin="{menu.originX - 24}px" role="dialog" aria-label={t("tray.label")} tabindex="-1" bind:this={root}>
      {#if view === "more"}
        <div class="panel panel--list squircle">
          {@render pick(RECORD, "row", t(filming ? "tray.recordStop" : "tray.record"))}
          {#if menu.stack > 0}{@render pick(STACK, "row", t("tray.stack", { n: menu.stack }))}{/if}
          {#if menu.dictation !== null}{@render pick(LAST, "row")}{/if}
          {#each SHOTS as item (item.id)}{@render pick(item, "row")}{/each}
          <div class="line" role="group" aria-label={t("tray.delay")}>
            <span>{t("tray.delay")}</span>
            <div class="chips">{#each DELAYS as item (item.id)}{@render pick(item, "chip")}{/each}</div>
          </div>
          <div class="line">
            <span>{t(SKIP.text)}</span>
            <Toggle checked={menu.status.ignoreNext} onChange={() => void run(SKIP)} ariaLabel={t(SKIP.text)} />
          </div>
          <div class="line line--tall" role="group" aria-label={t("tray.delete")}>
            <span>{t("tray.delete")}</span>
            <div class="chips chips--wide">{#each DELETES as item (item.id)}{@render pick(item, "chip")}{/each}</div>
          </div>
        </div>
      {:else if view === "pause"}
        <div class="panel panel--pause squircle" role="group" aria-label={t("tray.pause.title")}>
          <span class="title">{t("tray.pause.title")}</span>
          <div class="chips chips--wide">{#each PAUSES as item (item.id)}{@render pick(item, "chip")}{/each}</div>
        </div>
      {:else}
        <div class="panel panel--copies squircle" role="group" aria-label={t("tray.recent")}>
          {#each clips as clip (clip.id)}
            {@const color = colorValue(clip)}
            {@const image = isImageKind(clip.kind) && clip.thumbUrl}
            <button type="button" class="clip squircle" class:clip--image={image} style:--swatch={color} class:clip--color={color} aria-label={image ? t("tray.picture") : undefined} onclick={() => void copy(clip)}>
              {#if image}<img src={clip.thumbUrl} alt="" draggable="false" />{:else}<span class="words">{words(clip)}</span>{/if}
              {#if copied === clip.id}<span class="done reveal"><Ico name="check" size={14} />{t("tray.copied")}</span>{/if}
            </button>
          {:else}
            <p class="empty">{t("tray.empty")}</p>
          {/each}
        </div>
      {/if}

      <button type="button" class="dictate" onclick={dictate}>
        <LiquidDisc size={40} voice={menu.dictation === true} live={shown} />
        <span class="dictate__text">{t(menu.dictation ? "tray.stop" : "tray.dictate")}</span>
        {#if menu.dictation === false && triggerText}<kbd>{triggerText}</kbd>{:else if menu.dictation === null}<Ico name="chevronRight" size={16} />{/if}
      </button>

      <div class="rounds">
        {@render round("camera", t(SHOT.text), () => void run(SHOT), chord(settings?.hotkeys.shotRegion))}
        {@render round("clipboard", t(HISTORY.text), () => void run(HISTORY), chord(settings?.hotkeys.summon))}
        {#if paused !== null}
          {@render round("play", until, () => void run(RESUME), t(RESUME.text), true)}
        {:else}
          {@render round("pause", t("tray.pause"), () => (view = view === "pause" ? "copies" : "pause"), undefined, view === "pause")}
        {/if}
        {@render round("settings", t(SETTINGS.text), () => void run(SETTINGS))}
      </div>

      <div class="foot">
        {@render pick(SCREEN, "link")}
        {@render pick(TEXT, "link")}
        {@render pick(QUIT, "link")}
        <button type="button" class="link link--more" class:link--on={view === "more"} aria-label={t(view === "more" ? "tray.less" : "tray.more")} aria-expanded={view === "more"} onclick={() => (view = view === "more" ? "copies" : "more")}>
          <Ico name={view === "more" ? "x" : "more"} size={18} />
        </button>
      </div>
      {#if failed}<p class="failed reveal" role="alert"><Ico name="warning" size={14} />{t("tray.error")}</p>{/if}
    </div>
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
  }
  /* The window: 320 px of pieces and 24 px around them for the shadows (tray/popup.rs). */
  .stage {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 24px;
  }
  .stage:has(.menu--down) {
    justify-content: flex-start;
  }
  /* The line of the rest is next to the icon, the copies are away from it. */
  .menu {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    color: var(--color-ink);
    font-size: var(--text-row);
    font-weight: 500;
    transform-origin: var(--origin) calc(100% + 20px);
  }
  .menu--down {
    flex-direction: column-reverse;
    transform-origin: var(--origin) -20px;
  }
  .menu:focus {
    outline: none;
  }
  /* The pieces come out of the icon, the nearest one first. */
  .menu > :global(*) {
    opacity: 0;
    transform: translateY(12px) scale(0.94);
  }
  .menu--down > :global(*) {
    transform: translateY(-12px) scale(0.94);
  }
  .menu--shown > :global(*) {
    opacity: 1;
    transform: none;
    transition:
      background-color var(--dur-press) ease,
      scale var(--dur-press) var(--ease-out),
      opacity var(--dur-pop) var(--ease-out),
      transform var(--dur-notice) var(--ease-out);
  }
  .menu--shown > .rounds {
    transition-delay: calc(var(--dur-pop) * 0.15);
  }
  .menu--shown > .panel {
    transition-delay: calc(var(--dur-pop) * 0.4);
  }
  .panel,
  .round,
  .foot,
  .failed {
    background: var(--color-tile);
    box-shadow: var(--shadow-over);
  }
  .panel {
    padding: 6px;
    border-radius: 36px;
  }
  button {
    border: 0;
    color: inherit;
    font: inherit;
    transition: var(--tr-control);
  }

  .panel--copies {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    height: 104px;
  }
  .clip {
    position: relative;
    display: flex;
    align-items: flex-start;
    min-width: 0;
    padding: 12px;
    overflow: hidden;
    border-radius: 30px;
    background: var(--color-card);
    font-size: var(--text-secondary);
    line-height: 1.35;
    text-align: left;
  }
  .clip:hover {
    background: var(--color-card-hover);
  }
  .words {
    display: -webkit-box;
    overflow: hidden;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
  }
  .clip--image {
    padding: 0;
  }
  .clip img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: opacity var(--dur-press) ease;
  }
  .clip--image:hover img {
    opacity: 0.86;
  }
  /* A colour is shown by itself; its code lies on a quiet plate, so any colour is fine under it. */
  .clip--color,
  .clip--color:hover {
    align-items: flex-end;
    padding: 8px;
    background: var(--swatch);
  }
  .clip--color .words {
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--color-tile);
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    -webkit-line-clamp: 1;
    line-clamp: 1;
  }
  .done {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    background: var(--color-ink);
    color: var(--color-paper);
    font-weight: 600;
  }
  .empty {
    grid-column: 1 / -1;
    align-self: center;
    margin: 0;
    padding: 0 24px;
    color: var(--color-ink-3);
    text-align: center;
    text-wrap: balance;
  }

  .panel--list {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 8px;
    overflow-y: auto;
  }
  .row,
  .line {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 40px;
    padding: 0 14px;
    text-align: left;
  }
  .row {
    --press: 1;
    border-radius: 999px;
    background: transparent;
  }
  .row:hover {
    background: var(--color-track);
  }
  .line--tall {
    flex-direction: column;
    align-items: stretch;
    padding: 10px 14px 6px;
  }
  .panel--pause {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 12px;
    height: 104px;
    padding: 6px 16px;
  }
  .title {
    padding: 0 6px;
    font-weight: 600;
  }
  .chips {
    display: flex;
    gap: 4px;
  }
  .chips--wide > :global(.chip) {
    flex: 1 1 auto;
  }
  .chip {
    height: var(--h-md);
    padding: 0 10px;
    border-radius: 999px;
    background: var(--color-track);
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
  }
  .chip:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }

  .dictate {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    height: 60px;
    padding: 0 20px 0 10px;
    border-radius: 999px;
    background: var(--color-cap);
    box-shadow: var(--shadow-over);
    color: var(--color-on-cap);
    text-align: left;
  }
  .dictate:hover {
    background: var(--color-cap-hover);
  }
  .dictate__text {
    flex: 1;
    font-size: 17px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .dictate kbd {
    opacity: 0.72;
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
  }

  .rounds {
    display: grid;
    flex: none;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .round {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-width: 0;
    aspect-ratio: 1;
    padding: 0;
    border-radius: 999px;
    font-size: var(--text-meta);
  }
  .round:hover {
    background: var(--color-card-hover);
  }
  .round--on,
  .round--on:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }

  .foot {
    display: flex;
    flex: none;
    justify-content: space-between;
    padding: 4px;
    border-radius: 999px;
  }
  .link {
    height: var(--h-lg);
    padding: 0 12px;
    border-radius: 999px;
    background: transparent;
    white-space: nowrap;
  }
  .link:hover {
    background: var(--color-track);
  }
  .link--more {
    display: grid;
    place-items: center;
    width: var(--h-lg);
    padding: 0;
  }
  .link--on {
    background: var(--color-track);
  }
  .failed {
    position: absolute;
    left: 50%;
    top: 12px;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 8px 14px;
    border-radius: 999px;
    translate: -50% 0;
    white-space: nowrap;
  }
</style>
