<script lang="ts">
  // Dictation → Claude: apps where the text should come out differently (a chat, a mail client, a
  // terminal without Claude). Everything else follows the style chosen above.
  import Dropdown from "$lib/components/Dropdown.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import type { AppPreset, PolishPreset } from "$lib/ipc/types";
  import { appDirectory } from "../apps.svelte";
  import { sameExe } from "../logic";
  import { settings } from "../settings.svelte";
  import ExeList from "../ui/ExeList.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";
  import { PRESETS } from "./logic";

  const OFF = "off";
  const p = $derived(settings.value!.dictation.polish);
  const options = $derived([
    ...PRESETS.map((v) => ({ value: v as string, label: t(`settings.dict.claude.preset.${v}`) })),
    { value: OFF, label: t("settings.dict.claude.apps.off") },
  ]);

  function save(next: AppPreset[]) {
    // Rows are reactive proxies; the settings queue takes plain data.
    settings.set("dictation.polish.apps", $state.snapshot(next));
  }
  const presetOf = (exe: string) => p.apps.find((a) => sameExe(a.exe, exe))?.preset ?? OFF;
  function setPreset(exe: string, v: string) {
    const preset = v === OFF ? null : (v as PolishPreset);
    save(p.apps.map((a) => (sameExe(a.exe, exe) ? { ...a, preset } : a)));
  }
  /** A new app starts with a style that differs from the general one, or adding it does nothing. */
  const first = $derived<PolishPreset>(p.preset === "message" ? "formal" : "message");
  const needsPrompt = $derived(!p.prompt.trim() && p.apps.some((a) => a.preset === "custom"));
</script>

<Group>
  <Row
    label={t("settings.dict.claude.apps")}
    desc={t("settings.dict.claude.apps.desc")}
    error={settings.message("dictation.polish.apps")}
    note={needsPrompt ? t("settings.dict.claude.prompt.empty") : null}
    stack
  >
    {#snippet control(ids)}
      <ExeList
        items={p.apps.map((a) => a.exe)}
        label={t("settings.dict.claude.apps")}
        onAdd={(exe) => save([...p.apps, { exe, preset: first }])}
        onRemove={(exe) => save(p.apps.filter((a) => !sameExe(a.exe, exe)))}
      >
        {#snippet trailing(exe)}
          <Dropdown
            describedby={ids.describedby}
            {options}
            value={presetOf(exe)}
            onChange={(v) => setPreset(exe, v)}
            ariaLabel={t("settings.dict.claude.apps.style", { app: appDirectory.look(exe).name })}
          />
        {/snippet}
      </ExeList>
    {/snippet}
  </Row>
</Group>
