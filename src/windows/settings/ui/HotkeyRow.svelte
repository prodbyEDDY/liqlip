<script lang="ts" module>
  import type { CaptureSession } from "$lib/hotkeyCapture";
  // One recording at a time across the window.
  let active: { session: CaptureSession; cancel: (refocus?: boolean) => void } | null = null;
</script>

<script lang="ts">
  // A global shortcut: click the keys to record (native `hotkey_record_*` +
  // `hotkeys:captured` in Tauri, window listeners in a browser — `startHotkeyCapture`),
  // reset to the default, or remove. Front-side checks (duplicate within Liqlip, typing key
  // without Ctrl/Alt/Win, modifiers only) run before `settings_set`; conflicts with other
  // apps come back from the backend as `hotkeys.<action>: taken`.
  import { onDestroy } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import { startHotkeyCapture } from "$lib/hotkeyCapture";
  import { t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { comboKeys, comboLabel, fieldErrorKey, HOTKEY_DEFAULTS, hotkeyDescKey, hotkeyIssue, hotkeyLabelKey, hotkeySuggestions, SHOT_HOTKEY_ACTIONS, type HotkeyAction } from "../logic";
  import { settings } from "../settings.svelte";
  import { shotStatusStore } from "../shotStatus.svelte";
  import Row from "./Row.svelte";

  interface Props {
    action: HotkeyAction;
    /** Onboarding: the step explains the key itself and is about choosing one, so there is no
     *  explanation and no "remove". */
    compact?: boolean;
    /** Called after a chord is committed (onboarding re-checks). */
    onChange?: (combo: string) => void;
  }
  let { action, compact = false, onChange }: Props = $props();

  let recording = $state(false);
  let localError = $state<string | null>(null);
  /** The chord last sent from this row (a rejected attempt reverts to the old value). */
  let attempted = $state<string | null>(null);
  /** Chords the engine refused from this row (not offered again as suggestions). */
  let refused = $state<string[]>([]);
  let button = $state<HTMLButtonElement>();

  const label = $derived(t(hotkeyLabelKey(action)));
  const descKey = $derived(compact ? null : hotkeyDescKey(action));
  const value = $derived(settings.value?.hotkeys[action] ?? "");
  const keys = $derived(comboKeys(value).map(display));
  const def = $derived(HOTKEY_DEFAULTS[action]);
  // A screenshot slot also hears from `shot_status` (W6-F): PrtSc held by the Snipping Tool is
  // known there at once, before any settings_set re-check reports it.
  const shot = $derived((SHOT_HOTKEY_ACTIONS as readonly string[]).includes(action));
  const settingsCode = $derived(settings.error(`hotkeys.${action}`)?.code);
  const statusCode = $derived(shot && !settingsCode ? (shotStatusStore.hotkeyErrors.find((e) => e.field === `hotkeys.${action}`)?.code ?? null) : null);
  const taken = $derived(!localError && (settingsCode ?? statusCode) === "taken");
  // A new chord from this row was refused (the old value stays): name it in the message.
  const rejected = $derived(taken && attempted !== null && attempted !== value ? attempted : null);
  const error = $derived(
    localError ??
      (rejected
        ? t("settings.hotkey.takenCombo", { combo: comboLabel(rejected) })
        : (settings.message(`hotkeys.${action}`) ?? (statusCode ? t(fieldErrorKey(`hotkeys.${action}`, statusCode) as TranslationKey) : null))),
  );
  // The current binding itself is taken (not a rejected new attempt): the engine keeps
  // retrying every 30 s, so say that it will start working on its own.
  // (Not for PrtSc while Windows gives it to the Snipping Tool: only a Windows setting frees it,
  // and the warning above the row has said so — here only the free shortcuts are left to offer.)
  const snipping = $derived(taken && !rejected && shot && shotStatusStore.snippingKey && value.trim() === "PrtSc");
  const retrying = $derived(taken && !rejected && !snipping);
  // SPEC §4: a conflict gets a clear error AND a suggestion — free chords, one click each.
  const suggestions = $derived(
    taken && settings.value ? hotkeySuggestions(action, settings.value.hotkeys, rejected ? [...refused, rejected] : refused) : [],
  );

  $effect(() => {
    if (rejected && !refused.includes(rejected)) refused = [...refused, rejected];
  });

  /** Windows calls the Super key "Win". */
  function display(k: string): string {
    return k === "Super" ? "Win" : k;
  }

  // Clicking anywhere else cancels a recording (the usual Windows expectation); mouse
  // buttons are never recorded here, so a click can't be a chord.
  function onOutside(e: PointerEvent) {
    if (button && !button.contains(e.target as Node)) cancel(false);
  }

  function stop() {
    if (active?.cancel === cancel) {
      active.session.stop();
      active = null;
    }
    recording = false;
    window.removeEventListener("pointerdown", onOutside, true);
  }

  function cancel(refocus = true) {
    stop();
    if (refocus) button?.focus();
  }

  function start() {
    active?.cancel(false);
    localError = null;
    recording = true;
    const session = startHotkeyCapture({ onCommit: commit, onCancel: cancel });
    active = { session, cancel };
    window.addEventListener("pointerdown", onOutside, true);
  }

  function commit(combo: string) {
    stop();
    button?.focus();
    apply(combo);
  }

  function apply(combo: string) {
    const hk = settings.value?.hotkeys;
    if (!hk) return;
    const issue = hotkeyIssue(combo, action, hk);
    if (issue) {
      settings.clearError(`hotkeys.${action}`);
      localError =
        issue.kind === "duplicate"
          ? t("settings.hotkey.duplicate", { combo: comboLabel(combo), action: t(hotkeyLabelKey(issue.other)) })
          : issue.kind === "needsKey"
            ? t("settings.hotkey.needsKey")
            : t("settings.hotkey.needsModifier");
      return;
    }
    localError = null;
    if (combo === hk[action]) {
      settings.clearError(`hotkeys.${action}`);
      onChange?.(combo);
      return;
    }
    attempted = combo;
    settings.set(`hotkeys.${action}`, combo);
    onChange?.(combo);
    // The screenshot status was about the old chord: ask again once the change is saved.
    if (shot) void settings.idle().then(() => shotStatusStore.refresh());
  }

  onDestroy(stop);
</script>

<Row {label} desc={descKey ? t(descKey) : null} error={snipping ? null : error} note={retrying ? t("settings.hotkey.retryNote") : null}>
  {#snippet control()}
    <div class="tools">
      {#if def && value !== def}
        <button
          type="button"
          class="tool"
          aria-label={t("settings.hotkey.reset", { combo: comboLabel(def) })}
          title={t("settings.hotkey.reset", { combo: comboLabel(def) })}
          onclick={() => apply(def)}
        >
          <Ico name="undo" size={14} />
        </button>
      {/if}
      {#if value && !compact}
        <button
          type="button"
          class="tool"
          aria-label={t("settings.hotkey.clear")}
          title={t("settings.hotkey.clear")}
          onclick={() => apply("")}
        >
          <Ico name="x" size={14} />
        </button>
      {/if}
    </div>
    <button
      type="button"
      class="cap"
      class:cap--rec={recording}
      bind:this={button}
      data-hotkey={action}
      aria-label={t("settings.hotkey.change", { action: label })}
      aria-pressed={recording}
      onclick={() => (recording ? cancel() : start())}
    >
      {#if recording}
        <span class="cap__rec">{t("settings.hotkey.recording")}</span>
        <span class="cap__hint">{t("settings.hotkey.recordingHint")}</span>
      {:else if keys.length > 0}
        <span class="cap__keys">
          {#each keys as k, i (k + i)}
            {#if i > 0}<span class="cap__plus">+</span>{/if}
            <Kbd>{k}</Kbd>
          {/each}
        </span>
      {:else}
        <span class="cap__none">{t("settings.hotkey.none")}</span>
      {/if}
    </button>
  {/snippet}
  {#snippet footer()}
    {#if suggestions.length > 0}
      <div class="suggest">
        <span class="suggest__label">{t("settings.hotkey.suggest")}</span>
        {#each suggestions as combo (combo)}
          <button
            type="button"
            class="chip"
            aria-label={t("settings.hotkey.useSuggestion", { combo: comboLabel(combo) })}
            onclick={() => apply(combo)}
          >
            {#each comboKeys(combo).map(display) as k, i (k + i)}
              {#if i > 0}<span class="chip__plus">+</span>{/if}<Kbd size="sm">{k}</Kbd>
            {/each}
          </button>
        {/each}
      </div>
    {/if}
  {/snippet}
</Row>

<style>
  /* The chord: a 36 px capsule of keycaps (24 px capsules inset 6 px — concentric). While
     recording it inverts to ink so the state is unmistakable without a ring. */
  .cap {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-width: 168px;
    height: var(--h-lg);
    padding: 0 6px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    transition: var(--tr-control);
  }
  .cap:hover {
    background: var(--color-hover);
  }
  .cap:active {
    background: var(--color-selected);
  }
  .cap--rec,
  .cap--rec:hover {
    padding: 0 16px;
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .cap__keys {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .cap__keys :global(.kbd) {
    background: var(--color-raised);
    color: var(--color-ink);
    font-weight: 600;
    box-shadow: var(--shadow-on-lift);
  }
  .cap__plus {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .cap__none {
    padding: 0 10px;
    color: var(--color-ink-3);
    font-size: var(--text-row);
  }
  /* ink-3 on the hover wash dips under 4.5:1; the placeholder darkens with its capsule. */
  .cap:hover .cap__none {
    color: var(--color-ink-2);
  }
  /* Suggested chords: 32 px capsules of 20 px keycaps inset 6 px (concentric), the control
     wash of the tile like any other button. */
  .suggest {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .suggest__label {
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--h-md);
    padding: 0 6px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    transition: var(--tr-control);
  }
  .chip:hover {
    background: var(--color-hover);
  }
  .chip:active {
    background: var(--color-selected);
  }
  .chip :global(.kbd) {
    background: var(--color-raised);
    color: var(--color-ink);
    font-weight: 600;
    box-shadow: var(--shadow-on-lift);
  }
  .chip__plus {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .cap__rec {
    font-size: var(--text-secondary);
    font-weight: 600;
    line-height: 1.2;
    animation: pulse var(--dur-pulse) ease-in-out infinite;
  }
  .cap__hint {
    color: color-mix(in srgb, var(--color-paper) 70%, transparent);
    font-size: var(--text-meta);
    line-height: 1.2;
  }
  /* On the inner side of the capsule, so that capsules end where every other control ends. */
  .tools {
    display: inline-flex;
    gap: 2px;
    opacity: 0;
    transition: opacity var(--dur-press) ease;
  }
  :global(.row:hover) > :global(.row__main) .tools,
  :global(.row:focus-within) > :global(.row__main) .tools {
    opacity: 1;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--h-md);
    height: var(--h-md);
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-3);
    transition: var(--tr-control);
  }
  .tool:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .tool:active {
    background: var(--color-hover);
  }
</style>
