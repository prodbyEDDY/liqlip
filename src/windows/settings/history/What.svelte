<script lang="ts">
  // What gets into the history and what never does (SPEC §2.4): kinds as one row of switches,
  // passwords by the marks of password managers, card numbers and keys, whole apps (picked from
  // running ones or an .exe, never typed). The app list opens on demand; its names are always seen.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { KINDS } from "$lib/ipc/types";
  import { t } from "$lib/i18n/index.svelte";
  import { appDirectory } from "../apps.svelte";
  import { sameExe } from "../logic";
  import { nav } from "../nav.svelte";
  import { settings } from "../settings.svelte";
  import ExeList from "../ui/ExeList.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";

  const s = $derived(settings.value!);
  const pv = $derived(s.privacy);
  const types = $derived(s.storage.types);
  const typeError = $derived(KINDS.map((k) => settings.message(`storage.types.${k}`)).find(Boolean) ?? null);

  $effect(() => appDirectory.ensure());
  const open = $derived(!!nav.folds.apps);
  const names = $derived(pv.ignoredApps.map((exe) => appDirectory.look(exe).name).join(", "));
</script>

<Group title={t("settings.history.what")}>
  <Row label={t("settings.storage.types")} desc={t("settings.storage.types.desc")} note={types.screenshot ? null : t("settings.storage.type.screenshot.off")} error={typeError} stack>
    {#snippet control(ids)}
      <div class="kinds" role="group" aria-labelledby={ids.labelledby}>
        {#each KINDS as kind (kind)}
          <button
            type="button"
            class="kind"
            class:kind--on={types[kind]}
            role="switch"
            aria-checked={types[kind]}
            onclick={() => settings.set(`storage.types.${kind}`, !types[kind])}
          >
            <span class="kind__mark"><Ico name={types[kind] ? "check" : "minus"} size={12} /></span>{t(`settings.storage.type.${kind}`)}
          </button>
        {/each}
      </div>
    {/snippet}
  </Row>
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
  <Row label={t("settings.privacy.ignored")} desc={names || t("settings.privacy.ignored.empty")} error={settings.message("privacy.ignoredApps")}>
    {#snippet control()}
      <Button variant="secondary" size="sm" aria-expanded={open} onclick={() => (nav.folds.apps = !open)}>{t(open ? "common.done" : "settings.privacy.ignored.edit")}</Button>
    {/snippet}
    {#if open}
      <div class="reveal">
        <ExeList
          items={pv.ignoredApps}
          label={t("settings.privacy.ignored")}
          onAdd={(exe) => settings.set("privacy.ignoredApps", [...pv.ignoredApps, exe])}
          onRemove={(exe) => settings.set("privacy.ignoredApps", pv.ignoredApps.filter((x) => !sameExe(x, exe)))}
        />
      </div>
    {/if}
  </Row>
</Group>

<style>
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  /* 32 px capsules; the 20 px mark is inset 6 px (concentric). On — a wash and an ink mark;
     off — no fill, quiet text: told apart without colour. */
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: var(--h-md);
    padding: 0 14px 0 6px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-3);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 500;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .kind--on {
    background: var(--color-track);
    color: var(--color-ink);
  }
  .kind:hover {
    background: var(--color-hover);
    color: var(--color-ink);
  }
  .kind:active {
    background: var(--color-selected);
  }
  .kind__mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink-3);
  }
  .kind--on .kind__mark {
    background: var(--color-ink);
    color: var(--color-paper);
  }
</style>
