<script lang="ts">
  // Pills (32 px capsules, control wash → ink when active; the number of records is in the tooltip —
  // on the row it only pushed Favorites and the folders out of sight) — built-ins, then
  // folders. The row scrolls sideways (wheel included) out to the panel edges; the side(s)
  // with more pills fade out (mask), and the active pill is kept clear of the fade. Folders: "+" → inline name field (Enter /
  // Esc; "exists" explained inline), double click or the context menu → rename inline, drag a
  // folder pill to reorder (`folder_move`), delete from the context menu with a confirmation
  // (SPEC §3.9). While a card is dragged the row holds only where it can go — Favorites, the folders,
  // "+" for a new one — so no folder is out of reach beyond the edge. Alt held: 1…9 on the pills.
  // An edge panel shows Favorites and Frequent by their icons, leaving the width to the types.
  import Ico from "$lib/components/Ico.svelte";
  import { getLocale, t, type TranslationKey } from "$lib/i18n/index.svelte";
  import type { IconName } from "$lib/icons";
  import { shelf, type FolderError } from "./shelf.svelte";
  import { overlays } from "./overlays.svelte";
  import { toasts } from "./toasts.svelte";
  import { drag } from "./drag.svelte";
  import { keyboard } from "./keyboard.svelte";
  import { createFolderAndMove } from "./overlays/layerActions";
  import { pluralCategory } from "./format";
  import { folderDropBefore, pillLabelKey, type BuiltinPill, type Pill } from "./pills";

  let strip = $state<HTMLDivElement | null>(null);

  // ── keep the active pill in view (Ctrl+Tab, Alt+N) ──
  $effect(() => {
    const id = shelf.pill;
    void drag.active; // the whole row is back after a drag
    if (!strip) return;
    const el = strip.querySelector<HTMLElement>(`[data-pill="${CSS.escape(id)}"]`);
    el?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  function onWheel(e: WheelEvent) {
    if (!strip || strip.scrollWidth <= strip.clientWidth) return;
    if (Math.abs(e.deltaX) >= Math.abs(e.deltaY)) return;
    strip.scrollLeft += e.deltaY;
    e.preventDefault();
  }

  // ── overflow cues: fade the edge(s) that hide more pills ──
  let fadeStart = $state(false);
  let fadeEnd = $state(false);
  function syncFade() {
    if (!strip) return;
    const max = strip.scrollWidth - strip.clientWidth;
    fadeStart = strip.scrollLeft > 1;
    fadeEnd = strip.scrollLeft < max - 1;
  }
  $effect(() => {
    if (!strip) return;
    const el = strip;
    const ro = new ResizeObserver(syncFade);
    ro.observe(el);
    for (const child of el.children) ro.observe(child);
    syncFade();
    return () => ro.disconnect();
  });
  $effect(() => {
    void shelf.pills;
    void shelf.counts;
    void adding;
    void drag.active;
    requestAnimationFrame(syncFade);
  });

  const shown = $derived(drag.active ? shelf.pills.filter((p) => p.droppable) : shelf.pills);
  const narrow = $derived(shelf.layout.width < 600);
  /** Which pill Alt+N opens, while Alt is held. */
  const digit = (p: Pill) => (keyboard.held === "Alt" ? shelf.pills.indexOf(p) + 1 : 0);

  // More destinations than fit: holding the card at an edge brings the rest.
  $effect(() => {
    if (!drag.active || !strip) return;
    const el = strip;
    const timer = setInterval(() => {
      const r = el.getBoundingClientRect();
      if (drag.y < r.top || drag.y > r.bottom) return;
      if (drag.x > r.right - 40) el.scrollLeft += 10;
      else if (drag.x < r.left + 40) el.scrollLeft -= 10;
    }, 16);
    return () => clearInterval(timer);
  });

  const label = (p: Pill) => (p.builtin ? t(pillLabelKey(p.id as BuiltinPill)) : p.name);
  const errorText = (e: FolderError) => t(`picker.folder.error.${e}` as TranslationKey);

  // ── new folder ──
  let adding = $state(false);
  let addError = $state<FolderError | null>(null);
  let busy = false;

  /** Cards dropped on "+": name the folder, they move into it. */
  $effect(() => {
    if (!shelf.newFolderFor) return;
    void shelf.makeInteractive();
    adding = true;
    addError = null;
  });
  function stopAdding() {
    adding = false;
    addError = null;
    shelf.newFolderFor = null;
  }

  async function create(name: string): Promise<FolderError | null> {
    const cards = shelf.newFolderFor;
    if (!cards) return shelf.createFolder(name);
    const key = await createFolderAndMove(name, cards);
    return key === null ? null : key === "picker.folder.error.exists" ? "exists" : key === "picker.folder.error.invalid" ? "invalid" : "failed";
  }

  async function commitNew(el: HTMLInputElement, onBlur = false) {
    // Esc and a successful Enter close the field before focus moves back to the search; the
    // blur that follows must not create the folder (again) — the field is already gone.
    if (busy || !adding) return;
    const name = el.value.trim();
    if (!name) {
      stopAdding();
      return;
    }
    busy = true;
    const err = await create(name);
    busy = false;
    if (err) {
      addError = err;
      if (!onBlur) el.select();
      return;
    }
    stopAdding();
    shelf.focusSearch(false);
  }

  function onNewKey(e: KeyboardEvent) {
    const el = e.currentTarget as HTMLInputElement;
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      void commitNew(el);
    } else if (e.key === "Escape") {
      // Esc cancels the field — it must not also reach the window (which would close the shelf).
      e.preventDefault();
      e.stopPropagation();
      stopAdding();
      shelf.focusSearch(false);
    }
  }

  // ── rename ──
  let renameError = $state<FolderError | null>(null);

  async function commitRename(id: number, el: HTMLInputElement, onBlur = false) {
    if (shelf.renamingFolder !== id || busy) return;
    busy = true;
    const err = await shelf.renameFolder(id, el.value);
    busy = false;
    if (err && !onBlur) {
      renameError = err;
      el.select();
      return;
    }
    // Focus left the field with a name the store refused: the old name stays — say why
    // instead of silently dropping what was typed.
    if (err) toasts.error(errorText(err));
    shelf.renamingFolder = null;
    renameError = null;
    if (!onBlur) shelf.focusSearch(false);
  }

  function onRenameKey(id: number, e: KeyboardEvent) {
    const el = e.currentTarget as HTMLInputElement;
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      void commitRename(id, el);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      shelf.renamingFolder = null;
      renameError = null;
      shelf.focusSearch(false);
    }
  }

  function autofocus(el: HTMLInputElement) {
    el.focus();
    el.select();
  }

  // ── context menu ──
  function onContext(p: Pill, e: MouseEvent) {
    if (p.id === "snippets") {
      // W2-C: the Snippets pill's menu — New snippet… · Manage in Settings.
      e.preventDefault();
      overlays.open("pillMenu", { snippets: true, anchor: { x: e.clientX, y: e.clientY } });
      return;
    }
    if (p.folderId === null) return;
    e.preventDefault();
    overlays.open("pillMenu", { folderId: p.folderId, anchor: { x: e.clientX, y: e.clientY } });
  }

  // ── reorder folders by dragging their pills ──
  let press: { id: number; x: number; y: number } | null = null;
  let reorder = $state<{ id: number; x: number; to: number } | null>(null);
  let suppressClick = false;

  function folderOrder(): number[] {
    return shelf.pills.filter((p) => p.folderId !== null).map((p) => p.folderId!);
  }

  function insertionIndex(x: number, dragged: number): number {
    const els = [...(strip?.querySelectorAll<HTMLElement>("[data-folder]") ?? [])].filter((el) => Number(el.dataset.folder) !== dragged);
    let i = 0;
    for (const el of els) {
      const r = el.getBoundingClientRect();
      if (x > r.left + r.width / 2) i++;
    }
    return i;
  }

  function onPillDown(p: Pill, e: PointerEvent) {
    // A reorder dropped over another pill gets no click to swallow: don't eat the next one.
    suppressClick = false;
    if (p.folderId === null || e.button !== 0 || shelf.renamingFolder !== null) return;
    press = { id: p.folderId, x: e.clientX, y: e.clientY };
    window.addEventListener("pointermove", onPressMove);
    window.addEventListener("pointerup", onPressUp);
    window.addEventListener("pointercancel", endPress);
  }

  function onPressMove(e: PointerEvent) {
    if (!press) return;
    if (!reorder) {
      if (Math.abs(e.clientX - press.x) < 6 && Math.abs(e.clientY - press.y) < 6) return;
      reorder = { id: press.id, x: e.clientX, to: insertionIndex(e.clientX, press.id) };
      return;
    }
    reorder = { ...reorder, x: e.clientX, to: insertionIndex(e.clientX, reorder.id) };
    // Auto-scroll the strip near its edges.
    const r = strip?.getBoundingClientRect();
    if (strip && r) {
      if (e.clientX < r.left + 24) strip.scrollLeft -= 12;
      else if (e.clientX > r.right - 24) strip.scrollLeft += 12;
    }
  }

  function onPressUp() {
    const r = reorder;
    endPress();
    if (!r) return;
    suppressClick = true;
    const order = folderOrder();
    const beforeId = folderDropBefore(order, r.id, r.to);
    const currentBefore = folderDropBefore(order, r.id, order.indexOf(r.id));
    if (beforeId !== currentBefore) void shelf.moveFolder(r.id, beforeId);
  }

  function endPress() {
    press = null;
    reorder = null;
    window.removeEventListener("pointermove", onPressMove);
    window.removeEventListener("pointerup", onPressUp);
    window.removeEventListener("pointercancel", endPress);
  }

  $effect(() => () => endPress());

  function onPillClick(p: Pill) {
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    shelf.setPill(p.id);
  }

  /** Marker position: before the `to`-th remaining folder pill. */
  const markerFolder = $derived.by(() => {
    if (!reorder) return null;
    const rest = folderOrder().filter((id) => id !== reorder!.id);
    return { before: rest[reorder.to] ?? null, last: rest[rest.length - 1] ?? null };
  });

  const PILL_ICON: Partial<Record<Pill["id"], IconName>> = { favorites: "heart", frequent: "chart" };
  const compact = (p: Pill) => narrow && p.id in PILL_ICON;
  function pillIcon(p: Pill): IconName | null {
    if (p.folderId !== null) return "folder";
    return p.id === "favorites" || compact(p) ? (PILL_ICON[p.id] ?? null) : null;
  }

  function tooltip(pill: Pill): string | undefined {
    const count = shelf.counts ? t(`picker.count.items.${pluralCategory(pill.count, getLocale())}` as TranslationKey, { n: pill.count }) : "";
    const name = compact(pill) ? label(pill) : "";
    const hint = pill.folderId !== null ? t("picker.folder.hint") : pill.id === "frequent" ? t("picker.use.frequent.hint") : "";
    return [name, count, hint].filter(Boolean).join("\n") || undefined;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="tabs"
  class:tabs--fade-start={fadeStart}
  class:tabs--fade-end={fadeEnd}
  bind:this={strip}
  onwheel={onWheel}
  onscroll={syncFade}
  role="tablist"
  aria-label={t("picker.pills.label")}
>
  {#each shown as pill (pill.id)}
    {@const droppable = drag.active && pill.droppable}
    {@const icon = pillIcon(pill)}
    {@const n = digit(pill)}
    {@const isRenaming = pill.folderId !== null && shelf.renamingFolder === pill.folderId}
    <div
      class="tabwrap"
      role="presentation"
      class:tabwrap--marker-before={markerFolder?.before === pill.folderId && pill.folderId !== null}
      class:tabwrap--marker-after={markerFolder && markerFolder.before === null && markerFolder.last === pill.folderId && pill.folderId !== null}
      data-folder={pill.folderId ?? undefined}
    >
      {#if isRenaming}
        <input
          class="pill-input selectable"
          type="text"
          maxlength="64"
          value={pill.name}
          aria-label={t("picker.folder.renameLabel")}
          aria-invalid={renameError !== null}
          use:autofocus
          onkeydown={(e) => onRenameKey(pill.folderId!, e)}
          oninput={() => (renameError = null)}
          onblur={(e) => void commitRename(pill.folderId!, e.currentTarget as HTMLInputElement, true)}
        />
        {#if renameError}
          <span class="pill-err" role="alert"><Ico name="warning" size={12} />{errorText(renameError)}</span>
        {/if}
      {:else}
        <button
          type="button"
          role="tab"
          aria-selected={shelf.pill === pill.id}
          class="pill"
          class:pill--active={shelf.pill === pill.id}
          class:pill--drop={droppable}
          class:pill--dropover={droppable && drag.over === pill.id}
          class:pill--dragging={reorder?.id === pill.folderId && pill.folderId !== null}
          class:pill--icon={compact(pill)}
          aria-label={compact(pill) ? label(pill) : undefined}
          data-pill={pill.id}
          data-drop={droppable ? pill.id : undefined}
          title={tooltip(pill)}
          onmousedown={(e) => e.preventDefault()}
          onpointerdown={(e) => onPillDown(pill, e)}
          onclick={() => onPillClick(pill)}
          ondblclick={() => {
            if (pill.folderId !== null) {
              renameError = null;
              void shelf.makeInteractive(); // the name field needs the keyboard
              shelf.renamingFolder = pill.folderId;
            }
          }}
          oncontextmenu={(e) => onContext(pill, e)}
        >
          {#if icon}<Ico name={icon} size={compact(pill) ? 16 : 14} />{/if}
          {#if !compact(pill)}<span class="pill__label">{label(pill)}</span>{/if}
          {#if n > 0 && n < 10}<span class="pill__digit" aria-hidden="true">{n}</span>{/if}
        </button>
      {/if}
    </div>
  {/each}

  {#if adding}
    <div class="tabwrap" role="presentation">
      <input
        class="pill-input selectable"
        type="text"
        maxlength="64"
        placeholder={t("picker.folder.placeholder")}
        aria-label={t("picker.folder.new")}
        aria-invalid={addError !== null}
        use:autofocus
        onkeydown={onNewKey}
        oninput={() => (addError = null)}
        onblur={(e) => void commitNew(e.currentTarget as HTMLInputElement, true)}
      />
      {#if addError}
        <span class="pill-err" role="alert"><Ico name="warning" size={12} />{errorText(addError)}</span>
      {/if}
    </div>
  {:else}
    <button
      type="button"
      class="pill pill--add"
      class:pill--drop={drag.active}
      class:pill--dropover={drag.active && drag.over === "new"}
      class:pill--named={drag.active}
      data-drop={drag.active ? "new" : undefined}
      title={t("picker.folder.new")}
      aria-label={t("picker.folder.new")}
      onmousedown={(e) => e.preventDefault()}
      onclick={async () => {
        await shelf.makeInteractive();
        adding = true;
        addError = null;
      }}
    >
      <Ico name="plus" size={15} />
      {#if drag.active}<span class="pill__label">{t("picker.folder.new")}</span>{/if}
    </button>
  {/if}
</div>

<style>
  /* Out to the panel edges (negative margin = the panel padding) so pills scroll under a
     soft fade instead of being cut at an invisible line; 4 px of vertical padding keeps
     focus rings and the drop "lift" inside the scroll box. */
  .tabs {
    --fade: 28px;
    display: flex;
    flex: 0 0 auto;
    flex-wrap: nowrap;
    align-items: center;
    gap: 6px;
    margin: 6px calc(-1 * var(--pad-panel)) 4px;
    padding: 4px var(--pad-panel);
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    scroll-padding-inline: calc(var(--pad-panel) + var(--fade));
  }
  /* The same for WebKit before Safari 18.2 (macOS), which has no scrollbar-width. */
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tabs--fade-start {
    mask-image: linear-gradient(to right, transparent 0, #000 var(--fade), #000 100%);
  }
  .tabs--fade-end {
    mask-image: linear-gradient(to right, #000 0, #000 calc(100% - var(--fade)), transparent 100%);
  }
  .tabs--fade-start.tabs--fade-end {
    mask-image: linear-gradient(to right, transparent 0, #000 var(--fade), #000 calc(100% - var(--fade)), transparent 100%);
  }
  .tabwrap {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  .tabwrap--marker-before::before,
  .tabwrap--marker-after::after {
    content: "";
    position: absolute;
    top: 6px;
    bottom: 6px;
    width: 3px;
    border-radius: 999px;
    background: var(--color-ink);
  }
  .tabwrap--marker-before::before {
    left: -5px;
  }
  .tabwrap--marker-after::after {
    right: -5px;
  }
  .pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: var(--h-md);
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-2);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .pill:has(:global(.ico)) {
    padding-left: 10px;
  }
  .pill:hover {
    background: var(--color-hover);
    color: var(--color-ink);
  }
  .pill--active,
  .pill--active:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .pill:disabled {
    opacity: 0.45;
  }
  /* Drop target while a card is dragged: droppable pills lift slightly; the one under the
     cursor inverts to ink (the monochrome "armed" state). */
  .pill--drop {
    transform: scale(1.04);
  }
  .pill--dropover,
  .pill--dropover:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .pill--dragging {
    opacity: 0.5;
  }
  .pill--add,
  .pill--icon {
    justify-content: center;
    width: var(--h-md);
    padding: 0;
  }
  .pill--add:has(:global(.ico)),
  .pill--icon:has(:global(.ico)) {
    padding: 0;
  }
  .pill--named,
  .pill--named:has(:global(.ico)) {
    width: auto;
    padding: 0 12px 0 10px;
  }
  /* Alt held: the digit sits on the pill's shoulder, over the padding, never over the word. */
  .pill {
    position: relative;
  }
  .pill__digit {
    position: absolute;
    top: -4px;
    right: -3px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font-family: var(--font-mono);
    font-size: var(--text-micro);
    line-height: 1;
    /* Cut out of the pill, so it reads on the active (ink) one too. */
    box-shadow: 0 0 0 2px var(--color-paper);
  }

  .pill-input {
    width: 160px;
    height: var(--h-md);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-secondary);
    outline: none;
  }
  /* Text entry shows its (concentric) ring whenever it has focus. */
  .pill-input:focus {
    outline: var(--focus-ring);
    outline-offset: var(--focus-offset);
  }
  .pill-input::placeholder {
    color: var(--color-ink-3);
  }
  .pill-err {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 500;
    white-space: nowrap;
  }
</style>
