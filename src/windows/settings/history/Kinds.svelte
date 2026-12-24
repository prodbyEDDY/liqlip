<script lang="ts">
  // Which kinds of clips are kept, as one row of switches.
  import Ico from "$lib/components/Ico.svelte";
  import { KINDS } from "$lib/ipc/types";
  import { t } from "$lib/i18n/index.svelte";
  import { settings } from "../settings.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";

  const types = $derived(settings.value!.storage.types);
  const typeError = $derived(KINDS.map((k) => settings.message(`storage.types.${k}`)).find(Boolean) ?? null);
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
