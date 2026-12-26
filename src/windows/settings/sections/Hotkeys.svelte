<script lang="ts">
  // Every key that can be changed, and the only place where it is: pages of the features show
  // what is set and lead here (`ui/KeysLink`). Fixed keys are in the cheat sheet, one button away.
  import Button from "$lib/components/Button.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationKeyStatus } from "$lib/ipc/commands";
  import Triggers from "../dictation/Triggers.svelte";
  import { HOTKEY_ACTIONS, SHOT_HOTKEY_ACTIONS, snippingConflict } from "../logic";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import { shotStatusStore } from "../shotStatus.svelte";
  import Group from "../ui/Group.svelte";
  import HotkeyRow from "../ui/HotkeyRow.svelte";
  import KeySheetDialog from "../ui/KeySheetDialog.svelte";
  import SnippingWarning from "../ui/SnippingWarning.svelte";

  const s = $derived(settings.value!);
  let sheets = $state(false);
  /** Without a key of the chosen service the edit keys do nothing: said once that is known. */
  let noKey = $state(false);
  $effect(() => {
    void dictationKeyStatus(settings.value!.dictation.polish.provider).then((k) => (noKey = !k.present)).catch(() => {});
  });

  // Conflicts that exist since startup show at the field as soon as the section opens.
  $effect(() => settings.watchConflicts());
  // Screenshot slots: registration errors from `shot_status` too (PrtSc vs the Snipping Tool).
  $effect(() => shotStatusStore.watch());
  const snipping = $derived(snippingConflict(shotStatusStore.snippingKey, s.hotkeys));

  $effect(() => {
    nav.tools = tools;
    return () => (nav.tools = null);
  });
</script>

{#snippet tools()}
  <Button variant="secondary" size="sm" aria-haspopup="dialog" onclick={() => (sheets = true)}>{t("settings.hotkeys.sheets")}</Button>
{/snippet}

<Group title={t("settings.cluster.clipboard")}>
  {#each HOTKEY_ACTIONS as action (action)}<HotkeyRow {action} />{/each}
</Group>

<Group title={t("settings.section.screenshot")}>
  {#if snipping}<SnippingWarning />{/if}
  {#each SHOT_HOTKEY_ACTIONS as action (action)}<HotkeyRow {action} />{/each}
</Group>

<Group title={t("settings.section.dictation")} desc={t(s.dictation.enabled ? "settings.dict.triggers.desc" : "settings.hotkeys.dictation.off")}>
  <Triggers />
  <HotkeyRow action="dictationLast" />
</Group>

<Group title={t("settings.dict.edit")} desc={t(s.dictation.enabled ? (noKey ? "settings.dict.edit.noKey" : "settings.dict.edit.keys.desc") : "settings.hotkeys.dictation.off")}>
  <Triggers field="editTriggers" />
</Group>

<KeySheetDialog bind:open={sheets} />
