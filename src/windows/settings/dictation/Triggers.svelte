<script lang="ts">
  // The keys that start a dictation (or, `field="editTriggers"`, change the selected text): a list (key · mode · remove) and "Add a key". Adding records
  // the press (`dictation_trigger_record` → `dictation:trigger_captured`) and offers one-click
  // chips for keys a person may not have under the fingers (mouse buttons, F13) — only then, so
  // that at rest there is nothing but the keys in use.
  import { onDestroy, tick } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Kbd from "$lib/components/Kbd.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationTriggerRecord } from "$lib/ipc/commands";
  import { onDictationTriggerCaptured } from "$lib/ipc/events";
  import type { TriggerMode } from "$lib/ipc/types";
  import { hotkeyLabelKey } from "../logic";
  import { settings } from "../settings.svelte";
  import { saveList, triggerLabel as label } from "./dict.svelte";
  import { QUICK_TRIGGERS, triggerIssue, triggerParts, TRIGGERS_MAX } from "./logic";

  let { field = "triggers" }: { field?: "triggers" | "editTriggers" } = $props();
  const edit = $derived(field === "editTriggers");
  const list = $derived(settings.value!.dictation[field]);
  /** A key starts one thing, so the other list is off limits. */
  const other = $derived(settings.value!.dictation[edit ? "triggers" : "editTriggers"]);
  const quick = $derived(QUICK_TRIGGERS.filter((q) => ![...list, ...other].some((x) => x.input === q)));
  const full = $derived(list.length >= TRIGGERS_MAX);
  let recording = $state(false);
  let localError = $state<string | null>(null);
  let adding = $state(false);
  let recEl = $state<HTMLButtonElement>();
  let addEl = $state<HTMLElement>();
  const error = $derived(localError ?? settings.message(`dictation.${field}`));

  const modes = $derived((["auto", "hold", "toggle"] as TriggerMode[]).map((v) => ({ value: v, label: t(`settings.dict.mode.${v}`) })));

  $effect(() => {
    const off = onDictationTriggerCaptured(({ input }) => {
      if (!recording) return;
      stop(true);
      if (input) add(input);
      else adding = false;
    });
    return () => void off.then((f) => f());
  });

  async function start() {
    localError = null;
    adding = true;
    settings.clearError(`dictation.${field}`);
    recording = true;
    await tick();
    recEl?.focus();
    try {
      await dictationTriggerRecord(true);
    } catch {
      stop(true);
      localError = t("settings.dict.trigger.recordFailed");
    }
  }

  function stop(refocus = false) {
    if (!recording) return;
    recording = false;
    void dictationTriggerRecord(false).catch(() => {});
    if (refocus) void tick().then(() => recEl?.focus());
  }

  // While recording the keys belong to the recorder: Space / Enter must not press the button.
  function onKey(e: KeyboardEvent) {
    if (recording) e.preventDefault();
  }
  // A press on a chip ends the recording too, but the panel stays, so the chip still gets its click.
  function onOutside(e: PointerEvent) {
    if (!adding || e.button !== 0 || recEl?.contains(e.target as Node)) return;
    stop();
    if (!addEl?.contains(e.target as Node)) adding = false;
  }
  onDestroy(() => stop());

  function add(input: string) {
    settings.clearError(`dictation.${field}`);
    const issue = triggerIssue(input, list, settings.value!.hotkeys, other);
    localError = !issue
      ? null
      : issue.kind === "hotkey"
        ? t("settings.dict.trigger.issue.hotkey", { key: label(input), action: t(hotkeyLabelKey(issue.action)) })
        : issue.kind === "other"
          ? t(edit ? "settings.dict.trigger.issue.dictation" : "settings.dict.trigger.issue.edit", { key: label(input) })
          : t(`settings.dict.trigger.issue.${issue.kind}`, { key: label(input) });
    if (issue) return;
    adding = false;
    saveList(field, [...list, { input, mode: edit ? "hold" : "auto" }]);
  }
  function setMode(i: number, mode: string) {
    saveList(field, list.map((x, k) => (k === i ? { ...x, mode: mode as TriggerMode } : x)));
  }
  async function remove(i: number) {
    localError = null;
    saveList(field, list.filter((_, k) => k !== i));
    await tick();
    recEl?.focus();
  }
</script>

<svelte:window onkeydowncapture={onKey} onkeyupcapture={onKey} onpointerdowncapture={onOutside} onblur={() => stop()} />

<div class="trig">
  {#if list.length === 0}
    <p class="none">{t(edit ? "settings.dict.edit.none" : "settings.dict.trigger.none")}</p>
  {:else}
    <ul class="list" aria-label={t(edit ? "settings.dict.edit" : "settings.dict.triggers")}>
      {#each list as x, i (x.input)}
        <li class="item">
          <div class="item__line">
            <span class="keys">
              {#each triggerParts(x.input) as p, k (k)}
                {#if k > 0}<span class="plus">+</span>{/if}<Kbd>{"key" in p ? t(p.key) : p.text}</Kbd>
              {/each}
            </span>
            <div class="item__mode">
              <SegmentedControl options={modes} value={x.mode} onChange={(v) => setMode(i, v)} ariaLabel={t("settings.dict.mode.label", { key: label(x.input) })} full={false} />
              <Button variant="ghost" size="sm" icon="x" aria-label={t("settings.dict.trigger.remove", { key: label(x.input) })} title={t("settings.dict.trigger.remove", { key: label(x.input) })} onclick={() => remove(i)} />
            </div>
          </div>
          <!-- Keys that work alike share one explanation, under the last of them. -->
          {#if list[i + 1]?.mode !== x.mode}<p class="item__desc">{t(`settings.dict.mode.${x.mode}.desc`)}</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if error}<div class="err squircle" role="alert"><Ico name="warning" size={14} /><span>{error}</span></div>{/if}

  <div class="add" bind:this={addEl}>
    <button type="button" class="rec" class:rec--on={recording} bind:this={recEl} aria-pressed={recording} disabled={full} onclick={() => (recording ? (stop(), (adding = false)) : start())}>
      <Ico name={recording ? "keyboard" : "plus"} size={14} />
      <span aria-live="polite">{t(recording ? "settings.dict.trigger.recording" : "settings.dict.trigger.record")}</span>
    </button>
    {#if adding}
      {#if quick.length > 0}
        <div class="quick reveal" role="group" aria-label={t("settings.dict.trigger.quick")}>
          <span class="quick__label">{t("settings.dict.trigger.quick")}</span>
          {#each quick as q (q)}
            <button type="button" class="chip" aria-label={t("settings.dict.trigger.add", { key: label(q) })} onclick={() => add(q)}>{label(q)}</button>
          {/each}
        </div>
      {/if}
      <p class="hint">{t("settings.dict.trigger.mx")}</p>
    {/if}
  </div>
</div>

<style>
  .trig {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 10px 12px 12px;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item__line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
  }
  /* The same capsule of raised keycaps as in Hotkeys (32 px, keycaps inset 4 px). */
  .keys {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 32px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--color-track);
  }
  .keys :global(.kbd) {
    padding: 0 10px;
    background: var(--color-raised);
    color: var(--color-ink);
    font-weight: 600;
    box-shadow: var(--shadow-on-lift);
  }
  .plus {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .item__mode {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    margin-left: auto;
  }
  .item__desc {
    margin: 6px 0 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  .none {
    margin: 0;
    color: var(--color-ink-2);
    font-size: var(--text-row);
  }
  .add {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .quick__label {
    margin-right: 4px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
  }
  .rec,
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--h-md);
    padding: 0 13px 0 10px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .chip {
    padding: 0 13px;
  }
  .rec:hover:not(:disabled),
  .chip:hover {
    background: var(--color-hover);
  }
  .rec:active:not(:disabled),
  .chip:active {
    background: var(--color-selected);
  }
  .rec:disabled {
    opacity: 0.45;
  }
  .rec--on,
  .rec--on:hover:not(:disabled) {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .hint {
    margin: 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  .err {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--color-track);
    font-size: var(--text-secondary);
    font-weight: 600;
    line-height: var(--text-secondary--line-height);
  }
  .err :global(.ico) {
    margin-top: 2px;
  }
</style>
