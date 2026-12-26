<script lang="ts">
  // First run (SPEC §4, docs/settings.md §5): three keys, a screen each, and one thing to do on it —
  // press the key. The key is real: the shelf opens, the overlay freezes the screen, the words land
  // in the field, and the screen says "it works" only when Liqlip itself heard the key
  // (`first.svelte.ts`). Nothing here has to be done: dictation is on and its model downloads by
  // itself from the first second (`dictation/starter.rs`), so there is nothing to skip.
  // "Done" sets `general.onboardingDone` and hides the window.
  import { tick } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import LiquidDisc from "$lib/components/LiquidDisc.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { errorMessage } from "$lib/ipc/errors";
  import { isTauri } from "$lib/ipc/runtime";
  import { messageOf } from "$lib/overlay/view";
  import { globalKeycap } from "$lib/platform";
  import { dict } from "../dictation/dict.svelte";
  import { size } from "../dictation/format";
  import { triggerParts } from "../dictation/logic";
  import Triggers from "../dictation/Triggers.svelte";
  import { comboKeys, comboLabel } from "../logic";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import BrandMark from "../ui/BrandMark.svelte";
  import Group from "../ui/Group.svelte";
  import HotkeyRow from "../ui/HotkeyRow.svelte";
  import MacAccess from "../ui/MacAccess.svelte";
  import WindowButtons from "../ui/WindowButtons.svelte";
  import { first, type Step } from "./first.svelte";
  import Keys from "./Keys.svelte";

  let { onFinish }: { onFinish: () => void } = $props();

  const STEPS: readonly Step[] = ["summon", "shotRegion", "dictation"];
  const NEEDS = { summon: ["accessibility"], shotRegion: ["screen"], dictation: ["microphone"] } as const;

  let step = $state<Step>("summon");
  const index = $derived(STEPS.indexOf(step));
  const last = $derived(index === STEPS.length - 1);
  /** Where the last move went: 1 — on, −1 — back. */
  let dir = $state(1);
  let main = $state<HTMLElement>();
  let field = $state<HTMLTextAreaElement>();
  let said = $state("");
  let changing = $state(false);

  const s = $derived(settings.value!);
  const chord = $derived(step === "dictation" ? (s.dictation.triggers[0]?.input ?? "") : s.hotkeys[step]);
  const keys = $derived(step === "dictation" ? triggerParts(chord).map((p) => ("key" in p ? t(p.key) : p.text)) : comboKeys(chord).map(globalKeycap));
  const works = $derived(first.works[step]);
  const broken = $derived(first.broken[step] || !chord);
  const moved = $derived(step === "dictation" ? "" : first.moved[step]);

  $effect(() => {
    dict.open();
    return first.watch();
  });
  // Another key: the old answer is not about it.
  let known = "";
  $effect(() => {
    const now = `${step} ${chord}`;
    if (known.startsWith(`${step} `) && known !== now && changing) first.forget(step);
    known = now;
  });

  // ── the model of dictation ──
  const model = $derived(s.dictation.model);
  const phase = $derived(dict.stateOf(model));
  const progress = $derived(dict.progressOf(model));
  const ready = $derived(phase === "ready");
  const failed = $derived(phase === "error");
  const part = $derived(progress?.size ? progress.received / progress.size : 0);
  const percent = $derived(Math.floor(part * 100));
  const modelLine = $derived(
    ready
      ? t("onboarding.model.ready")
      : failed
        ? t(progress?.error === "disk_full" ? "onboarding.model.disk" : "onboarding.model.offline")
        : t("onboarding.model.coming", { done: size(progress?.received ?? 0), total: size(progress?.size ?? 0) }),
  );
  const retry = () => void dict.download(model).catch((e) => toasts.show({ message: errorMessage(e), icon: "warning" }));

  // ── dictation on its screen ──
  const talk = $derived(first.dictation?.phase ?? "idle");
  const listening = $derived(talk === "starting" || talk === "listening");
  const trouble = $derived(step === "dictation" && first.dictation?.phase === "error" ? messageOf(first.dictation) : null);
  // The text goes to the cursor, so the cursor has to be in the field.
  $effect(() => {
    if (ready && step === "dictation") field?.focus({ preventScroll: true });
  });

  async function go(delta: number) {
    const next = STEPS[index + delta];
    if (!next) return;
    dir = delta;
    changing = false;
    step = next;
    await tick();
    // Enter goes on: the main button keeps the focus from step to step.
    if (!field) main?.querySelector<HTMLButtonElement>(".foot .btn--primary")?.focus({ preventScroll: true });
  }

  let finishing = $state(false);
  async function finish() {
    finishing = true;
    settings.set("general.onboardingDone", true);
    await settings.idle();
    // Not saved → the onboarding simply shows again next time; say why now.
    const problem = settings.message("general.onboardingDone");
    onFinish();
    if (problem) return void toasts.show({ message: problem, icon: "warning" });
    if (!isTauri()) return;
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().hide();
    } catch {
      /* the window simply stays open */
    }
  }
</script>

<svelte:window onkeydown={(e) => first.keydown(e, step)} onkeyup={(e) => first.keyup(e, step)} />

<main class="ob" aria-labelledby="onboarding-title" bind:this={main}>
  <div class="ground" aria-hidden="true"></div>
  <header class="head" data-tauri-drag-region="deep">
    <div class="brand">
      <BrandMark size={20} />
      <ol class="dots" aria-label={t("onboarding.step", { n: index + 1, of: STEPS.length })}>
        {#each STEPS as x, i (x)}<li class:past={i < index} class:now={i === index} aria-current={i === index ? "step" : undefined}></li>{/each}
      </ol>
    </div>
    {#if step !== "dictation"}
      <div class="model" role="status">
        {#if ready}<Ico name="check" size={16} />{:else if failed}<Ico name="warning" size={16} />{:else}<LiquidDisc size={24} poured={part} />{/if}
        <span>{ready || failed ? modelLine : t("onboarding.model.short", { n: percent })}</span>
      </div>
    {/if}
  </header>
  <WindowButtons />

  {#key step}
    <section class="stage stage--{step} squircle" class:works style:--dir={dir}>
      {#if step === "summon"}
        <Keys {keys} {works} />
        <div class="cards" aria-hidden="true">
          <div class="card"><i></i><i></i><i class="short"></i></div>
          <div class="card card--photo"></div>
          <div class="card card--now"><b>Aa</b></div>
          <div class="card card--mono">#222222</div>
          <div class="card"><i></i><i class="short"></i></div>
        </div>
      {:else if step === "shotRegion"}
        <div class="frame" aria-hidden="true"></div>
        <Keys {keys} {works} on="photo" />
      {:else}
        <div class="pill" class:pill--wait={!ready}>
          {#if ready}
            <textarea bind:this={field} bind:value={said} rows="1" spellcheck="false" placeholder={t(listening ? "onboarding.dict.listening" : "onboarding.dict.field")} aria-label={t("onboarding.dict.field")}></textarea>
          {:else}
            <span role="status">{modelLine}</span>
            {#if failed}<button type="button" class="again" onclick={retry}>{t("common.retry")}</button>{/if}
          {/if}
          <LiquidDisc size={48} voice={ready && listening} poured={ready ? 1 : part} />
        </div>
        <Keys {keys} {works} on="cap" />
      {/if}
    </section>

    <div class="below" style:--dir={dir}>
      {#if changing || broken}
        {#if step === "dictation"}<Group><Triggers /></Group>{:else}<Group><HotkeyRow action={step} compact /></Group>{/if}
      {/if}
      <MacAccess need={NEEDS[step]} />
      <div class="foot squircle">
        <div class="say">
          <h1 id="onboarding-title">{t(`onboarding.${step}.title`)}</h1>
          <p aria-live="polite" class:bad={(broken && !works) || trouble}>
            {#if trouble}{t(trouble.key)}
            {:else if works}{t(`onboarding.${step}.works`)}
            {:else if broken}{t("onboarding.broken")}
            {:else if moved}{t("onboarding.moved", { usual: comboLabel(moved) })}
            {:else if step === "dictation" && !ready}{t(failed ? "onboarding.dictation.later" : "onboarding.dictation.wait")}
            {:else}{t(`onboarding.${step}.do`)}{/if}
            {#if !changing && !broken}<button type="button" class="other" onclick={() => (changing = true)}>{t("onboarding.other")}</button>{/if}
          </p>
        </div>
        <div class="act">
          {#if index > 0}<Button variant="secondary" icon="arrowLeft" aria-label={t("common.back")} title={t("common.back")} onclick={() => go(-1)} />{/if}
          <Button variant="primary" loading={finishing} onclick={() => (last ? finish() : go(1))}>{t(last ? "onboarding.finish" : "common.next")}</Button>
        </div>
      </div>
      <!-- Said before it happens, on the step everyone sees (ARCHITECTURE §20). -->
      {#if index === 0}
        <div class="count">
          <span id="onboarding-count">{t("onboarding.count")}</span>
          <Toggle describedby="onboarding-count" checked={s.privacy.countInstall} onChange={(v) => settings.set("privacy.countInstall", v)} ariaLabel={t("settings.privacy.count")} />
        </div>
      {/if}
    </div>
  {/key}
</main>

<style>
  .ob {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--gap-float);
    height: 100%;
    padding: var(--gap-float);
    overflow: hidden;
    background: var(--color-ground);
    color: var(--color-ink);
  }
  /* The same ground as under the settings. */
  .ground {
    position: absolute;
    inset: 0;
    background: url("../assets/wall.webp") center / cover;
    filter: invert(1);
    opacity: 0.15;
  }
  :global([data-theme="dark"]) .ground {
    filter: none;
    opacity: 0.26;
  }

  /* ── the capsules at the top ── */
  .head {
    position: relative;
    display: flex;
    flex: none;
    gap: var(--gap-float);
    height: var(--h-float);
  }
  :global([data-os="mac"]) .head {
    padding-left: 76px;
  }
  .brand,
  .model {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 18px;
    border-radius: 999px;
    background: var(--color-tile);
    box-shadow: var(--shadow-float);
  }
  .dots {
    display: flex;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .dots li {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: var(--color-selected);
    transition:
      width var(--dur-flow) var(--ease-out),
      background-color var(--dur-move) ease;
  }
  .dots .past,
  .dots .now {
    background: var(--color-ink);
  }
  .dots .now {
    width: 24px;
  }
  .model {
    gap: 10px;
    padding: 0 18px 0 12px;
    background: var(--color-cap);
    color: var(--color-on-cap);
    font-size: var(--text-row);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  /* ── the picture of the step ── */
  .stage {
    position: relative;
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 36px;
    min-height: 0;
    overflow: hidden;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .stage > :global(*) {
    transition:
      opacity var(--dur-modal) var(--ease-out),
      transform var(--dur-modal) var(--ease-out);
  }
  @starting-style {
    .stage > :global(*) {
      opacity: 0;
      transform: translateX(calc(20px * var(--dir)));
    }
  }
  .stage--summon {
    padding-bottom: 92px; /* the room of the cards */
  }
  /* The shelf looks out from below and comes up when it is called. */
  .cards {
    position: absolute;
    bottom: 0;
    display: flex;
    gap: 12px;
    translate: 0 38%;
    transition: translate var(--dur-flow) var(--ease-out);
  }
  .works .cards {
    translate: 0 -28px;
  }
  .card {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 9px;
    justify-content: center;
    width: 148px;
    height: 124px;
    padding: 0 20px;
    border-radius: 26px;
    corner-shape: squircle;
    background: var(--color-track);
  }
  .card i {
    height: 7px;
    border-radius: 999px;
    background: var(--color-selected);
  }
  .card .short {
    width: 58%;
  }
  .card--photo {
    background: url("../assets/spheres.webp") center / cover;
  }
  .card--now {
    align-items: center;
    background: var(--color-ink);
    color: var(--color-paper);
    font-size: 40px;
    letter-spacing: -0.03em;
  }
  .card--mono {
    align-items: center;
    font: 500 16px / 1 var(--font-mono);
  }

  .stage--shotRegion {
    background: url("../assets/spheres-large.webp") center / cover;
  }
  .frame {
    position: absolute;
    inset: 20% 24%;
    outline: 2px solid #ffffff;
    box-shadow: 0 0 0 1200px rgb(0 0 0 / 0.22);
    transition: inset var(--dur-flow) var(--ease-out);
  }
  .works .frame {
    inset: 12% 14%;
  }

  .stage--dictation {
    background: var(--color-cap);
    color: var(--color-on-cap);
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 14px;
    width: min(620px, calc(100% - 48px));
    min-height: 72px;
    padding: 12px 12px 12px 30px;
    border-radius: 36px;
    background: color-mix(in srgb, var(--color-on-cap) 10%, transparent);
    font-size: 19px;
    line-height: 1.35;
  }
  .pill span[role="status"] {
    flex: 1;
    font-variant-numeric: tabular-nums;
  }
  textarea {
    flex: 1;
    min-width: 0;
    max-height: 4.1em;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: inherit;
    font: inherit;
    field-sizing: content;
    resize: none;
    scrollbar-width: none;
  }
  textarea::placeholder {
    color: color-mix(in srgb, var(--color-on-cap) 60%, transparent);
  }
  /* The caret is in the field from the start: the pill itself says where the text will be. */
  .pill:has(textarea:focus-visible) {
    background: color-mix(in srgb, var(--color-on-cap) 15%, transparent);
  }
  .again {
    flex: none;
    height: var(--h-md);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-on-cap);
    color: #222222;
    font-size: var(--text-row);
    font-weight: 600;
  }

  /* ── the words and the button ── */
  .below {
    position: relative;
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--gap-float);
    max-height: 60%;
    overflow-y: auto;
    border-radius: var(--r-tile);
    scrollbar-width: none;
  }
  .below :global(.group + .group) {
    margin-top: 0;
  }
  .foot {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 22px 24px 22px 30px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  h1 {
    margin: 0;
    font-size: 26px;
    font-weight: 700;
    letter-spacing: -0.028em;
    line-height: 1.15;
    text-wrap: balance;
  }
  p {
    margin: 6px 0 0;
    color: var(--color-ink-2);
    font-size: 15px;
    line-height: 1.4;
  }
  .bad {
    color: var(--color-ink);
    font-weight: 600;
  }
  .other {
    margin-left: 6px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--color-ink-3);
    font: inherit;
    font-weight: 400;
    text-decoration: underline;
    text-decoration-color: var(--color-selected);
    text-underline-offset: 4px;
    transition: var(--tr-control);
  }
  .other:hover {
    color: var(--color-ink);
  }
  .act {
    display: flex;
    flex: none;
    gap: 8px;
  }
  .act :global(.btn) {
    height: 48px;
    font-size: 15px;
  }
  .act :global(.btn--icon) {
    width: 48px;
  }
  .act :global(.btn:not(.btn--icon)) {
    min-width: 132px;
  }
  .count {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 0 24px 4px 30px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
  }
  @media (max-height: 599px) {
    .works .cards {
      translate: 0 24%;
    }
  }
</style>
