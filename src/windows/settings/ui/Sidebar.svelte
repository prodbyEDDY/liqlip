<script lang="ts">
  // The floating sidebar: the mark, search (Ctrl+F) over the list of pages or over the places it
  // found, the developer's channel. Pages: one tab stop with roving focus — ↑/↓ move, Home/End
  // jump, Enter/Space open; the ink capsule under the open one flows to the next. Results: ↑/↓ from
  // the field, Enter goes there, Esc clears.
  import { untrack } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import SearchField from "$lib/components/SearchField.svelte";
  import { scrollFade } from "$lib/scrollFade";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { en } from "$lib/i18n/en";
  import { stepIndex } from "../logic";
  import { nav } from "../nav.svelte";
  import { searchPlaces, type Place } from "../search";
  import { parentOf, SECTIONS, sectionTitleKey, type SectionKey } from "../sections";
  import BrandMark from "./BrandMark.svelte";
  import ChannelCard from "./ChannelCard.svelte";

  /** Pages of another page are its tabs, not lines of the list. */
  const ITEMS = SECTIONS.filter((s) => !s.parent);
  const KEYS = ITEMS.map((s) => s.key);

  const descOf = (key: TranslationKey) => (`${key}.desc` in en ? t(`${key}.desc` as TranslationKey) : "");

  const searching = $derived(nav.query.trim() !== "");
  const found = $derived(searchPlaces(nav.query, t, descOf));
  let at = $state(0);
  let root = $state<HTMLElement>();
  const uid = $props.id();

  /** "Dictation · Models", "History · Erase". */
  const where = (p: Place) => {
    const parent = parentOf(p.section);
    const page = p.label === sectionTitleKey(p.section) ? "" : t(sectionTitleKey(p.section));
    return [parent ? t(sectionTitleKey(parent)) : "", page, p.group ? t(p.group) : ""].filter(Boolean).join(" · ");
  };

  export function focusSearch() {
    const input = root?.querySelector("input");
    input?.focus();
    input?.select();
  }

  function open(p: Place) {
    nav.query = "";
    nav.go(p);
  }

  function onSearchKey(e: KeyboardEvent) {
    if (!searching) return;
    if (e.key === "Escape") {
      e.preventDefault();
      nav.query = "";
    } else if (e.key === "Enter" && found[at]) {
      e.preventDefault();
      open(found[at]);
    } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && found.length > 0) {
      e.preventDefault();
      at = stepIndex(at, e.key === "ArrowDown" ? 1 : -1, found.length);
      root?.querySelector(`#${CSS.escape(`${uid}-${at}`)}`)?.scrollIntoView({ block: "nearest" });
    }
  }

  // ── sections: roving focus ──
  let focusKey = $state<SectionKey | null>(null);
  const current = $derived(parentOf(nav.section) ?? nav.section);
  const tabKey = $derived(focusKey ?? current);

  // ── the capsule under the open page ── Its front edge leaves first and the other one catches up.
  let list = $state<HTMLElement>();
  let mark = $state<{ top: number; bottom: number } | null>(null);
  let down = $state(true);
  $effect(() => {
    const el = list?.querySelectorAll<HTMLElement>("button")[KEYS.indexOf(current)];
    if (!list || !el) return void (mark = null);
    const top = el.offsetTop;
    const was = untrack(() => mark);
    down = top >= (was?.top ?? 0);
    mark = { top, bottom: list.offsetHeight - top - el.offsetHeight };
    el.scrollIntoView({ block: "nearest" });
  });

  function onNavKey(e: KeyboardEvent) {
    const i = KEYS.indexOf(tabKey);
    const n = KEYS.length;
    const next = e.key === "ArrowDown" ? stepIndex(i, 1, n) : e.key === "ArrowUp" ? stepIndex(i, -1, n) : e.key === "Home" ? 0 : e.key === "End" ? n - 1 : -1;
    if (next < 0) return;
    e.preventDefault();
    focusKey = KEYS[next];
    (e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button")[next]?.focus();
  }
</script>

<div class="side" bind:this={root}>
  <div class="brand" data-tauri-drag-region="deep"><BrandMark size={24} /><b>Liqlip</b></div>
  <!-- svelte-ignore a11y_no_static_element_interactions (keys of the field inside) -->
  <div class="search" onkeydown={onSearchKey}>
    <SearchField bind:value={nav.query} placeholder={t("settings.search")} onInput={() => (at = 0)} />
  </div>

  {#if searching}
    <ul class="found" use:scrollFade aria-label={t("settings.search.results")}>
      {#each found as p, i (p.label)}
        <li>
          <button type="button" id="{uid}-{i}" class="hit" class:hit--at={i === at} aria-current={i === at ? "true" : undefined} onclick={() => open(p)}>
            <span class="hit__name">{t(p.label)}</span>
            {#if where(p)}<span class="hit__where">{where(p)}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
    <p class="none" class:none--off={found.length > 0} role="status">{found.length > 0 ? "" : t("settings.search.none")}</p>
  {:else}
    <nav use:scrollFade aria-label={t("settings.nav.label")}>
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow keys only move focus between its buttons) -->
      <ul class="items" bind:this={list} onkeydown={onNavKey}>
        {#if mark}<li class="mark" class:mark--up={!down} style:top="{mark.top}px" style:bottom="{mark.bottom}px" role="presentation"></li>{/if}
        {#each ITEMS as s (s.key)}
          <li>
            <button
              type="button"
              class="item"
              class:item--sel={s.key === current}
              tabindex={s.key === tabKey ? 0 : -1}
              aria-current={s.key === current ? "page" : undefined}
              onfocus={() => (focusKey = s.key)}
              onblur={() => (focusKey = null)}
              onclick={() => nav.go({ section: s.key })}
            >
              <span class="item__icon"><Ico name={s.icon} size={17} /></span>
              <span class="item__label">{t(sectionTitleKey(s.key))}</span>
            </button>
          </li>
        {/each}
      </ul>
    </nav>
  {/if}
  <ChannelCard />
</div>

<style>
  .side {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: 10px;
    border-radius: var(--r-side);
    corner-shape: squircle;
    background: var(--color-tile);
    box-shadow: var(--shadow-float);
  }
  .brand {
    display: flex;
    flex: none;
    align-items: center;
    gap: 9px;
    height: 38px;
    padding: 0 8px;
    font-size: 17px;
    letter-spacing: -0.02em;
  }
  .brand b {
    font-weight: 650;
  }
  /* The lights of the Mac window stand at the beginning of the line (tauri.conf, lib.rs). */
  :global([data-os="mac"]) .brand {
    padding-left: 72px;
  }
  .search {
    flex: none;
    margin: 4px 0 8px;
  }
  /* The field stays, what is under it scrolls. The room around keeps focus rings whole. */
  nav,
  .found {
    flex: 1;
    min-height: 0;
    margin: 0 -4px 8px;
    padding: 0 4px;
    scroll-padding: 24px;
    overflow-y: auto;
  }
  /* Not scrollbar-width: it turns these rules off, and a Mac then draws its own (app.css). */
  nav::-webkit-scrollbar,
  .found::-webkit-scrollbar {
    display: none;
  }
  .items,
  .found {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 1px;
    list-style: none;
  }
  .items {
    margin: 0;
    padding: 0;
  }
  .item,
  .hit {
    --press: 1; /* a wide row answers with its fill */
    display: flex;
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-row);
    text-align: left;
    transition: var(--tr-control);
  }
  .item {
    position: relative;
    align-items: center;
    gap: 10px;
    height: 38px;
    padding: 0 12px 0 5px;
    border-radius: 999px;
  }
  .item__icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: var(--color-track);
    transition: background-color var(--dur-press) ease;
  }
  .item:hover:not(.item--sel) .item__icon {
    background: var(--color-selected);
  }
  .item:focus-visible {
    outline-offset: -2px;
  }
  .item--sel {
    color: var(--color-paper);
    font-weight: 600;
  }
  .item--sel:focus-visible {
    outline-color: var(--color-paper);
    outline-offset: -4px;
  }
  .item--sel .item__icon {
    background: color-mix(in srgb, var(--color-paper) 16%, transparent);
  }
  .item__label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mark {
    position: absolute;
    right: 0;
    left: 0;
    border-radius: 999px;
    background: var(--color-ink);
    transition:
      top var(--dur-flow) var(--ease-out),
      bottom var(--dur-lead) var(--ease-out);
  }
  .mark--up {
    transition-duration: var(--dur-lead), var(--dur-flow);
  }
  .hit {
    flex-direction: column;
    padding: 7px 14px 8px;
    border-radius: calc(var(--r-side) - 10px);
    corner-shape: squircle;
    font-weight: 500;
    line-height: 1.35;
  }
  .hit:hover {
    background: var(--color-track);
  }
  .hit--at,
  .hit--at:hover {
    background: var(--color-selected);
  }
  .hit__where {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 400;
  }
  .none {
    flex: 1000;
    margin: 0;
    padding: 0 14px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  .none--off {
    display: none;
  }
</style>
