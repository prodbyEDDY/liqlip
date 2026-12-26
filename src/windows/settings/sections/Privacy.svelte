<script lang="ts">
  // Privacy (SPEC §2.4): what never gets into the history — passwords by the marks of password
  // managers, card numbers and keys, and everything from chosen apps (picked from running ones or
  // an .exe, never typed). Last, the one thing Liqlip counts: its installs (ARCHITECTURE §20).
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { sameExe } from "../logic";
  import { settings } from "../settings.svelte";
  import ExeList from "../ui/ExeList.svelte";
  import Group from "../ui/Group.svelte";
  import MacAccess from "../ui/MacAccess.svelte";
  import Row from "../ui/Row.svelte";

  const pv = $derived(settings.value!.privacy);
</script>

<Group title={t("settings.privacy.never")}>
  {#each ["respectMarkers", "secretPatterns"] as const as key (key)}
    <Row
      label={t(`settings.privacy.${key}`)}
      desc={t(`settings.privacy.${key}.desc`)}
      note={key === "respectMarkers" && !pv.respectMarkers ? t("settings.privacy.respectMarkers.off") : null}
      error={settings.message(`privacy.${key}`)}
    >
      {#snippet control(ids)}
        <Toggle describedby={ids.describedby} checked={pv[key]} onChange={(v) => settings.set(`privacy.${key}`, v)} ariaLabel={t(`settings.privacy.${key}`)} />
      {/snippet}
    </Row>
  {/each}
</Group>

<Group title={t("settings.privacy.apps")}>
  <Row label={t("settings.privacy.ignored")} desc={t("settings.privacy.ignored.desc")} error={settings.message("privacy.ignoredApps")} stack>
    {#snippet control()}
      <ExeList
        items={pv.ignoredApps}
        label={t("settings.privacy.ignored")}
        onAdd={(exe) => settings.set("privacy.ignoredApps", [...pv.ignoredApps, exe])}
        onRemove={(exe) => settings.set("privacy.ignoredApps", pv.ignoredApps.filter((x) => !sameExe(x, exe)))}
      />
    {/snippet}
  </Row>
</Group>

<Group title={t("settings.privacy.count.group")}>
  <Row label={t("settings.privacy.count")} desc={t("settings.privacy.count.desc")} error={settings.message("privacy.countInstall")}>
    {#snippet control(ids)}
      <Toggle describedby={ids.describedby} checked={pv.countInstall} onChange={(v) => settings.set("privacy.countInstall", v)} ariaLabel={t("settings.privacy.count")} />
    {/snippet}
  </Row>
</Group>

<MacAccess need={["accessibility", "screen", "microphone"]} title={t("settings.access.title")} />
