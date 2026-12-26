<script lang="ts">
  // About Liqlip (the mark and the version are the head of the page, `home/Mini`): what goes to the network, updates, the log folder and the licenses — Liqlip's own and the third-party list (W2-D `public/licenses/`), shown inside
  // the window on demand (Tauri doesn't open target="_blank" links).
  import Button from "$lib/components/Button.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { openFolder } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import LinkRow from "../ui/LinkRow.svelte";
  import Row from "../ui/Row.svelte";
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
</script>

<Group>
  <LinkRow label={t("settings.about.network")} desc={t("settings.about.network.desc")} to={{ section: "privacy" }} />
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
