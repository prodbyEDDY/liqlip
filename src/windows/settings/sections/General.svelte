<script lang="ts">
  // General (SPEC §4): autostart, language, theme; then the data on this computer — backup, the
  // Liquid Tools import (only when there is something to import) and the data folder.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { openFolder } from "../ui.svelte";
  import { comboLabel } from "../logic";
  import { settings } from "../settings.svelte";
  import Group from "../ui/Group.svelte";
  import MacAccess from "../ui/MacAccess.svelte";
  import Row from "../ui/Row.svelte";
  import Backup from "./Backup.svelte";

  const s = $derived(settings.value!);
  // No shortcut set → don't promise one.
  const autostartDesc = $derived(
    s.hotkeys.summon
      ? t("settings.general.autostart.desc", { hotkey: comboLabel(s.hotkeys.summon) })
      : t("settings.general.autostart.descNoHotkey"),
  );

  // Language names are written in their own language (never translated).
  const languages = $derived([
    { value: "system", label: t("settings.general.language.system") },
    { value: "en", label: "English" },
    { value: "ru", label: "Русский" },
  ]);
  const themes = $derived([
    { value: "system", label: t("settings.general.theme.system") },
    { value: "light", label: t("settings.general.theme.light") },
    { value: "dark", label: t("settings.general.theme.dark") },
  ]);
</script>

<MacAccess need={["accessibility"]} missing />

<Group>
  <Row label={t("settings.general.autostart")} desc={autostartDesc} error={settings.message("general.autostart")}>
    {#snippet control(ids)}
      <Toggle
        describedby={ids.describedby}
        checked={s.general.autostart}
        onChange={(v) => settings.set("general.autostart", v)}
        ariaLabel={t("settings.general.autostart")}
      />
    {/snippet}
  </Row>
  <Row label={t("settings.general.theme")} error={settings.message("general.theme")}>
    {#snippet control(ids)}
      <SegmentedControl
        describedby={ids.describedby}
        options={themes}
        value={s.general.theme}
        onChange={(v) => settings.set("general.theme", v)}
        ariaLabel={t("settings.general.theme")}
        full={false}
      />
    {/snippet}
  </Row>
  <Row label={t("settings.general.language")} error={settings.message("general.language")}>
    {#snippet control(ids)}
      <Dropdown
        describedby={ids.describedby}
        options={languages}
        value={s.general.language}
        onChange={(v) => settings.set("general.language", v)}
        ariaLabel={t("settings.general.language")}
      />
    {/snippet}
  </Row>
</Group>

<Group title={t("settings.general.data")}>
  <Backup />
  <Row label={t("settings.about.dataDir")} desc={t("settings.about.dataDir.desc")}>
    {#snippet control()}
      <Button variant="secondary" size="sm" onclick={() => openFolder("data")}>{t("common.open")}</Button>
    {/snippet}
  </Row>
</Group>
