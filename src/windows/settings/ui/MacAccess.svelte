<script lang="ts">
  // Permissions of macOS, a row each: what it is for, and "Allow" or a tick (docs/macos.md §3).
  // `missing` — only while something is not allowed: a reminder on the page that needs it; what
  // was missing when the page opened stays, so that the tick can be seen.
  import Button from "$lib/components/Button.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { macPermissionAsk } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import type { MacPermission } from "$lib/ipc/types";
  import { access } from "../access.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "./Group.svelte";
  import Row from "./Row.svelte";

  let { need, missing = false, title }: { need: readonly MacPermission[]; missing?: boolean; title?: string } = $props();

  $effect(() => access.watch());

  let seen = $state<MacPermission[]>([]);
  $effect(() => {
    const fresh = need.filter((p) => !access.allowed(p) && !seen.includes(p));
    if (fresh.length) seen = [...seen, ...fresh];
  });
  const rows = $derived(access.value ? (missing ? need.filter((p) => seen.includes(p)) : need) : []);

  async function ask(p: MacPermission) {
    try {
      await macPermissionAsk(p);
      await access.refresh();
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    }
  }
</script>

{#if rows.length}
  <Group {title}>
    {#each rows as p (p)}
      {@const ok = access.allowed(p)}
      <Row label={t(`settings.access.${p}`)} desc={t(`settings.access.${p}.desc`)}>
        {#snippet control(ids)}
          {#if ok}
            <span class="ok"><Ico name="checkCircle" size={18} />{t("settings.access.on")}</span>
          {:else}
            <Button variant={missing ? "primary" : "secondary"} size="sm" aria-describedby={ids.labelledby} onclick={() => void ask(p)}>{t("settings.access.allow")}</Button>
          {/if}
        {/snippet}
      </Row>
    {/each}
  </Group>
{/if}

<style>
  .ok {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--color-ink-2);
    font-size: var(--text-secondary);
    font-weight: 500;
  }
</style>
