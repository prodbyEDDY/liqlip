<script lang="ts">
  // Dictation → clean-up through an AI service, the optional cloud step (the file and its i18n keys are
  // named after the first of them). Order follows the task: what leaves the computer → the service → its key → on → what to do with the text → see it on an example. Without a key
  // there is nothing to set yet, only the example of what it does. The key goes straight to Rust
  // (DPAPI); this page only ever knows its last four characters. Every service keeps a key of its own.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import Skeleton from "$lib/components/Skeleton.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { untrack } from "svelte";
  import { getLocale, t, type TranslationKey } from "$lib/i18n/index.svelte";
  import { clipboardText, dictationKeyClear, dictationKeySet, dictationKeyStatus, dictationKeyTest, dictationPolishTest, textCopy } from "$lib/ipc/commands";
  import type { ApiKeyStatus, DictationEditResult, PolishPreset, PolishProvider } from "$lib/ipc/types";
  import { withCurrent } from "../logic";
  import { settings } from "../settings.svelte";
  import { dialogs, toasts } from "../ui.svelte";
  import Fold from "../ui/Fold.svelte";
  import Group from "../ui/Group.svelte";
  import KeysLink from "../ui/KeysLink.svelte";
  import Row from "../ui/Row.svelte";
  import AppStyles from "./AppStyles.svelte";
  import { langTitle } from "./dict.svelte";
  import { keyLooksValid, polishErrorKey, PRESETS, PROMPT_MAX, SERVICES, triggerParts } from "./logic";

  const p = $derived(settings.value!.dictation.polish);
  const uid = $props.id();

  // ── the service ──
  const provider = $derived(p.provider);
  const service = $derived(SERVICES[provider]);
  const company = $derived(service.company);
  const services = Object.entries(SERVICES).map(([value, s]) => ({ value, label: s.name }));

  const results = $derived((["replace", "show"] as DictationEditResult[]).map((v) => ({ value: v, label: t(`settings.dict.editResult.${v}`) })));

  // ── the key ──
  let key = $state<ApiKeyStatus | null>(null);
  let keyLoad = $state<"loading" | "ready" | "error">("loading");
  let draft = $state("");
  let editing = $state(false);
  let saving = $state(false);
  let check = $state<"idle" | "running" | "ok">("idle");
  let keyError = $state<TranslationKey | null>(null);
  const hasKey = $derived(!!key?.present);
  /** Known to be missing: nothing is sent, whatever the switch was left at. */
  const noKey = $derived(keyLoad === "ready" && !hasKey);

  async function loadKey() {
    const of = provider;
    keyLoad = "loading";
    try {
      const status = await dictationKeyStatus(of);
      if (of !== provider) return;
      key = status;
      keyLoad = "ready";
    } catch {
      if (of === provider) keyLoad = "error";
    }
  }
  // Another service: its own key, and nothing left of what was said about the last one.
  $effect(() => {
    void provider;
    untrack(() => {
      key = null;
      draft = "";
      editing = false;
      check = "idle";
      keyError = null;
      output = null;
      testError = null;
      void loadKey();
    });
  });

  async function paste() {
    keyError = null;
    try {
      draft = ((await clipboardText()) ?? "").trim();
      if (!draft) keyError = "settings.dict.claude.key.clipboardEmpty";
    } catch {
      keyError = "settings.dict.claude.key.clipboardEmpty";
    }
  }
  async function saveKey() {
    if (saving || !draft.trim()) return;
    if (!keyLooksValid(draft)) {
      keyError = "settings.dict.claude.key.malformed";
      return;
    }
    const of = provider;
    saving = true;
    keyError = null;
    try {
      const status = await dictationKeySet(of, draft.trim());
      if (of !== provider) return;
      key = status;
      draft = "";
      editing = false;
      void testKey();
    } catch {
      if (of === provider) keyError = "settings.dict.claude.key.saveFailed";
    } finally {
      saving = false;
    }
  }
  async function testKey() {
    const of = provider;
    check = "running";
    keyError = null;
    try {
      await dictationKeyTest(of);
      if (of === provider) check = "ok";
    } catch (e) {
      if (of !== provider) return;
      check = "idle";
      keyError = polishErrorKey(e);
    }
  }
  async function deleteKey() {
    const of = provider;
    const ok = await dialogs.confirm({ title: t("settings.dict.claude.key.deleteTitle", { company }), body: t("settings.dict.claude.key.deleteBody", { company }), confirm: t("common.delete"), danger: true });
    if (!ok) return;
    try {
      await dictationKeyClear(of);
      key = { present: false, hint: "" };
      check = "idle";
      keyError = null;
      if (p.enabled) settings.set("dictation.polish.enabled", false);
    } catch {
      keyError = "settings.dict.claude.key.deleteFailed";
    }
  }
  function onKeyInput(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      void saveKey();
    } else if (e.key === "Escape" && (editing || draft)) {
      e.preventDefault();
      e.stopPropagation();
      draft = "";
      editing = false;
      keyError = null;
    }
  }
  async function copyConsole() {
    try {
      await textCopy(`https://${service.keysUrl}`);
      toasts.show({ message: t("settings.dict.linkCopied"), icon: "check" });
    } catch {
      toasts.show({ message: t("settings.dict.linkFailed"), icon: "warning" });
    }
  }

  // ── presets ──
  /** The target language matters as soon as anything is translated. */
  const used = (v: PolishPreset) => p.preset === v || p.apps.some((a) => a.preset === v);
  let presetEls = $state<HTMLButtonElement[]>([]);
  function onPresetKey(e: KeyboardEvent) {
    const step = e.key === "ArrowDown" || e.key === "ArrowRight" ? 1 : e.key === "ArrowUp" || e.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const n = (PRESETS.indexOf(p.preset) + step + PRESETS.length) % PRESETS.length;
    settings.set("dictation.polish.preset", PRESETS[n]);
    presetEls[n]?.focus();
  }

  const targets = $derived(
    withCurrent(
      ["en", "ru", "de", "fr", "es", "it", "pt", "pl", "uk", "tr", "zh", "ja", "ko", "ar"].map((c) => ({ value: c, label: langTitle(c) })),
      p.translateTo,
      langTitle,
    ),
  );
  const timeouts = $derived(withCurrent([4, 6, 8, 12, 20, 30].map((n) => ({ value: String(n), label: t("settings.dict.seconds", { n }) })), String(p.timeoutSec), (n) => t("settings.dict.seconds", { n })));
  const minWords = $derived(
    withCurrent(
      [0, 3, 4, 6, 10].map((n) => ({ value: String(n), label: n === 0 ? t("settings.dict.claude.minWords.all") : t("settings.dict.claude.minWords.n", { n }) })),
      String(p.minWords),
      (n) => t("settings.dict.claude.minWords.n", { n }),
    ),
  );

  // ── own instructions: a local draft, saved after a pause and on blur ──
  let prompt = $state("");
  let typing = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const saved = p.prompt;
    untrack(() => {
      if (!typing) prompt = saved;
    });
  });
  const promptLong = $derived([...prompt].length > PROMPT_MAX);
  function savePrompt() {
    clearTimeout(timer);
    if ([...prompt].length <= PROMPT_MAX && prompt !== p.prompt) settings.set("dictation.polish.prompt", prompt);
  }
  function onPrompt() {
    typing = true;
    clearTimeout(timer);
    timer = setTimeout(savePrompt, 600);
  }
  $effect(() => savePrompt);

  // ── the example ──
  let sample = $state(t("settings.dict.claude.sample.text"));
  let output = $state<string | null>(null);
  let testing = $state(false);
  let testError = $state<TranslationKey | null>(null);
  // An answer belongs to the instructions it was made with.
  $effect(() => {
    void [p.preset, p.prompt, p.translateTo];
    output = null;
  });
  async function runSample() {
    savePrompt();
    const of = provider;
    testing = true;
    testError = null;
    try {
      await settings.idle();
      const text = await dictationPolishTest(sample.trim());
      if (of === provider) output = text;
    } catch (e) {
      if (of !== provider) return;
      output = null;
      testError = polishErrorKey(e);
    } finally {
      testing = false;
    }
  }
</script>

<p class="honest"><span><b>{t("settings.dict.claude.honest", { company })}</b> {t("settings.dict.claude.intro", { model: p.model || service.model, company })}{#if service.note}{" "}{t(service.note)}{/if}</span></p>

<Group>
  <Row label={t("settings.dict.claude.provider")} desc={t("settings.dict.claude.provider.desc")} error={settings.message("dictation.polish.provider")}>
    {#snippet control(ids)}
      <Dropdown options={services} value={provider} onChange={(v) => settings.set("dictation.polish.provider", v as PolishProvider)} ariaLabel={t("settings.dict.claude.provider")} describedby={ids.describedby} />
    {/snippet}
  </Row>
  <Row
    label={t("settings.dict.claude.key")}
    desc={hasKey && !editing ? t("settings.dict.claude.key.saved") : t("settings.dict.claude.key.desc")}
    error={keyError ? t(keyError, { company }) : null}
    stack
  >
    {#snippet control(ids)}
      {#if keyLoad === "loading"}
        <Skeleton height="36px" circle />
      {:else if keyLoad === "error"}
        <div class="key">
          <span class="key__text">{t("settings.dict.claude.key.loadFailed")}</span>
          <Button variant="secondary" icon="refresh" onclick={loadKey}>{t("common.retry")}</Button>
        </div>
      {:else if hasKey && !editing}
        <div class="key">
          <span class="key__mask" aria-label={t("settings.dict.claude.key.mask", { hint: key!.hint })}><Ico name="lock" size={14} />••••••••{key!.hint}</span>
          <span class="key__state" aria-live="polite">{#if check === "ok"}<Ico name="checkCircle" size={14} />{t("settings.dict.claude.key.ok")}{/if}</span>
          <Button variant="secondary" size="sm" loading={check === "running"} onclick={testKey}>{t("settings.dict.claude.key.check")}</Button>
          <Button variant="ghost" size="sm" onclick={() => ((editing = true), (keyError = null))}>{t("settings.dict.claude.key.replace")}</Button>
          <Button variant="ghost" size="sm" icon="trash" aria-label={t("settings.dict.claude.key.delete")} title={t("settings.dict.claude.key.delete")} onclick={deleteKey} />
        </div>
      {:else}
        <div class="key">
          <!-- svelte-ignore a11y_autofocus (opened by the user's own "Replace") -->
          <input
            class="key__input selectable"
            type="password"
            autofocus={editing}
            placeholder="{service.keyStart}…"
            autocomplete="off"
            spellcheck="false"
            aria-label={t("settings.dict.claude.key")}
            aria-describedby={ids.describedby}
            aria-invalid={!!keyError || undefined}
            bind:value={draft}
            oninput={() => (keyError = null)}
            onkeydown={onKeyInput}
          />
          {#if draft}
            <Button variant="primary" loading={saving} onclick={saveKey}>{t("common.save")}</Button>
          {:else}
            <Button variant="secondary" icon="paste" onclick={paste}>{t("common.paste")}</Button>
          {/if}
          {#if editing}<Button variant="ghost" onclick={() => ((editing = false), (draft = ""), (keyError = null))}>{t("common.cancel")}</Button>{/if}
        </div>
        <p class="where">
          {t("settings.dict.claude.key.where")} <span class="selectable where__url">{service.keysUrl}</span>
          <button type="button" class="where__copy" aria-label={t("settings.dict.copyLink")} title={t("settings.dict.copyLink")} onclick={copyConsole}><Ico name="copy" size={14} /></button>
        </p>
      {/if}
    {/snippet}
  </Row>
  <Row
    label={t("settings.dict.claude.enabled")}
    desc={t("settings.dict.claude.enabled.desc")}
    error={settings.message("dictation.polish.enabled")}
    note={noKey ? t("settings.dict.claude.enabled.noKey") : null}
    disabled={noKey}
  >
    {#snippet control(ids)}
      <Toggle checked={p.enabled && !noKey} disabled={noKey} onChange={(v) => settings.set("dictation.polish.enabled", v)} ariaLabel={t("settings.dict.claude.enabled")} describedby={ids.describedby} />
    {/snippet}
  </Row>
</Group>

{#if hasKey}
  <Group title={t("settings.dict.claude.preset")}>
    <!-- svelte-ignore a11y_interactive_supports_focus (roving focus: the radios are the tab stop) -->
    <div class="presets" role="radiogroup" aria-label={t("settings.dict.claude.preset")} onkeydown={onPresetKey}>
      {#each PRESETS as v, i (v)}
        <button type="button" role="radio" class="preset squircle" class:preset--on={p.preset === v} aria-checked={p.preset === v} tabindex={p.preset === v ? 0 : -1} bind:this={presetEls[i]} onclick={() => settings.set("dictation.polish.preset", v)}>
          <span class="preset__dot"></span>
          <span class="preset__text">
            <span class="preset__name">{t(`settings.dict.claude.preset.${v}`)}</span>
            <span class="preset__desc">{t(`settings.dict.claude.preset.${v}.desc`)}</span>
          </span>
        </button>
      {/each}
    </div>
    {#if used("translate")}
      <Row label={t("settings.dict.claude.translateTo")} error={settings.message("dictation.polish.translateTo")}>
        {#snippet control(ids)}
          <Dropdown options={targets} value={p.translateTo} onChange={(v) => settings.set("dictation.polish.translateTo", v)} ariaLabel={t("settings.dict.claude.translateTo")} describedby={ids.describedby} />
        {/snippet}
      </Row>
    {/if}
    <Row
      label={t(p.preset === "custom" ? "settings.dict.claude.prompt.own" : "settings.dict.claude.prompt")}
      desc={t(p.preset === "custom" ? "settings.dict.claude.prompt.own.desc" : "settings.dict.claude.prompt.desc")}
      error={promptLong ? t("settings.dict.claude.prompt.tooLong", { max: PROMPT_MAX }) : settings.message("dictation.polish.prompt")}
      note={p.preset === "custom" && !prompt.trim() ? t("settings.dict.claude.prompt.empty") : null}
      stack
    >
      {#snippet control(ids)}
        <textarea
          class="area squircle selectable"
          rows="2"
          placeholder={t("settings.dict.claude.prompt.placeholder")}
          aria-label={t("settings.dict.claude.prompt")}
          aria-describedby={ids.describedby}
          aria-invalid={promptLong || undefined}
          bind:value={prompt}
          oninput={onPrompt}
          onblur={() => {
            savePrompt();
            typing = promptLong;
          }}
        ></textarea>
      {/snippet}
    </Row>
  </Group>

  <AppStyles />

  <Group title={t("settings.dict.edit")} desc={t("settings.dict.edit.desc", { company })}>
    <KeysLink group="settings.dict.edit" chords={settings.value!.dictation.editTriggers.map((x) => triggerParts(x.input).map((k) => ("key" in k ? t(k.key) : k.text)))} />
    <Row
      label={t("settings.dict.editResult")}
      desc={t("settings.dict.editResult.desc")}
      note={settings.value!.dictation.overlay === "hidden" && settings.value!.dictation.editResult === "show" ? t("settings.dict.editResult.hidden") : null}
      error={settings.message("dictation.editResult")}
    >
      {#snippet control(ids)}
        <SegmentedControl options={results} value={settings.value!.dictation.editResult} onChange={(v) => settings.set("dictation.editResult", v)} ariaLabel={t("settings.dict.editResult")} describedby={ids.describedby} full={false} />
      {/snippet}
    </Row>
  </Group>

  <Group title={t("settings.dict.claude.sample")} desc={t("settings.dict.claude.sample.desc", { company })} plain>
    <div class="sample">
      <label class="sample__label" for="{uid}-s">{t("settings.dict.claude.sample.before")}</label>
      <textarea id="{uid}-s" class="area squircle selectable" rows="2" maxlength="2000" lang={getLocale()} bind:value={sample}></textarea>
      <div class="sample__run">
        <Button variant="secondary" icon="sparkles" loading={testing} disabled={!sample.trim() || promptLong} onclick={runSample}>{t("settings.dict.claude.sample.run")}</Button>
      </div>
      <div class="sample__result" aria-live="polite">
        {#if testError}
          <p class="sample__err" role="alert"><Ico name="warning" size={14} />{t(testError, { company })}</p>
        {:else if testing}
          <div class="sample__sk"><Skeleton width="92%" height="12px" /><Skeleton width="64%" height="12px" /></div>
        {:else if output !== null}
          <span class="sample__label">{t("settings.dict.claude.sample.after")}</span>
          <p class="sample__out squircle selectable">{output}</p>
        {/if}
      </div>
    </div>
  </Group>

  <Fold id="claude" hint={t("settings.dict.claude.fold")}>
  <Group>
    <Row label={t("settings.dict.claude.timeout")} desc={t("settings.dict.claude.timeout.desc")} error={settings.message("dictation.polish.timeoutSec")}>
      {#snippet control(ids)}
        <Dropdown options={timeouts} value={String(p.timeoutSec)} onChange={(v) => settings.set("dictation.polish.timeoutSec", Number(v))} ariaLabel={t("settings.dict.claude.timeout")} describedby={ids.describedby} />
      {/snippet}
    </Row>
    <Row label={t("settings.dict.claude.minWords")} desc={t("settings.dict.claude.minWords.desc")} error={settings.message("dictation.polish.minWords")}>
      {#snippet control(ids)}
        <Dropdown options={minWords} value={String(p.minWords)} onChange={(v) => settings.set("dictation.polish.minWords", Number(v))} ariaLabel={t("settings.dict.claude.minWords")} describedby={ids.describedby} />
      {/snippet}
    </Row>
  </Group>
  </Fold>
{:else if keyLoad === "ready"}
  <Group title={t("settings.dict.claude.example")} plain>
    <dl class="example">
      <dt>{t("settings.dict.claude.sample.before")}</dt>
      <dd>{t("settings.dict.claude.sample.text")}</dd>
      <dt>{t("settings.dict.claude.sample.after")}</dt>
      <dd class="example__after">{t("settings.dict.claude.example.result")}</dd>
    </dl>
  </Group>
{/if}

<style>
  .honest {
    max-width: 66ch;
    margin: 14px 22px 18px;
    color: var(--color-ink-2);
    font-size: var(--text-row);
    line-height: 1.5;
    text-wrap: pretty;
  }
  .honest b {
    color: var(--color-ink);
    font-weight: 600;
  }
  .key {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .key__input,
  .key__mask {
    height: var(--h-lg);
    padding: 0 16px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-row);
  }
  .key__input {
    flex: 1 1 260px;
    min-width: 0;
    outline: none;
    transition: var(--tr-control);
  }
  .key__input::placeholder,
  .area::placeholder {
    color: var(--color-ink-3);
  }
  .key__input:hover:not(:focus),
  .area:hover:not(:focus) {
    background: var(--color-hover);
  }
  .key__input:focus,
  .area:focus {
    outline: var(--focus-ring);
    outline-offset: var(--focus-offset);
  }
  .key__input[aria-invalid],
  .area[aria-invalid] {
    background: var(--color-raised);
    box-shadow: var(--shadow-on-lift);
  }
  .key__mask {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .key__state,
  .key__text {
    display: inline-flex;
    flex: 1 1 auto;
    align-items: center;
    gap: 6px;
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .where {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 6px;
    margin: 8px 0 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
  }
  .where__url {
    color: var(--color-ink);
    font-family: var(--font-mono);
  }
  .where__copy {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--h-sm);
    height: var(--h-sm);
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-3);
  }
  .where__copy:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .where__copy:active {
    background: var(--color-selected);
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 4px;
  }
  .preset {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 12px;
    border: 0;
    border-radius: var(--r-tile-in);
    background: transparent;
    color: var(--color-ink);
    font: inherit;
    text-align: left;
    transition: var(--tr-control);
  }
  .preset:hover {
    background: var(--color-track);
  }
  .preset:active,
  .preset--on,
  .preset--on:hover {
    background: var(--color-hover);
  }
  .preset:focus-visible {
    outline-offset: -2px;
  }
  /* Seven choices in two columns: the default one leads on a line of its own. */
  .preset:first-child {
    grid-column: 1 / -1;
  }
  .preset__dot {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    margin-top: 2px;
    border-radius: 999px;
    background: var(--color-toggle-track);
  }
  .preset--on .preset__dot {
    background: var(--color-ink);
  }
  .preset--on .preset__dot::after {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--color-paper);
    content: "";
  }
  .preset__text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .preset__name {
    font-size: var(--text-row);
    font-weight: 600;
    line-height: var(--text-row--line-height);
  }
  .preset__desc {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
    text-wrap: pretty;
  }
  /* ink-3 on the chosen row's wash would dip under 4.5:1 */
  .preset--on .preset__desc,
  .preset:hover .preset__desc {
    color: var(--color-ink-2);
  }
  .area {
    display: block;
    width: 100%;
    min-height: 60px;
    max-height: 240px;
    padding: 10px 14px;
    border: 0;
    border-radius: var(--r-field);
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
    font-size: var(--text-row);
    line-height: 1.5;
    outline: none;
    resize: none;
    field-sizing: content;
    transition: var(--tr-control);
  }
  .sample {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sample__result:empty {
    margin-top: -12px;
  }
  .sample__label {
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .sample__run {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin: 4px 0;
  }
  .example {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 10px 16px;
    margin: 0;
    font-size: var(--text-row);
    line-height: 1.5;
  }
  .example dt {
    color: var(--color-ink-3);
  }
  .example dd {
    margin: 0;
    color: var(--color-ink-2);
  }
  .example .example__after {
    color: var(--color-ink);
  }
  .sample__sk {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 0;
  }
  .sample__out {
    margin: 6px 0 0;
    padding: 10px 14px;
    border-radius: var(--r-field);
    background: var(--color-track);
    font-size: var(--text-row);
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .sample__err {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: var(--text-secondary);
    font-weight: 600;
  }
</style>
