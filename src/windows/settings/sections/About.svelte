<script lang="ts">
  // About Liqlip: the mark, version, what goes to the network, updates, the log folder and the licenses — Liqlip's own and the third-party list (W2-D `public/licenses/`), shown inside
  // the window on demand (Tauri doesn't open target="_blank" links).
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Skeleton from "$lib/components/Skeleton.svelte";
  import { appInfo } from "$lib/ipc/commands";
  import type { AppMeta } from "$lib/ipc/types";
  import { t } from "$lib/i18n/index.svelte";
  import { openFolder } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import BrandMark from "../ui/BrandMark.svelte";
  import LicenseText from "../ui/LicenseText.svelte";
  import Updates from "./Updates.svelte";

  // THIRD-PARTY.txt points to heroicons.txt for the icons' MIT notice: show it here too.
  const LICENSES = [
    { key: "own", src: "licenses/LICENSE.txt" },
    { key: "third", src: "licenses/THIRD-PARTY.txt" },
    { key: "icons", src: "licenses/heroicons.txt" },
  ] as const;
  let openLicense = $state<(typeof LICENSES)[number]["key"] | null>(null);
  const licId = $props.id();

  let info = $state<AppMeta | null>(null);
  let status = $state<"loading" | "ready" | "error">("loading");

  async function load() {
    status = "loading";
    try {
      info = await appInfo();
      status = "ready";
    } catch {
      status = "error";
    }
  }
  $effect(() => {
    void load();
  });
</script>

<div class="hero squircle">
  <div class="mark squircle"><BrandMark size={36} /></div>
  <div class="hero__text">
    <div class="hero__name">Liqlip</div>
    <div class="hero__ver">
      {#if status === "loading"}
        <Skeleton width="90px" height="12px" />
      {:else if status === "error"}
        <span class="hero__err"><Ico name="warning" size={14} />{t("settings.about.error")}</span>
        <Button variant="ghost" size="sm" icon="refresh" onclick={load}>{t("common.retry")}</Button>
      {:else if info}
        <span class="selectable">{t("settings.about.version", { version: info.version })}</span>
      {/if}
    </div>
  </div>
</div>
<p class="local">{t("settings.about.local")}</p>

<Group>
  <Updates />
  <Row label={t("settings.about.logDir")} desc={t("settings.about.logDir.desc")}>
    {#snippet control()}
      <Button variant="secondary" size="sm" onclick={() => openFolder("logs")}>{t("common.open")}</Button>
    {/snippet}
  </Row>
</Group>

<Group title={t("settings.about.licenses")}>
  {#each LICENSES as lic (lic.key)}
    {@const open = openLicense === lic.key}
    <Row label={t(`settings.about.license.${lic.key}`)} desc={t(`settings.about.license.${lic.key}.desc`)}>
      {#snippet control()}
        <Button
          variant="secondary"
          size="sm"
          icon={open ? "chevronUp" : "chevronDown"}
          aria-expanded={open}
          aria-controls="{licId}-{lic.key}"
          onclick={() => (openLicense = open ? null : lic.key)}
        >
          {open ? t("settings.about.license.hide") : t("settings.about.license.show")}
        </Button>
      {/snippet}
      {#if open}
        <LicenseText src={lic.src} id="{licId}-{lic.key}" label={t(`settings.about.license.${lic.key}`)} {open} />
      {/if}
    </Row>
  {/each}
</Group>

<style>
  /* Hero tile: r16 · padding 16 → the 56 px mark sits 16 px in (≥ radius → scale radius). */
  .hero {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px;
    border-radius: var(--r-tile);
    background: var(--color-tile);
  }
  .mark {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 56px;
    border-radius: var(--radius-lg);
    background: var(--color-raised);
    box-shadow: var(--shadow-card);
  }
  .hero__text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .hero__name {
    font-size: var(--text-section);
    font-weight: 700;
  }
  .hero__ver {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    color: var(--color-ink-3);
    font-family: var(--font-mono);
    font-size: var(--text-secondary);
  }
  .hero__err {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-family: var(--font-sans);
  }
  .local {
    max-width: 62ch;
    margin: 12px 4px 20px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.55;
    text-wrap: pretty;
  }
</style>
