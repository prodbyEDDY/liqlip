<script lang="ts">
  // First run (SPEC §4) in the settings window: three things Liqlip does, a step each — the
  // clipboard with its shortcut (and what is never saved, and the Liquid Tools history if there
  // is one), screenshots, dictation. Everything already works by default: a step shows the key,
  // lets it be tried or changed, and moves on. Dictation is one press ("Download and turn on",
  // `dict.begin`): the download goes on after the window is hidden. "Finish" sets
  // `general.onboardingDone` and hides the window (W2-E), so the next thing the person does is
  // press the shortcut; "Skip" finishes from any step and leaves the settings open.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { tick } from "svelte";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { isTauri } from "$lib/ipc/runtime";
  import { shotCapture } from "$lib/ipc/commands";
  import { errorCode, errorMessage } from "$lib/ipc/errors";
  import Advice from "../dictation/Advice.svelte";
  import { dict, triggerLabel } from "../dictation/dict.svelte";
  import { importer } from "../importer.svelte";
  import { comboLabel, formatCount, importErrorKey, snippingConflict } from "../logic";
  import { settings } from "../settings.svelte";
  import { shotStatusStore } from "../shotStatus.svelte";
  import { toasts } from "../ui.svelte";
  import BrandMark from "../ui/BrandMark.svelte";
  import Group from "../ui/Group.svelte";
  import MacAccess from "../ui/MacAccess.svelte";
  import HotkeyRow from "../ui/HotkeyRow.svelte";
  import ImportProgressBar from "../ui/ImportProgressBar.svelte";
  import Row from "../ui/Row.svelte";
  import SnippingWarning from "../ui/SnippingWarning.svelte";
  import WindowButtons from "../ui/WindowButtons.svelte";

  let { onFinish }: { onFinish: () => void } = $props();

  const STEPS = ["clipboard", "screenshot", "dictation"] as const;
  type Step = (typeof STEPS)[number];
  let current = $state<Step>("clipboard");
  const index = $derived(STEPS.indexOf(current));
  /** Where the last move went: 1 — on, −1 — back. */
  let dir = $state(1);
  let foot = $state<HTMLElement>();

  const s = $derived(settings.value!);
  const summon = $derived(s.hotkeys.summon);
  const n = (v: number) => formatCount(v, getLocale());

  $effect(() => {
    void importer.check();
    dict.open(); // the list is there by the time the third step is
    return shotStatusStore.watch();
  });
  // A shortcut held by another app shows inside its row, with free ones next to it.
  $effect(() => settings.watchConflicts());

  async function go(delta: number) {
    const next = STEPS[index + delta];
    if (!next) return;
    dir = delta;
    current = next;
    // Enter goes on: the main button keeps the focus from step to step.
    await tick();
    foot?.querySelector<HTMLButtonElement>(".btn--primary")?.focus({ preventScroll: true });
  }

  // ── screenshots ──
  const snipping = $derived(snippingConflict(shotStatusStore.snippingKey, s.hotkeys));
  async function tryShot() {
    try {
      await shotCapture("region");
    } catch (e) {
      toasts.show({ message: errorCode(e) === "unimplemented" ? t("onboarding.shot.unavailable") : errorMessage(e), icon: "warning" });
    }
  }

  // ── Liquid Tools ──
  const importError = $derived.by(() => {
    if (!importer.runError) return null;
    const key = importErrorKey(importer.runError);
    return t(key && key !== "cancelled" ? key : "settings.import.lt.error");
  });

  let finishing = $state(false);
  async function finish(hide: boolean) {
    // Read now (W8-A): `onboardingDone = true` unmounts this component at once (the window
    // switches to the settings), and a derived of a destroyed component must not be read after
    // the await — Svelte warns `derived_inert` (stale values).
    const hotkey = summon;
    finishing = true;
    settings.set("general.onboardingDone", true);
    await settings.idle();
    // Not saved → the onboarding simply shows again next time; say why now.
    const failed = settings.message("general.onboardingDone");
    toasts.show(
      failed
        ? { message: failed, icon: "warning" }
        : { message: hotkey ? t("onboarding.done.toast", { hotkey: comboLabel(hotkey) }) : t("onboarding.done.toastNoHotkey"), icon: "check" },
    );
    onFinish();
    // Saved → step out of the way: hide the window so the shortcut is the next thing to try.
    if (hide && !failed && isTauri()) {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        await getCurrentWindow().hide();
      } catch {
        /* the window simply stays open */
      }
    }
  }
</script>

<main class="ob" aria-labelledby="onboarding-title">
  <div class="ob__band" data-tauri-drag-region></div>
  <WindowButtons />
  <header class="ob__top" data-tauri-drag-region="deep">
    <BrandMark size={22} />
    <ol class="steps" aria-label={t("onboarding.label")}>
      {#each STEPS as step, i (step)}
        <li class="step" class:step--cur={i === index} class:step--done={i < index} aria-current={i === index ? "step" : undefined}>
          {#if i < index}<Ico name="check" size={12} />{/if}{t(step === "clipboard" ? "settings.cluster.clipboard" : `settings.section.${step}`)}
        </li>
      {/each}
    </ol>
  </header>

  {#key current}
    <section class="ob__body" style:--dir={dir}>
      {#if current === "clipboard"}
        <h1 class="ob__title" id="onboarding-title">{t("onboarding.clipboard.title")}</h1>
        <p class="ob__desc">{t("onboarding.clipboard.desc")}</p>
        <div class="ob__part ob__part--gap">
          <Group><HotkeyRow action="summon" compact /></Group>
          <MacAccess need={["accessibility"]} />
        </div>
        <ol class="how">
          <li>{t("onboarding.clipboard.how1")}</li>
          <li>{summon ? t("onboarding.clipboard.how2", { keys: comboLabel(summon) }) : t("onboarding.clipboard.how2.tray")}</li>
          <li>{t("onboarding.clipboard.how3")}</li>
        </ol>
        <p class="ob__note"><Ico name="lock" size={14} />{t("onboarding.clipboard.private")}</p>
        <!-- Said before it happens, on the step everyone sees (ARCHITECTURE §20). -->
        <div class="ob__note ob__count">
          <span id="onboarding-count">{t("onboarding.count")}</span>
          <Toggle describedby="onboarding-count" checked={s.privacy.countInstall} onChange={(v) => settings.set("privacy.countInstall", v)} ariaLabel={t("settings.privacy.count")} />
        </div>
        {#if importer.probe?.found}
          <div class="ob__part">
            <Group>
              <Row
                label={t("onboarding.import.title")}
                desc={importer.report
                  ? t("onboarding.import.done", { imported: n(importer.report.imported) })
                  : t("onboarding.import.desc", { clips: n(importer.probe.clips) })}
                error={importError}
              >
                {#snippet control()}
                  {#if importer.report}
                    <Ico name="checkCircle" size={18} />
                  {:else}
                    <Button variant="secondary" size="sm" loading={importer.running} onclick={() => importer.run()}>{t("onboarding.import.run")}</Button>
                  {/if}
                {/snippet}
                {#if importer.running}<ImportProgressBar progress={importer.progress} />{/if}
              </Row>
            </Group>
          </div>
        {/if}
      {:else if current === "screenshot"}
        <h1 class="ob__title" id="onboarding-title">{t("onboarding.shot.title")}</h1>
        <p class="ob__desc">{t("onboarding.shot.desc")}</p>
        <div class="ob__part ob__part--gap">
          <Group>
            <!-- Windows gives PrtSc to the Snipping Tool: say so, and offer both ways out. -->
            {#if snipping}<SnippingWarning />{/if}
            <HotkeyRow action="shotRegion" compact />
          </Group>
          <MacAccess need={["screen"]} />
        </div>
        <ol class="how">
          <li>{t("onboarding.shot.p1")}</li>
          <li>{t("onboarding.shot.p2")}</li>
          <li>{t("onboarding.shot.p3")}</li>
        </ol>
        <div class="ob__try"><Button variant="secondary" icon="camera" onclick={() => void tryShot()}>{t("onboarding.shot.try")}</Button></div>
      {:else}
        <h1 class="ob__title" id="onboarding-title">{t("onboarding.dict.title")}</h1>
        <p class="ob__desc">{t("onboarding.dict.desc", { key: triggerLabel(s.dictation.triggers[0]?.input ?? "RAlt") })}</p>
        <div class="ob__part ob__part--gap">
          {#if s.dictation.enabled}
            <p class="ob__note ob__note--ok"><Ico name="checkCircle" size={16} />{t("onboarding.dict.on")}</p>
          {:else}
            <Advice single />
          {/if}
          <MacAccess need={["microphone"]} />
        </div>
        {#if dict.starting}<p class="ob__note">{t("onboarding.dict.background")}</p>{/if}
      {/if}
    </section>
  {/key}

  <footer class="ob__foot" bind:this={foot}>
    <div>
      {#if index > 0}<Button variant="ghost" icon="arrowLeft" onclick={() => go(-1)}>{t("common.back")}</Button>{/if}
    </div>
    <div class="ob__foot-end">
      {#if index === STEPS.length - 1}
        <!-- While dictation is the offer, its own button leads; after that finishing does. -->
        <Button variant={dict.starting || s.dictation.enabled ? "primary" : "secondary"} loading={finishing} onclick={() => finish(true)}>
          {t(dict.starting || s.dictation.enabled ? "onboarding.finish" : "onboarding.finish.noDict")}
        </Button>
      {:else}
        <Button variant="ghost" disabled={finishing} onclick={() => finish(false)}>{t("onboarding.skip")}</Button>
        <Button variant="primary" onclick={() => go(1)}>{t("common.next")}</Button>
      {/if}
    </div>
  </footer>
</main>

<style>
  .ob {
    --ob-width: 560px;
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--color-ground);
    color: var(--color-ink);
  }
  /* The window has no system frame: the top of the page moves it. */
  .ob__band {
    position: absolute;
    inset: 0 0 auto;
    height: calc(var(--gap-float) * 2 + var(--h-float));
  }
  /* The three names are the plan and the progress in one line. */
  .ob__top {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    max-width: calc(var(--ob-width) + 64px);
    margin: 0 auto;
    padding: 28px 32px 0;
  }
  .steps {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .step {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px;
    border-radius: 999px;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 500;
  }
  .step--cur {
    background: var(--color-hover);
    color: var(--color-ink);
    font-weight: 600;
  }
  .step--done {
    color: var(--color-ink-2);
  }
  /* Full-width scroller (its bar sits at the window edge, not mid-window) with the step
     centred inside; the bottom fades where content continues under the footer. */
  .ob__body {
    flex: 1 1 auto;
    width: 100%;
    min-height: 0;
    padding: 32px max(32px, calc((100% - var(--ob-width)) / 2)) 24px;
    overflow-y: auto;
    mask-image: linear-gradient(to bottom, #000 calc(100% - 24px), transparent);
  }
  /* A step is seen once: its parts arrive one after another from the side the user is going to.
     The delays are shares of the token, so from the keyboard they are 0 too; the footer is
     outside, nothing waits for the cascade. */
  .ob__body > :global(*) {
    transition:
      opacity var(--dur-modal) var(--ease-out),
      transform var(--dur-modal) var(--ease-out);
  }
  .ob__body > :global(:nth-child(2)) {
    transition-delay: calc(var(--dur-modal) * 0.15);
  }
  .ob__body > :global(:nth-child(3)) {
    transition-delay: calc(var(--dur-modal) * 0.28);
  }
  .ob__body > :global(:nth-child(n + 4)) {
    transition-delay: calc(var(--dur-modal) * 0.38);
  }
  @starting-style {
    .ob__body > :global(*) {
      opacity: 0;
      transform: translateX(calc(12px * var(--dir)));
    }
  }
  .ob__title {
    margin: 0;
    color: var(--color-ink);
    font-size: var(--text-title);
    font-weight: 700;
    line-height: var(--text-title--line-height);
    letter-spacing: -0.02em;
    text-wrap: balance;
  }
  .ob__desc {
    margin: 8px 0 0;
    color: var(--color-ink-2);
    font-size: var(--text-panel);
    line-height: 1.55;
    text-wrap: pretty;
  }
  .ob__part {
    margin-top: 20px;
  }
  /* The permission of macOS a step needs, right under its key. */
  .ob__part--gap :global(.group + .group) {
    margin-top: 8px;
  }
  .how {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 20px 0 0;
    padding: 0;
    counter-reset: how;
    font-size: var(--text-row);
    line-height: var(--text-row--line-height);
    list-style: none;
  }
  .how li {
    display: flex;
    align-items: baseline;
    gap: 10px;
    counter-increment: how;
  }
  .how li::before {
    flex: 0 0 auto;
    width: 12px;
    color: var(--color-ink-3);
    font-variant-numeric: tabular-nums;
    content: counter(how);
  }
  .ob__try {
    margin-top: 20px;
  }
  .ob__note {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 20px 0 0;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  .ob__note :global(.ico) {
    margin-top: 2px;
  }
  .ob__count {
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin-top: 12px;
  }
  .ob__note--ok {
    margin: 0;
    color: var(--color-ink);
    font-size: var(--text-row);
  }
  .ob__foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    max-width: calc(var(--ob-width) + 64px);
    margin: 0 auto;
    padding: 12px 32px 24px;
  }
  .ob__foot-end {
    display: flex;
    gap: 8px;
  }
  @media (max-width: 859px) {
    .ob__top {
      padding-top: 20px;
    }
    .ob__body {
      padding-top: 24px;
    }
  }
</style>
