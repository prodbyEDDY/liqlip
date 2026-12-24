<script lang="ts">
  // Settings window (SPEC §4): a classic Windows window — system title bar drawn by Windows,
  // search and sections on the left, grouped settings on the right, every change applied at once.
  // The onboarding (first launch) takes the same window.
  //
  // Navigation: sidebar (↑/↓/Enter), Ctrl+F — search, Ctrl+Tab / Ctrl+Shift+Tab (also
  // Ctrl+PgDn/PgUp), `settings:navigate { section }` (from `settings_open`) and `?section=` in the
  // URL (browser checks; kept in sync with replaceState). `?onboarding=1` forces the onboarding.
  import { isBrowserShortcut } from "$lib/browserKeys";
  import { refuseFileDrop } from "$lib/dropGuard";
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { tick } from "svelte";
  import { applyLanguage, t } from "$lib/i18n/index.svelte";
  import { onSettingsNavigate } from "$lib/ipc/events";
  import { applyThemePref } from "$lib/theme.svelte";
  import { stepIndex } from "./logic";
  import { nav } from "./nav.svelte";
  import { ONBOARDING, resolveTarget, SECTION_KEYS, sectionTitleKey, type Target } from "./sections";
  import { settings } from "./settings.svelte";
  import { dialogs } from "./ui.svelte";
  import DialogHost from "./ui/DialogHost.svelte";
  import Sidebar from "./ui/Sidebar.svelte";
  import SkeletonRows from "./ui/SkeletonRows.svelte";
  import ToastHost from "./ui/ToastHost.svelte";
  import Onboarding from "./onboarding/Onboarding.svelte";
  import General from "./sections/General.svelte";
  import Clipboard from "./sections/Clipboard.svelte";
  import History from "./sections/History.svelte";
  import Snippets from "./sections/Snippets.svelte";
  import Screenshot from "./sections/Screenshot.svelte";
  import Dictation from "./dictation/Dictation.svelte";
  import Hotkeys from "./sections/Hotkeys.svelte";
  import About from "./sections/About.svelte";

  const VIEWS = { general: General, clipboard: Clipboard, history: History, snippets: Snippets, screenshot: Screenshot, dictation: Dictation, hotkeys: Hotkeys, about: About };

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
  let sidebar = $state<Sidebar>();
  $effect(() => {
    void nav.section;
    contentEl?.scrollTo({ top: 0 });
  });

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

  async function reveal(target: Target, alive: () => boolean) {
    await tick();
    let title: HTMLElement | null | undefined;
    for (let i = 0; i < 20 && alive() && !title; i++) {
      await new Promise((r) => setTimeout(r, i === 0 ? 0 : 30));
      title = titled(target.label);
    }
    title ??= alive() ? titled(target.near) : null;
    if (!alive()) return;
    nav.spot = null;
    const box = title?.closest<HTMLElement>(".row, .group");
    if (!box) return;
    box.scrollIntoView({ block: box.classList.contains("row") ? "center" : "start" });
    box.querySelector<HTMLElement>("button:not(:disabled):not([tabindex='-1']), input:not(:disabled)")?.focus({ preventScroll: true });
    box.dataset.spot = "";
    setTimeout(() => delete box.dataset.spot, 1200);
  }

  function onKeydown(e: KeyboardEvent) {
    // WebView2 browser accelerators (F5 / Ctrl+R reload the window and lose an unsaved edit,
    // Ctrl+P prints, Ctrl+F opens a find bar…) — everywhere, onboarding and dialogs included
    // (W4, FIX-15). The hotkey recorder sees keys first (capture phase) and stops them.
    const blocked = onboarding || !!dialogs.current || !!document.querySelector("dialog[open]");
    if (isBrowserShortcut(e, { find: true })) {
      e.preventDefault();
      if (!blocked && e.code === "KeyF" && e.ctrlKey) sidebar?.focusSearch();
      return;
    }
    if (blocked) return;
    const next = e.ctrlKey && (e.code === "Tab" || e.code === "PageDown" || e.code === "PageUp");
    if (!next || e.altKey || e.metaKey) return;
    e.preventDefault();
    const back = e.code === "PageUp" || (e.code === "Tab" && e.shiftKey);
    nav.go({ section: SECTION_KEYS[stepIndex(SECTION_KEYS.indexOf(nav.section), back ? -1 : 1, SECTION_KEYS.length)] });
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
      <div class="content__inner">
        <h1 class="title" id="section-title">{t(sectionTitleKey(nav.section))}</h1>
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
  /* Names of the sections stay at every width: eight bare icons would have to be learned. */
  .settings {
    display: grid;
    grid-template-columns: 228px minmax(0, 1fr);
    height: 100%;
    background: var(--color-ground);
  }
  .sidebar {
    padding: 20px 8px 16px 16px;
    overflow-y: auto;
  }
  .content {
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  /* Content is capped (it never stretches across a wide window) and sits next to the
     sidebar, not floating in the middle of a 1200 px window. */
  .content__inner {
    max-width: 736px;
    padding: 24px 20px 56px 16px;
  }
  .title {
    margin: 0 0 16px;
    padding: 0 4px;
    color: var(--color-ink);
    font-size: var(--text-section);
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: var(--text-section--line-height);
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
    scroll-margin-top: 16px;
  }
  /* "Here it is": the wash of a found row fades away on its own. */
  .content :global(.row),
  .content :global(.group > .group__head) {
    transition: background-color var(--dur-modal) ease;
  }
  .content :global(.row[data-spot]),
  .content :global(.group[data-spot] > .group__head) {
    border-radius: var(--r-tile-in);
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
      padding: 16px 4px 12px 12px;
    }
    .content__inner {
      padding: 20px 16px 48px 12px;
    }
  }
</style>
