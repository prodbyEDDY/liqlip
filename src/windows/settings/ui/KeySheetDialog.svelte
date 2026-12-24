<script lang="ts">
  // The cheat sheets of the keys that cannot be changed: a dialog over the Keys page, one sheet
  // at a time (Linear's "Keyboard shortcuts" panel). Reference, not settings, so it is not a page.
  import Button from "$lib/components/Button.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { scrollFade } from "$lib/scrollFade";
  import KeySheet, { type KeyLine } from "./KeySheet.svelte";

  let { open = $bindable() }: { open: boolean } = $props();
  let el = $state<HTMLDialogElement>();
  let list = $state<HTMLElement>();
  let sheet = $state<"shelf" | "pick" | "editor">("shelf");
  const titleId = $props.id();
  const sheets = $derived((["shelf", "pick", "editor"] as const).map((v) => ({ value: v, label: t(`settings.hotkeys.sheet.${v}`) })));

  $effect(() => {
    if (!el || open === el.open) return;
    if (open) el.showModal();
    else el.close();
  });
  $effect(() => {
    void sheet;
    list?.scrollTo({ top: 0 });
  });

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

<dialog
  bind:this={el}
  class="dlg modal"
  aria-labelledby={titleId}
  oncancel={(e) => {
    e.preventDefault();
    open = false;
  }}
  onpointerdown={(e) => {
    if (e.target === el) open = false;
  }}
>
  <div class="in">
    <header class="head">
      <h2 class="title" id={titleId}>{t("settings.hotkeys.sheets")}</h2>
      <p class="desc">{t("settings.hotkeys.sheets.desc")}</p>
    </header>
    <SegmentedControl options={sheets} value={sheet} onChange={(v) => (sheet = v as typeof sheet)} ariaLabel={t("settings.hotkeys.sheets")} />
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scroller is reached with the keyboard) -->
    <div class="list" bind:this={list} use:scrollFade tabindex="0" role="region" aria-labelledby={titleId}>
      {#if sheet === "shelf"}
        <KeySheet lines={shelf} />
      {:else if sheet === "pick"}
        <KeySheet lines={pick} />
      {:else}
        <KeySheet caption={t("settings.shot.keys.tools")} lines={tools} />
        <KeySheet caption={t("settings.shot.keys.actions")} lines={actions} />
      {/if}
    </div>
    <footer class="foot"><Button variant="primary" size="sm" onclick={() => (open = false)}>{t("common.done")}</Button></footer>
  </div>
</dialog>

<style>
  /* Dialog geometry: r28 · pad 12 → the segments and the Done capsule are concentric. A press
     on the dialog itself is a press outside: the content fills it (padding is on .in). */
  .dlg {
    width: min(640px, calc(100vw - 32px));
    margin: auto; /* Tailwind preflight zeroes the UA centering margin */
    padding: 0;
    border: 0;
    border-radius: var(--r-dialog);
    corner-shape: squircle;
    background: var(--color-raised);
    color: var(--color-ink);
    box-shadow: var(--shadow-card-lg);
  }
  .in {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: min(600px, calc(100vh - 48px));
    padding: var(--pad-dialog);
  }
  .head {
    padding: 10px 8px 0;
  }
  .title {
    margin: 0;
    font-size: var(--text-panel);
    font-weight: 700;
    line-height: var(--text-panel--line-height);
  }
  .desc {
    margin: 2px 0 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .in > :global(.seg) {
    flex: 0 0 auto;
  }
  .list {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    border-radius: var(--r-dialog-in);
  }
  .list:focus-visible {
    outline-offset: -2px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
  }
</style>
