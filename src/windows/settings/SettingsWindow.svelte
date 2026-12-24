<script lang="ts">
  // Settings window (SPEC §4): a classic Windows window — system title bar drawn by Windows,
  // sections on the left, grouped settings on the right, every change applied at once.
  // The onboarding (first launch) takes the same window, in place of the sidebar.
  //
  // Navigation: sidebar (↑/↓/Enter), Ctrl+Tab / Ctrl+Shift+Tab (also Ctrl+PgDn/PgUp),
  // `settings:navigate { section }` (from `settings_open`) and `?section=` in the URL
  // (browser checks; kept in sync with replaceState). `?onboarding=1` forces the onboarding.
  import { isBrowserShortcut } from "$lib/browserKeys";
  import { refuseFileDrop } from "$lib/dropGuard";
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { tick, type Component } from "svelte";
  import { applyLanguage, t } from "$lib/i18n/index.svelte";
  import { onSettingsNavigate } from "$lib/ipc/events";
  import { applyThemePref } from "$lib/theme.svelte";
  import { resolveSection, stepIndex } from "./logic";
  import { ONBOARDING, SECTION_KEYS, SECTIONS, sectionDescKey, sectionTitleKey, type SectionKey } from "./sections";
  import { settings } from "./settings.svelte";
  import { dialogs } from "./ui.svelte";
  import DialogHost from "./ui/DialogHost.svelte";
  import SidebarNav, { type NavItem } from "./ui/SidebarNav.svelte";
  import SkeletonRows from "./ui/SkeletonRows.svelte";
  import ToastHost from "./ui/ToastHost.svelte";

  // Lazy section loaders: only the active section (or onboarding) is parsed on open.
  type AnyComponent = Component<Record<string, unknown>>;
  const SECTION_LOADERS: Record<SectionKey, () => Promise<{ default: AnyComponent }>> = {
    general: () => import("./sections/General.svelte") as Promise<{ default: AnyComponent }>,
    picker: () => import("./sections/Picker.svelte") as Promise<{ default: AnyComponent }>,
    hotkeys: () => import("./sections/Hotkeys.svelte") as Promise<{ default: AnyComponent }>,
    storage: () => import("./sections/Storage.svelte") as Promise<{ default: AnyComponent }>,
    privacy: () => import("./sections/Privacy.svelte") as Promise<{ default: AnyComponent }>,
    snippets: () => import("./sections/Snippets.svelte") as Promise<{ default: AnyComponent }>,
    screenshot: () => import("./sections/Screenshot.svelte") as Promise<{ default: AnyComponent }>,
    dictation: () => import("./dictation/Dictation.svelte") as Promise<{ default: AnyComponent }>,
    ocr: () => import("./sections/Ocr.svelte") as Promise<{ default: AnyComponent }>,
    import: () => import("./sections/Import.svelte") as Promise<{ default: AnyComponent }>,
    about: () => import("./sections/About.svelte") as Promise<{ default: AnyComponent }>,
  };
  const sectionCache = new Map<SectionKey, AnyComponent>();
  let loadedSection = $state.raw<{ key: SectionKey; Comp: AnyComponent } | null>(null);
  let OnboardingComp = $state.raw<AnyComponent | null>(null);

  async function ensureSection(key: SectionKey): Promise<AnyComponent> {
    const hit = sectionCache.get(key);
    if (hit) {
      if (loadedSection?.key !== key) loadedSection = { key, Comp: hit };
      return hit;
    }
    const Comp = (await SECTION_LOADERS[key]()).default;
    sectionCache.set(key, Comp);
    if (section === key) loadedSection = { key, Comp };
    return Comp;
  }

  async function ensureOnboarding(): Promise<void> {
    if (OnboardingComp) return;
    OnboardingComp = (await import("./onboarding/Onboarding.svelte")).default as AnyComponent;
  }

  settings.start();

  const params = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
  let section = $state<SectionKey>(resolveSection(params.get("section"), SECTION_KEYS) ?? "general");
  let forceOnboarding = $state(params.get("onboarding") === "1" || params.get("section") === ONBOARDING);
  let onboardingClosed = $state(false);

  const onboarding = $derived(
    settings.status === "ready" && !onboardingClosed && (forceOnboarding || settings.value?.general.onboardingDone === false),
  );

  // Start loading the active chunk immediately (before settings_get even finishes when not onboarding).
  $effect(() => {
    if (onboarding) void ensureOnboarding();
    else void ensureSection(section);
  });

  const items = $derived<NavItem[]>(
    SECTIONS.map((s) => ({ key: s.key, icon: s.icon, label: t(sectionTitleKey(s.key)) })),
  );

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
      const s = resolveSection(raw, SECTION_KEYS);
      if (s) {
        section = s;
        onboardingClosed = true;
      }
    });
    return () => void off.then((f) => f());
  });

  // Keep ?section= in the URL (reload keeps the section in a browser).
  $effect(() => {
    if (typeof history === "undefined") return;
    const url = new URL(location.href);
    if (url.searchParams.get("section") === section) return;
    url.searchParams.set("section", section);
    history.replaceState(history.state, "", url);
  });

  let contentEl = $state<HTMLElement>();
  $effect(() => {
    void section;
    contentEl?.scrollTo({ top: 0 });
  });

  let compact = $state(false);
  $effect(() => {
    const mq = matchMedia("(max-width: 859px)");
    const sync = () => (compact = mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  });

  function onKeydown(e: KeyboardEvent) {
    // WebView2 browser accelerators (F5 / Ctrl+R reload the window and lose an unsaved edit,
    // Ctrl+P prints, Ctrl+F opens a find bar…) — everywhere, onboarding and dialogs included
    // (W4, FIX-15). The hotkey recorder sees keys first (capture phase) and stops them.
    if (isBrowserShortcut(e, { find: true })) {
      e.preventDefault();
      return;
    }
    if (onboarding || dialogs.current || document.querySelector("dialog[open]")) return;
    const next = (e.ctrlKey && e.code === "Tab") || (e.ctrlKey && (e.code === "PageDown" || e.code === "PageUp"));
    if (!next || e.altKey || e.metaKey) return;
    e.preventDefault();
    const back = e.code === "PageUp" || (e.code === "Tab" && e.shiftKey);
    const i = SECTION_KEYS.indexOf(section);
    section = SECTION_KEYS[stepIndex(i, back ? -1 : 1, SECTION_KEYS.length)];
  }

  /** Open a section and, optionally, bring one of its shortcuts into view — and start
   *  recording it (`record`: "Assign another shortcut" of the Snipping Tool warning, W6-F). */
  async function goTo(next: SectionKey, hotkey?: string, record = false) {
    section = next;
    await ensureSection(next);
    if (!hotkey) return;
    // After the new section mounted and the "scroll to top on section change" effect ran.
    await tick();
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    const el = contentEl?.querySelector<HTMLButtonElement>(`[data-hotkey="${CSS.escape(hotkey)}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "center" });
    el.focus();
    if (record) el.click();
  }

  function finishOnboarding(next: SectionKey = "general") {
    onboardingClosed = true;
    forceOnboarding = false;
    section = next;
  }
</script>

<!-- A file from Explorer: refused (W8-A) — the reorder of folders / snippets is left alone. -->
<svelte:window onkeydown={onKeydown} ondragenter={refuseFileDrop} ondragover={refuseFileDrop} ondrop={refuseFileDrop} />

{#if onboarding}
  {#if OnboardingComp}
    <OnboardingComp onFinish={finishOnboarding} />
  {/if}
{:else}
  <div class="settings" class:settings--compact={compact}>
    <aside class="sidebar">
      <SidebarNav {items} selected={section} onSelect={(k) => (section = k as SectionKey)} ariaLabel={t("settings.nav.label")} {compact} />
    </aside>
    <main class="content" bind:this={contentEl} aria-labelledby="section-title">
      <div class="content__inner">
        <header class="head">
          <h1 class="head__title" id="section-title">{t(sectionTitleKey(section))}</h1>
          <p class="head__desc">{t(sectionDescKey(section))}</p>
        </header>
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
          {#key section}
            <div class="section">
              {#if loadedSection?.key === section}
                {@const ActiveSection = loadedSection.Comp}
                {#if section === "screenshot"}
                  <ActiveSection {goTo} />
                {:else}
                  <ActiveSection />
                {/if}
              {:else}
                <SkeletonRows rows={3} />
              {/if}
            </div>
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
  .settings {
    display: grid;
    grid-template-columns: 220px minmax(0, 1fr);
    height: 100%;
    background: var(--color-ground);
  }
  .settings--compact {
    grid-template-columns: 64px minmax(0, 1fr);
  }
  .sidebar {
    padding: 16px 12px;
    overflow-y: auto;
  }
  .settings--compact .sidebar {
    padding: 16px 12px;
  }
  .content {
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  /* Content is capped (it never stretches across a wide window) and sits next to the
     sidebar, not floating in the middle of a 1200 px window. */
  .content__inner {
    max-width: 760px;
    padding: 24px 28px 56px 12px;
  }
  .settings--compact .content__inner {
    padding: 20px 20px 48px 8px;
  }
  .head {
    margin-bottom: 20px;
    padding: 0 4px;
  }
  .head__title {
    margin: 0;
    color: var(--color-ink);
    font-size: var(--text-section);
    font-weight: 700;
    line-height: var(--text-section--line-height);
  }
  .head__desc {
    margin: 4px 0 0;
    color: var(--color-ink-3);
    font-size: var(--text-row);
    line-height: var(--text-row--line-height);
  }
  .section {
    animation: section-in var(--dur-base) var(--ease-out-soft);
  }
  @keyframes section-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .failed {
    padding: 16px 0;
    border-radius: var(--r-tile);
    corner-shape: squircle;
    background: var(--color-tile);
  }
</style>
