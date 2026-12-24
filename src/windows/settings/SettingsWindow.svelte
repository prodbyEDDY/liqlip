<script lang="ts">
  // Settings window (SPEC §4): a classic Windows window — system title bar drawn by Windows,
  // search and sections on the left, grouped settings on the right, every change applied at once.
  // The onboarding (first launch) takes the same window.
  //
  // Navigation: sidebar (↑/↓/Enter), Ctrl+F — search, Ctrl+Tab / Ctrl+Shift+Tab (also
  // Ctrl+PgDn/PgUp), Alt+← back from a link between pages, `settings:navigate { section }` (from `settings_open`) and `?section=` in the
  // URL (browser checks; kept in sync with replaceState). `?onboarding=1` forces the onboarding.
  import { isBrowserShortcut } from "$lib/browserKeys";
  import { refuseFileDrop } from "$lib/dropGuard";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { tick } from "svelte";
  import { applyLanguage, t } from "$lib/i18n/index.svelte";
  import { onSettingsNavigate } from "$lib/ipc/events";
  import { applyThemePref } from "$lib/theme.svelte";
  import { stepIndex } from "./logic";
  import { nav } from "./nav.svelte";
  import { LEADS, ONBOARDING, resolveTarget, SECTION_KEYS, sectionTitleKey, type Target } from "./sections";
  import { settings } from "./settings.svelte";
  import { dialogs } from "./ui.svelte";
  import DialogHost from "./ui/DialogHost.svelte";
  import Sidebar from "./ui/Sidebar.svelte";
  import SkeletonRows from "./ui/SkeletonRows.svelte";
  import ToastHost from "./ui/ToastHost.svelte";
  import Onboarding from "./onboarding/Onboarding.svelte";
  import General from "./sections/General.svelte";
  import Window from "./sections/Window.svelte";
  import History from "./sections/History.svelte";
  import Privacy from "./sections/Privacy.svelte";
  import Folders from "./sections/Folders.svelte";
  import Snippets from "./sections/Snippets.svelte";
  import Screenshot from "./sections/Screenshot.svelte";
  import Dictation from "./dictation/Dictation.svelte";
  import Models from "./dictation/Models.svelte";
  import TextRules from "./dictation/TextRules.svelte";
  import Claude from "./dictation/Claude.svelte";
  import Transcribe from "./transcribe/Transcribe.svelte";
  import Hotkeys from "./sections/Hotkeys.svelte";
  import About from "./sections/About.svelte";

  const VIEWS = {
    general: General,
    hotkeys: Hotkeys,
    window: Window,
    history: History,
    privacy: Privacy,
    folders: Folders,
    snippets: Snippets,
    screenshot: Screenshot,
    dictation: Dictation,
    models: Models,
    rules: TextRules,
    claude: Claude,
    transcribe: Transcribe,
    about: About,
  };

  settings.start();

  const params = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
  nav.go(resolveTarget(params.get("section")) ?? { section: "general" });
  let forceOnboarding = $state(params.get("onboarding") === "1" || params.get("section") === ONBOARDING);
  let onboardingClosed = $state(false);

  const onboarding = $derived(
    settings.status === "ready" && !onboardingClosed && (forceOnboarding || settings.value?.general.onboardingDone === false),
  );
  const View = $derived(VIEWS[nav.section]);

  // Optimistic theme/language: the window repaints on the edit, and rolls back with it.
  $effect(() => {
    const g = settings.value?.general;
    if (!g) return;
    applyThemePref(g.theme);
    applyLanguage(g.language);
  });

  $effect(() => {
    const off = onSettingsNavigate(({ section: raw }) => {
      if (raw === ONBOARDING) {
        forceOnboarding = true;
        onboardingClosed = false;
        return;
      }
      const target = resolveTarget(raw);
      if (target) {
        nav.go(target);
        onboardingClosed = true;
      }
    });
    return () => void off.then((f) => f());
  });

  // Keep ?section= in the URL (reload keeps the section in a browser).
  $effect(() => {
    if (typeof history === "undefined") return;
    const url = new URL(location.href);
    if (url.searchParams.get("section") === nav.section) return;
    url.searchParams.set("section", nav.section);
    history.replaceState(history.state, "", url);
  });

  let contentEl = $state<HTMLElement>();
  let titleEl = $state<HTMLElement>();
  let sidebar = $state<Sidebar>();
  $effect(() => {
    void nav.section;
    const top = nav.restore;
    nav.restore = 0;
    contentEl?.scrollTo({ top });
    // Lists above the place may still be loading after a "back".
    if (top > 0) void tick().then(() => contentEl?.scrollTo({ top }));
  });

  /** The page changed under the focus: give it to the title, so Tab goes on from the top. */
  async function focusTitle() {
    await tick();
    titleEl?.focus({ preventScroll: true });
  }
  async function back() {
    nav.back();
    await focusTitle();
  }

  // ── a jump to a row ── Lists load after their section is shown, so the row is looked for over a
  // few frames; then it is centred, washed for a moment, and its control gets the focus.
  $effect(() => {
    const target = nav.spot;
    if (!target || settings.status !== "ready" || onboarding || !contentEl) return;
    let alive = true;
    void reveal(target, () => alive);
    return () => (alive = false);
  });

  const titled = (key: Target["label"]) =>
    key && [...(contentEl?.querySelectorAll<HTMLElement>(".row__label, .group__title") ?? [])].find((el) => el.textContent?.trim() === t(key));

  /** What a found row is operated with. Never "remove" or "reset": Enter must not undo a setting
   *  the person only came to see. */
  const controlOf = (row: HTMLElement) =>
    row.matches("button") ? row : row.querySelector<HTMLElement>("button:not(:disabled, [tabindex='-1'], [data-aside]), input:not(:disabled)");

  async function reveal(target: Target, alive: () => boolean) {
    if (target.label === sectionTitleKey(target.section)) {
      nav.spot = null;
      return void focusTitle(); // a page found by its name
    }
    await tick();
    let title: HTMLElement | null | undefined;
    for (let i = 0; i < 20 && alive() && !title; i++) {
      await new Promise((r) => setTimeout(r, i === 0 ? 0 : 30));
      title = titled(target.label);
    }
    title ??= alive() ? titled(target.near) : null;
    if (!alive()) return;
    const box = title?.closest<HTMLElement>(".row, .group");
    // The row depends on something that is not there yet (no model, a list that failed): the page
    // itself is the answer, and the keyboard is on it.
    if (!box) {
      nav.spot = null;
      return void focusTitle();
    }
    const isRow = box.classList.contains("row");
    box.scrollIntoView({ block: isRow ? "center" : "start" });
    box.dataset.spot = "";
    setTimeout(() => delete box.dataset.spot, 1200);
    // The control of a row may still be loading. A group, or a row that stays without one, takes
    // the focus itself: Tab goes on from there.
    const before = document.activeElement;
    let control = isRow ? controlOf(box) : null;
    for (let i = 0; i < 20 && isRow && !control && alive(); i++) {
      await new Promise((r) => setTimeout(r, 30));
      control = controlOf(box);
    }
    if (!alive()) return;
    if (document.activeElement !== before && document.activeElement !== document.body) {
      nav.spot = null; // the person is already somewhere else
      return;
    }
    if (!control) title!.tabIndex = -1;
    (control ?? title!).focus({ preventScroll: true });
    nav.spot = null;
  }

  function onKeydown(e: KeyboardEvent) {
    // WebView2 browser accelerators (F5 / Ctrl+R reload the window and lose an unsaved edit,
    // Ctrl+P prints, Ctrl+F opens a find bar…) — everywhere, onboarding and dialogs included
    // (W4, FIX-15). The hotkey recorder sees keys first (capture phase) and stops them.
    const blocked = onboarding || !!dialogs.current || !!document.querySelector("dialog[open]");
    if (isBrowserShortcut(e, { find: true })) {
      e.preventDefault();
      if (!blocked && nav.from && e.altKey && e.code === "ArrowLeft") void back();
      if (!blocked && e.code === "KeyF" && e.ctrlKey) sidebar?.focusSearch();
      return;
    }
    if (blocked) return;
    const next = e.ctrlKey && (e.code === "Tab" || e.code === "PageDown" || e.code === "PageUp");
    if (!next || e.altKey || e.metaKey) return;
    e.preventDefault();
    const prev = e.code === "PageUp" || (e.code === "Tab" && e.shiftKey);
    nav.go({ section: SECTION_KEYS[stepIndex(SECTION_KEYS.indexOf(nav.section), prev ? -1 : 1, SECTION_KEYS.length)] });
    void focusTitle();
  }

  function finishOnboarding() {
    onboardingClosed = true;
    forceOnboarding = false;
    nav.go({ section: "general" });
  }
</script>

<!-- A file from Explorer: refused (W8-A) — the reorder of folders / snippets is left alone. -->
<svelte:window onkeydown={onKeydown} ondragenter={refuseFileDrop} ondragover={refuseFileDrop} ondrop={refuseFileDrop} />

{#if onboarding}
  <Onboarding onFinish={finishOnboarding} />
{:else}
  <div class="settings">
    <aside class="sidebar"><Sidebar bind:this={sidebar} /></aside>
    <main class="content" bind:this={contentEl} aria-labelledby="section-title">
      <div class="content__inner" class:content__inner--wide={nav.section === "snippets"}>
        <header class="head">
          {#if nav.from}
            {@const to = t("settings.nav.back", { page: t(sectionTitleKey(nav.from.section)) })}
            <button type="button" class="back" aria-label={to} title={to} onclick={back}><Ico name="chevronLeft" size={16} /></button>
          {/if}
          <h1 class="title" id="section-title" tabindex="-1" bind:this={titleEl}>{t(sectionTitleKey(nav.section))}</h1>
          {#if nav.tools}<div class="head__tools">{@render nav.tools()}</div>{/if}
        </header>
        {#if LEADS[nav.section]}<p class="lead">{t(LEADS[nav.section]!)}</p>{/if}
        {#if settings.status === "loading"}
          <SkeletonRows rows={3} />
          <SkeletonRows rows={2} />
        {:else if settings.status === "error"}
          <div class="failed">
            <EmptyState icon="warning" title={t("settings.load.error")} desc={t("settings.load.errorDesc")}>
              <Button variant="primary" icon="refresh" onclick={() => settings.load()}>{t("common.retry")}</Button>
            </EmptyState>
          </div>
        {:else}
          {#key nav.section}
            <div class="section"><View /></div>
          {/key}
        {/if}
      </div>
    </main>
  </div>
{/if}

<ToastHost />
<DialogHost />

<style>
  :global(#app) {
    height: 100%;
  }
  /* Surfaces come straight from the tokens (app.css): the window ground, white / lifted tiles
     on it, raised dialogs. The old per-window aliases are gone — every layer differs from its
     parent in both themes because control fills are ink washes. */
  :global(body) {
    background: var(--color-ground);
  }
  /* Names of the sections stay at every width: bare icons would have to be learned. */
  .settings {
    display: grid;
    grid-template-columns: 232px minmax(0, 1fr);
    height: 100%;
    background: var(--color-ground);
  }
  .sidebar {
    min-height: 0;
    padding: 20px 8px 0 16px;
  }
  .content {
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  /* One column of the same width on every page, in the middle of what is left of the window. The
     two panes of the snippets may take more. */
  .content__inner {
    max-width: 720px;
    margin: 0 auto;
    padding: 12px 12px 64px 24px;
  }
  .content__inner--wide {
    max-width: 1000px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 4px;
    position: sticky;
    z-index: 2;
    top: 0;
    min-height: 60px;
    margin: 0 -8px 12px;
    padding: 12px 24px 8px; /* the texts of the rows stand on the same line: tile 4 + row 12 */
    background: var(--color-ground);
  }
  /* What scrolls under the title fades out instead of being cut. */
  .head::after {
    position: absolute;
    top: 100%;
    right: 0;
    left: 0;
    height: 12px;
    background: linear-gradient(var(--color-ground), transparent);
    content: "";
    pointer-events: none;
  }
  .title {
    flex: 1 1 auto;
    min-width: 0;
    margin: 0;
    color: var(--color-ink);
    font-size: var(--text-title);
    font-weight: 650;
    letter-spacing: -0.02em;
    line-height: var(--text-title--line-height);
  }
  .title:focus,
  .content :global([tabindex="-1"]:is(.row__label, .group__title):focus) {
    outline: none; /* it only holds the place of the keyboard; it does nothing */
  }
  .back {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: var(--h-md);
    height: var(--h-md);
    margin-left: -12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    transition: var(--tr-control);
  }
  .back:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .back:active {
    background: var(--color-hover);
  }
  .lead {
    max-width: 64ch;
    margin: -8px 16px 20px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.55;
    text-wrap: pretty;
  }
  .section {
    transition: opacity var(--dur-pop) var(--ease-out);
  }
  @starting-style {
    .section {
      opacity: 0;
    }
  }
  .content :global(.group) {
    scroll-margin-top: 72px; /* clear of the title */
  }
  /* "Here it is": the wash of a found row fades away on its own. */
  .content :global(.row),
  .content :global(.group > .group__body) {
    transition: background-color var(--dur-modal) ease;
  }
  .content :global(.row[data-spot]),
  .content :global(.group[data-spot] > .group__body) {
    background-color: var(--color-hover);
  }
  .failed {
    padding: 16px 0;
    border-radius: var(--r-tile);
    corner-shape: squircle;
    background: var(--color-tile);
  }
  @media (max-width: 859px) {
    .settings {
      grid-template-columns: 222px minmax(0, 1fr);
    }
    .sidebar {
      padding: 16px 4px 0 12px;
    }
    .content__inner {
      padding: 4px 4px 48px 12px;
    }
  }
</style>
