<script lang="ts">
  // Every key in one place. The global shortcuts are the same rows as in Clipboard and
  // Screenshots (one setting behind both, so they cannot disagree); dictation keys have modes, so
  // they are shown here and changed in Dictation. Below — the cheat sheets, folded.
  import Button from "$lib/components/Button.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { triggerLabel } from "../dictation/dict.svelte";
  import { HOTKEY_ACTIONS, SHOT_HOTKEY_ACTIONS, snippingConflict } from "../logic";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import { shotStatusStore } from "../shotStatus.svelte";
  import Fold from "../ui/Fold.svelte";
  import Group from "../ui/Group.svelte";
  import HotkeyRow from "../ui/HotkeyRow.svelte";
  import KeySheet, { type KeyLine } from "../ui/KeySheet.svelte";
  import Row from "../ui/Row.svelte";
  import SnippingWarning from "../ui/SnippingWarning.svelte";

  const s = $derived(settings.value!);
  const triggers = $derived(s.dictation.triggers);

  // Conflicts that exist since startup show at the field as soon as the section opens.
  $effect(() => settings.watchConflicts());
  // Screenshot slots: registration errors from `shot_status` too (PrtSc vs the Snipping Tool).
  $effect(() => shotStatusStore.watch());
  const snipping = $derived(snippingConflict(shotStatusStore.snippingKey, s.hotkeys));

  // SPEC §3.5
  const SHELF: [string[][], string][] = [
    [[["@typing"]], "search"],
    [[["↑"], ["↓"], ["←"], ["→"]], "navigate"],
    [[["Home"], ["End"]], "homeEnd"],
    [[["PgUp"], ["PgDn"]], "page"],
    [[["Enter"]], "paste"],
    [[["Shift", "Enter"]], "pastePlain"],
    [[["Ctrl", "Enter"]], "copy"],
    [[["Alt", "Enter"]], "pasteKeep"],
    [[["Ctrl", "1…9"]], "pasteN"],
    [[["Space"], ["Ctrl", "Y"]], "preview"],
    [[["Ctrl", "K"], ["@rightClick"]], "actions"],
    [[["Ctrl", "D"]], "favorite"],
    [[["F2"]], "rename"],
    [[["Ctrl", "E"]], "edit"],
    [[["Ctrl", "P"]], "pin"],
    [[["Ctrl", "O"]], "open"],
    [[["Ctrl", "Shift", "O"]], "reveal"],
    [[["Delete"]], "delete"],
    [[["Ctrl", "Z"]], "undo"],
    [[["Ctrl", "A"]], "selectAll"],
    [[["Ctrl", "Space"]], "mark"],
    [[["Alt", "←↑→↓"]], "reorder"],
    [[["Ctrl", "Shift", "S"]], "stack"],
    [[["Ctrl", "Tab"], ["Ctrl", "Shift", "Tab"]], "pills"],
    [[["Alt", "1…9"]], "pillN"],
    [[["Ctrl", "F"]], "find"],
    [[["Ctrl", ","]], "settings"],
    [[["Esc"]], "escape"],
  ];
  // SPEC §9.2: while the area is being picked.
  const PICK: [string[][], TranslationKey][] = [
    [[["Enter"]], "capture.v12.keys.take"],
    [[["Ctrl"]], "capture.v12.keys.instant"],
    [[["Ctrl", "C"]], "capture.v12.keys.copy"],
    [[["F"]], "capture.hint.screen"],
    [[["R"]], "capture.hint.last"],
    [[["Shift"], ["Alt"]], "capture.v12.keys.shape"],
    [[["Alt"]], "capture.v12.keys.whole"],
    [[["Space"]], "capture.v12.keys.space"],
    [[["←↑→↓"]], "capture.v12.keys.arrows"],
    [[["C"]], "capture.v12.hint.color"],
    [[["M"]], "capture.v12.keys.magnifier"],
    [[["Esc"]], "common.cancel"],
  ];
  // SPEC §9.3: the editor.
  const TOOLS: [string[], string][] = [
    [["V"], "select"],
    [["A"], "arrow"],
    [["L"], "line"],
    [["R"], "rect"],
    [["E", "O"], "ellipse"],
    [["P", "D"], "pen"],
    [["H"], "marker"],
    [["T"], "text"],
    [["N"], "counter"],
    [["B"], "redact"],
    [["S"], "spotlight"],
    [["C"], "crop"],
    [["I"], "picker"],
  ];
  const ACTIONS: [string[][], string][] = [
    [[["Enter"]], "done"],
    [[["Esc"]], "escape"],
    [[["Ctrl", "C"]], "copy"],
    [[["Ctrl", "S"]], "save"],
    [[["Ctrl", "Shift", "S"]], "saveAs"],
    [[["Ctrl", "P"]], "pin"],
    [[["Ctrl", "Z"], ["Ctrl", "Shift", "Z"]], "undo"],
    [[["Ctrl"]], "move"],
    [[["←↑→↓"]], "frameMove"],
    [[["Alt", "←↑→↓"]], "frameSize"],
    [[["1…5"], ["["], ["]"]], "size"],
    [[["Shift", "1…8"]], "color"],
    [[["F"]], "fill"],
    [[["Space"]], "pan"],
    [[["?"]], "help"],
  ];

  const word = (k: string) => (k.startsWith("@") ? `@${t(`settings.keys.k.${k.slice(1)}` as TranslationKey)}` : k);
  const shelf = $derived<KeyLine[]>(
    SHELF.map(([chords, a]) => [chords.map((c) => c.map(word)), t(a === "pin" ? "settings.shot.keys.shelfPin" : (`settings.keys.a.${a}` as TranslationKey))]),
  );
  const pick = $derived<KeyLine[]>(PICK.map(([chords, key]) => [chords, t(key)]));
  const tools = $derived<KeyLine[]>(TOOLS.map(([keys, tool]) => [keys.map((k) => [k]), t(`settings.shot.keys.tool.${tool}` as TranslationKey)]));
  const actions = $derived<KeyLine[]>(ACTIONS.map(([chords, a]) => [chords, t(`settings.shot.keys.action.${a}` as TranslationKey)]));
</script>

<Group title={t("settings.section.clipboard")}>
  {#each HOTKEY_ACTIONS as action (action)}<HotkeyRow {action} />{/each}
</Group>

<Group title={t("settings.section.screenshot")}>
  {#if snipping}<SnippingWarning />{/if}
  {#each SHOT_HOTKEY_ACTIONS as action (action)}<HotkeyRow {action} />{/each}
</Group>

<Group title={t("settings.section.dictation")}>
  <Row label={t("settings.hotkeys.dictation")} desc={s.dictation.enabled ? null : t("settings.hotkeys.dictation.off")}>
    {#snippet control()}
      <span class="trig">
        {#each triggers as x (x.input)}<Kbd>{triggerLabel(x.input)}</Kbd>{:else}<span class="trig__none">{t("settings.hotkey.none")}</span>{/each}
      </span>
      <Button variant="secondary" size="sm" onclick={() => nav.go({ section: "dictation", tab: "main", label: "settings.dict.triggers" })}>{t("settings.hotkeys.dictation.change")}</Button>
    {/snippet}
  </Row>
  {#if s.dictation.enabled}<HotkeyRow action="dictationLast" />{/if}
</Group>

<Group title={t("settings.hotkeys.sheets")} desc={t("settings.hotkeys.sheets.desc")} bare>
  <Fold id="keys-shelf" title={t("settings.hotkeys.sheet.shelf")}><Group><KeySheet lines={shelf} /></Group></Fold>
  <Fold id="keys-pick" title={t("settings.hotkeys.sheet.pick")}><Group><KeySheet lines={pick} /></Group></Fold>
  <Fold id="keys-editor" title={t("settings.hotkeys.sheet.editor")}>
    <Group>
      <KeySheet caption={t("settings.shot.keys.tools")} lines={tools} />
      <KeySheet caption={t("settings.shot.keys.actions")} lines={actions} />
    </Group>
  </Fold>
</Group>

<style>
  .trig {
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }
  .trig__none {
    color: var(--color-ink-3);
    font-size: var(--text-row);
  }
</style>
