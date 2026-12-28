<script lang="ts">
  // The picture of a page: what is set there now, drawn small. The same one stands on its card in
  // "All settings" and, larger (`hero`), at the head of the page. It is a picture (aria-hidden)
  // except for the two themes, which are buttons on both.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import LiquidDisc from "$lib/components/LiquidDisc.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { globalKeycap } from "$lib/platform";
  import { dict, triggerLabel } from "../dictation/dict.svelte";
  import { comboKeys } from "../logic";
  import type { SectionKey } from "../sections";
  import { settings } from "../settings.svelte";
  import BrandMark from "../ui/BrandMark.svelte";
  import { live } from "./live.svelte";

  let { of, hero = false }: { of: SectionKey; hero?: boolean } = $props();

  const s = $derived(settings.value!);
  $effect(() => {
    if (of === "history") live.history();
    else if (of === "folders") live.names();
    else if (of === "snippets") live.phrases();
    else if (of === "about") live.version();
    else if (of === "models") dict.open();
  });

  const used = $derived((live.stats?.dbBytes ?? 0) + (live.stats?.mediaBytes ?? 0));
  const full = $derived(s.storage.maxSizeMb ? Math.min(1, used / (s.storage.maxSizeMb * 1024 * 1024)) : 0);
  const chord = (combo: string) => comboKeys(combo).map(globalKeycap);
  const trigger = $derived(s.dictation.triggers[0]?.input ?? "");
  const chords = $derived(
    [chord(s.hotkeys.summon), chord(s.hotkeys.shotRegion), s.dictation.enabled && trigger ? [triggerLabel(trigger)] : []].filter((c) => c.length > 0),
  );
  const folders = $derived(live.folders.length > 0 ? live.folders : [t("settings.home.sample.folder1"), t("settings.home.sample.folder2"), t("settings.home.sample.folder3")]);
  const WAVE = Array.from({ length: 26 }, (_, i) => Math.round(14 + 62 * Math.abs(Math.sin(i * 0.9) * Math.cos(i * 0.37))));
</script>

<div class="mini mini--{of}" class:mini--hero={hero} aria-hidden={of === "general" || of === "about" ? undefined : "true"}>
  {#if of === "dictation"}
    <div class="pill" class:off={!s.dictation.enabled}><span>{t("settings.home.sample.dictation")}</span><LiquidDisc size={hero ? 36 : 28} voice={s.dictation.enabled} /></div>
  {:else if of === "screenshot"}
    <i class="frame"></i>
    {#if s.screenshot.dimensions}<b class="size">1364 × 888</b>{/if}
  {:else if of === "window"}
    <div class="screen"><div class="shelf shelf--{s.picker.position}"><i></i><i></i><i></i><i></i><i></i><i></i></div></div>
  {:else if of === "history"}
    <b class="big">{t(`settings.storage.retention.${s.storage.retention}`)}</b>
    <i class="bar"><i style:width="{full > 0 ? Math.max(3, full * 100) : 0}%"></i></i>
  {:else if of === "privacy"}
    <div class="dots" class:off={!s.privacy.respectMarkers}>{#each { length: 8 } as _, i (i)}<i></i>{/each}</div>
  {:else if of === "hotkeys"}
    {#each hero ? chords : chords.slice(0, 1) as keys, i (i)}
      <span class="keys">{#each keys as k, j (j)}<kbd>{k}</kbd>{/each}</span>
    {:else}
      <b class="big">{t("settings.hotkey.none")}</b>
    {/each}
  {:else if of === "models"}
    <b class="big">{dict.active?.name ?? (s.dictation.model && dict.status !== "ready" ? "" : t("settings.home.noModel"))}</b>
  {:else if of === "rules"}
    {@const Filler = s.dictation.removeFillers ? "s" : "span"}
    <p class="words">
      <svelte:element this={Filler}>{t("settings.home.sample.filler1")}</svelte:element>
      {t("settings.home.sample.word1")}
      <svelte:element this={Filler}>{t("settings.home.sample.filler2")}</svelte:element>
      {t("settings.home.sample.word2")}{#if s.dictation.punctuation}<b>.</b>{/if}
    </p>
  {:else if of === "claude"}
    <Ico name="sparkles" size={hero ? 40 : 30} /><i class="line"></i><i class="line"></i><i class="line line--end"></i>
  {:else if of === "transcribe"}
    <div class="wave">{#each hero ? [...WAVE, ...WAVE] : WAVE as h, i (i)}<i style:height="{h}%"></i>{/each}</div>
  {:else if of === "mcp"}
    <span class="ask" class:off={!s.mcp.enabled}><b>&gt;</b>{t("settings.home.sample.agent")}</span>
  {:else if of === "folders"}
    {#each folders as name, i (i)}<span class="folder">{name}</span>{/each}
  {:else if of === "snippets"}
    <code>{live.snippet?.keyword || ";sig"}</code><Ico name="arrowRight" size={14} /><span class="phrase">{live.snippet ? live.snippet.name : t("settings.home.sample.snippet")}</span>
  {:else if of === "general"}
    {#each ["light", "dark"] as const as v (v)}
      <button
        type="button"
        class="theme theme--{v} squircle"
        aria-label={t(v === "light" ? "settings.home.themeLight" : "settings.home.themeDark")}
        aria-pressed={s.general.theme === v}
        onclick={() => settings.set("general.theme", v)}>Aa</button>
    {/each}
  {:else if of === "about"}
    <BrandMark size={hero ? 64 : 44} />
    {#if live.info}
      <b class="big selectable">{hero ? t("settings.about.version", { version: live.info.version }) : live.info.version}</b>
    {:else if live.infoFailed && hero}
      <span class="failed">{t("settings.about.error")}</span>
      <Button variant="secondary" size="sm" icon="refresh" onclick={live.version}>{t("common.retry")}</Button>
    {/if}
  {/if}
</div>

<style>
  .mini {
    position: absolute;
    inset: 0 0 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 0 14px;
    white-space: nowrap;
  }
  .mini--hero {
    inset: 0;
    gap: 14px;
    padding: 0 32px;
  }
  i {
    display: block;
  }
  .off {
    opacity: 0.45;
  }
  .big {
    overflow: hidden;
    font-size: 24px;
    font-weight: 650;
    letter-spacing: -0.025em;
    line-height: 1.15;
    text-align: center;
    text-overflow: ellipsis;
    text-wrap: balance;
    white-space: normal;
  }
  .mini--hero .big {
    font-size: 40px;
  }

  .pill {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: min(300px, 92%);
    height: 44px;
    padding: 0 8px 0 18px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--color-on-cap) 10%, transparent);
    font-weight: 450;
    transition: opacity var(--dur-move) ease;
  }
  .mini--hero .pill {
    width: min(380px, 100%);
    height: 54px;
    padding: 0 9px 0 24px;
    font-size: 17px;
  }
  .pill span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* On the photo everything is white in both themes, like the capture overlay. */
  .mini--screenshot {
    inset: 0;
    background: url("../assets/spheres.webp") center / cover;
  }
  .frame {
    position: absolute;
    inset: 18% 16% 32%;
    outline: 2px solid #ffffff;
    box-shadow: 0 0 0 900px rgb(0 0 0 / 0.12);
  }
  .size {
    position: absolute;
    top: 18%;
    left: 16%;
    padding: 5px 9px;
    border-radius: 999px;
    background: #ffffff;
    color: #222222;
    font: 500 var(--text-micro) / 1 var(--font-mono);
    translate: -8px -50%;
  }
  .mini--hero .frame {
    inset: 22% 30%;
  }
  .mini--hero .size {
    top: 22%;
    left: 30%;
  }

  .mini--window {
    padding: 0;
  }
  .screen {
    position: relative;
    width: 100%;
    height: 100%;
  }
  .mini--hero .screen {
    width: 256px;
    height: calc(100% - 36px);
    border-radius: 22px;
    corner-shape: squircle;
    background: var(--color-selected);
  }
  .shelf {
    position: absolute;
    inset: 22% 30% 10%;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 3px;
    padding: 4px;
    border-radius: 9px;
    background: var(--color-raised);
    box-shadow: var(--shadow-card-lg);
    transition: inset var(--dur-flow) var(--ease-out);
  }
  .shelf--left {
    inset: 12% 72% 6% 6%;
    grid-template-columns: 1fr;
  }
  .shelf--right {
    inset: 12% 6% 6% 72%;
    grid-template-columns: 1fr;
  }
  .shelf--top {
    inset: 12% 12% 52%;
    grid-template-columns: repeat(6, 1fr);
  }
  .shelf--bottom {
    inset: 56% 12% 6%;
    grid-template-columns: repeat(6, 1fr);
  }
  .shelf i {
    border-radius: 5px;
    background: var(--color-toggle-track);
  }
  .shelf i:first-child {
    background: var(--color-ink);
  }

  .mini--history,
  .mini--claude,
  .mini--folders {
    flex-direction: column;
  }
  .mini--history {
    gap: 14px;
  }
  .bar {
    width: 70%;
    max-width: 280px;
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-toggle-track);
  }
  .bar i {
    height: 100%;
    border-radius: inherit;
    background: var(--color-ink);
  }

  .dots {
    display: flex;
    gap: clamp(5px, 4%, 9px);
    transition: opacity var(--dur-move) ease;
  }
  .dots i {
    width: 10px;
    height: 10px;
    border-radius: 999px;
    background: var(--color-ink);
  }
  .mini--hero .dots {
    gap: 14px;
  }
  .mini--hero .dots i {
    width: 16px;
    height: 16px;
  }

  .mini--hero.mini--hotkeys {
    gap: 28px;
  }
  .keys {
    display: flex;
    gap: 5px;
    min-width: 0;
  }
  kbd {
    display: grid;
    place-items: center;
    min-width: 44px;
    height: 44px;
    padding: 0 14px;
    border-radius: 999px;
    background: var(--color-track);
    font-family: var(--font-mono);
    font-size: var(--text-row);
  }
  .mini--hero kbd {
    min-width: 52px;
    height: 52px;
    padding: 0 18px;
    font-size: var(--text-panel);
  }

  .words {
    margin: 0;
    overflow: hidden;
    font-size: 17px;
    line-height: 1.3;
    text-align: center;
    text-wrap: balance;
    white-space: normal;
  }
  .words s {
    color: var(--color-ink-3);
  }
  .mini--hero .words,
  .mini--hero .phrase {
    font-size: 24px;
  }

  .line {
    width: 46%;
    max-width: 220px;
    height: 5px;
    border-radius: 999px;
    background: var(--color-toggle-track);
  }
  .line--end {
    width: 28%;
    max-width: 130px;
  }
  .mini--claude {
    gap: 7px;
  }

  .wave {
    display: flex;
    align-items: center;
    gap: 3px;
    height: 64%;
  }
  .mini--transcribe {
    padding-top: 8px;
  }
  .wave i {
    width: 3px;
    border-radius: 999px;
    background: var(--color-ink);
  }
  @media (max-width: 799px) {
    .wave {
      gap: 2px;
    }
  }
  .mini--hero .wave {
    gap: 5px;
    height: 48%;
  }

  .ask {
    display: flex;
    gap: 10px;
    max-width: 100%;
    padding: 11px 18px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-track);
    font: 450 var(--text-secondary) var(--font-mono);
    transition: opacity var(--dur-move) ease;
  }
  .mini--hero .ask {
    padding: 15px 26px;
    font-size: 17px;
  }

  .mini--folders {
    gap: 0;
  }
  .folder {
    position: relative; /* the next one lies on it */
    width: 58%;
    max-width: 200px;
    padding: 7px 12px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-card);
    font-size: var(--text-row);
    text-align: center;
    text-overflow: ellipsis;
  }
  .folder + .folder {
    margin-top: -6px;
  }
  .folder:nth-last-child(3) {
    scale: 0.86;
  }
  .folder:nth-last-child(2) {
    scale: 0.93;
  }

  code {
    padding: 6px 10px;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font: 500 var(--text-row) var(--font-mono);
  }
  .mini--hero code {
    padding: 9px 16px;
    font-size: 18px;
  }
  .phrase {
    overflow: hidden;
    font-size: var(--text-row);
    text-overflow: ellipsis;
  }

  .mini--general {
    z-index: 2;
    align-items: stretch;
    gap: 6px;
    padding: 10px 10px 0;
  }
  .mini--hero.mini--general {
    gap: 8px;
    padding: 12px;
  }
  /* Samples of the two themes: their colours do not depend on the one in use. */
  .theme {
    flex: 1;
    border: 0;
    border-radius: 20px;
    font: inherit;
    font-size: 22px;
    font-weight: 650;
    transition: scale var(--dur-press) var(--ease-out);
  }
  .mini--hero .theme {
    border-radius: 24px;
    font-size: 32px;
  }
  .theme--light {
    background: #efefee;
    color: #222222;
  }
  .theme--dark {
    background: #111111;
    color: #ffffff;
  }

  .mini--about {
    gap: 12px;
  }
  .failed {
    color: var(--color-ink-2);
  }
</style>
