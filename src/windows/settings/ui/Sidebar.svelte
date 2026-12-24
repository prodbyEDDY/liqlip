<script lang="ts">
  // The left column: search (Ctrl+F) over a list of sections, or over the places it found.
  // Sections: one tab stop with roving focus — ↑/↓ move, Home/End jump, Enter/Space open; captioned
  // clusters; a page that belongs to another stands under it, always visible. Results: ↑/↓ from the field, Enter goes there, Esc clears.
  import Ico from "$lib/components/Ico.svelte";
  import SearchField from "$lib/components/SearchField.svelte";
  import { scrollFade } from "$lib/scrollFade";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { en } from "$lib/i18n/en";
  import { stepIndex } from "../logic";
  import { nav } from "../nav.svelte";
  import { searchPlaces, type Place } from "../search";
  import { parentOf, SECTION_CLUSTERS, SECTION_KEYS, sectionTitleKey, type SectionKey } from "../sections";

  const descOf = (key: TranslationKey) => (`${key}.desc` in en ? t(`${key}.desc` as TranslationKey) : "");

  let query = $state("");
  const searching = $derived(query.trim() !== "");
  const found = $derived(searchPlaces(query, t, descOf));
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
    query = "";
    nav.go(p);
  }

  function onSearchKey(e: KeyboardEvent) {
    if (!searching) return;
    if (e.key === "Escape") {
      e.preventDefault();
      query = "";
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
  const tabKey = $derived(focusKey ?? nav.section);
  function onNavKey(e: KeyboardEvent) {
    const i = SECTION_KEYS.indexOf(tabKey);
    const n = SECTION_KEYS.length;
    const next = e.key === "ArrowDown" ? stepIndex(i, 1, n) : e.key === "ArrowUp" ? stepIndex(i, -1, n) : e.key === "Home" ? 0 : e.key === "End" ? n - 1 : -1;
    if (next < 0) return;
    e.preventDefault();
    focusKey = SECTION_KEYS[next];
    (e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button")[next]?.focus();
  }
</script>

<div class="side" bind:this={root}>
  <!-- svelte-ignore a11y_no_static_element_interactions (keys of the field inside) -->
  <div class="side__search" onkeydown={onSearchKey}>
    <SearchField bind:value={query} placeholder={t("settings.search")} onInput={() => (at = 0)} />
  </div>

  {#if searching}
    {#if found.length > 0}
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
    {/if}
    <p class="none" class:none--off={found.length > 0} role="status">{found.length > 0 ? "" : t("settings.search.none")}</p>
  {:else}
    <nav use:scrollFade aria-label={t("settings.nav.label")}>
      <!-- svelte-ignore a11y_no_static_element_interactions (arrow keys only move focus between its buttons) -->
      <div class="clusters" onkeydown={onNavKey}>
        {#each SECTION_CLUSTERS as cluster, c (c)}
          <div class="cluster">
            {#if cluster.title}<h2 class="caption" id="{uid}-c{c}">{t(cluster.title)}</h2>{/if}
            <ul class="items" aria-labelledby={cluster.title ? `${uid}-c${c}` : undefined}>
              {#each cluster.items as s (s.key)}
                {@const sel = s.key === nav.section}
                <li>
                  <button
                    type="button"
                    class="item"
                    class:item--sel={sel}
                    class:item--sub={!!s.parent}
                    tabindex={s.key === tabKey ? 0 : -1}
                    aria-current={sel ? "page" : undefined}
                    onfocus={() => (focusKey = s.key)}
                    onblur={() => (focusKey = null)}
                    onclick={() => nav.go({ section: s.key })}
                  >
                    {#if s.icon}<Ico name={s.icon} size={16} />{/if}
                    <span class="item__label">{t(sectionTitleKey(s.key))}</span>
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      </div>
    </nav>
  {/if}
</div>

<style>
  .side {
    display: flex;
    flex-direction: column;
    gap: 16px;
    height: 100%;
  }
  .side__search {
    flex: 0 0 auto;
  }
  /* The field stays, what is under it scrolls. The room around keeps focus rings whole. */
  nav,
  .found {
    min-height: 0;
    margin: -4px -4px 0;
    padding: 4px 4px 16px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  /* The same for WebKit before Safari 18.2 (macOS), which has no scrollbar-width. */
  nav::-webkit-scrollbar,
  .found::-webkit-scrollbar {
    display: none;
  }
  .clusters {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .caption {
    margin: 0 0 4px;
    padding: 0 12px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 500;
    line-height: var(--text-secondary--line-height);
  }
  .items,
  .found {
    display: flex;
    flex-direction: column;
    gap: 1px;
    list-style: none;
  }
  .items {
    margin: 0;
    padding: 0;
  }
  /* The column recedes once you are where you wanted to be: the chosen section is a flat surface
     without a shadow, the text of the others is quiet (Linear, "Don't compete for attention you
     haven't earned"). */
  .item,
  .hit {
    --press: 1; /* a wide row answers with its fill */
    display: flex;
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--color-ink-2);
    font: inherit;
    font-size: var(--text-row);
    text-align: left;
    transition: var(--tr-control);
  }
  .item {
    align-items: center;
    gap: 9px;
    height: 30px;
    padding: 0 10px 0 12px;
    border-radius: 999px;
    font-weight: 500;
  }
  /* A step in from the name of its parent: 12 + icon 16 + gap 9 + 10. */
  .item--sub {
    padding-left: 47px;
  }
  .item :global(.ico) {
    color: var(--color-ink-3);
  }
  .item--sel :global(.ico) {
    color: var(--color-ink);
  }
  .item:hover,
  .hit:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .item:active,
  .hit:active {
    background: var(--color-hover);
  }
  .item--sel,
  .item--sel:hover,
  .item--sel:active {
    background: var(--color-raised);
    color: var(--color-ink);
    font-weight: 600;
  }
  .item__label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hit {
    flex-direction: column;
    padding: 7px 12px 8px;
    border-radius: var(--radius-md);
    corner-shape: squircle;
    color: var(--color-ink);
    font-weight: 500;
    line-height: 1.35;
  }
  .hit--at,
  .hit--at:hover {
    background: var(--color-raised);
  }
  .hit__where {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 400;
  }
  .none {
    margin: 0;
    padding: 0 12px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  .none--off {
    display: none;
  }
</style>
