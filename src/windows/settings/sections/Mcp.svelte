<script lang="ts">
  // Settings → MCP (docs/mcp.md): whether AI agents may use Liqlip, and which of them have it.
  // Asking for the state also connects: an agent installed a minute ago is there at once.
  import { onMount } from "svelte";
  import Button from "$lib/components/Button.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Ico from "$lib/components/Ico.svelte";
  import Toggle from "$lib/components/Toggle.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { mcpConnect, mcpStatus, textCopy } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import type { McpAgent, McpStatus } from "$lib/ipc/types";
  import { dict } from "../dictation/dict.svelte";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import LinkRow from "../ui/LinkRow.svelte";
  import Row from "../ui/Row.svelte";
  import SkeletonRows from "../ui/SkeletonRows.svelte";

  const NAMES: Record<McpAgent, string> = { claude_code: "Claude Code", codex: "Codex" };

  const enabled = $derived(settings.value!.mcp.enabled);
  let status = $state<McpStatus | null>(null);
  let failed = $state(false);
  let connecting = $state<McpAgent | null>(null);
  let asked = 0;

  onMount(() => dict.open());

  async function look() {
    const mine = ++asked;
    failed = false;
    try {
      await settings.idle(); // the switch has to be saved before it can be seen
      const next = await mcpStatus();
      if (mine === asked) status = next;
    } catch {
      if (mine === asked) failed = status === null;
    }
  }
  $effect(() => {
    if (!enabled) {
      asked++;
      status = null;
      return;
    }
    void look();
  });

  async function connect(agent: McpAgent) {
    const mine = ++asked;
    connecting = agent;
    try {
      const next = await mcpConnect(agent);
      if (mine === asked) status = next;
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      connecting = null;
    }
  }

  async function copy() {
    try {
      await textCopy(status!.config);
      toasts.show({ message: t("settings.mcp.copied"), icon: "check" });
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    }
  }
</script>

<svelte:window onfocus={() => enabled && !connecting && void look()} />

<Group>
  <Row label={t("settings.mcp.enabled")} desc={t("settings.mcp.enabled.desc")} error={settings.message("mcp.enabled")}>
    {#snippet control(ids)}
      <Toggle describedby={ids.describedby} checked={enabled} onChange={(v) => settings.set("mcp.enabled", v)} ariaLabel={t("settings.mcp.enabled")} />
    {/snippet}
  </Row>
</Group>

{#if enabled}
  <Group title={t("settings.mcp.agents")} desc={t("settings.mcp.agents.desc")} bare={!status && !failed} plain={failed}>
    {#if failed}
      <EmptyState compact icon="warning" title={t("settings.mcp.loadFailed")}>
        <Button variant="secondary" size="sm" icon="refresh" onclick={look}>{t("common.retry")}</Button>
      </EmptyState>
    {:else if !status}
      <SkeletonRows rows={3} title={false} />
    {:else}
      {#each status.agents as { agent, state } (agent)}
        <Row label={NAMES[agent]} desc={state === "missing" || state === "disconnected" || state === "failed" ? t(`settings.mcp.${state}`) : null} disabled={state === "missing"}>
          {#snippet control(ids)}
            {#if state === "connected"}
              <span class="ok"><Ico name="checkCircle" size={18} />{t("settings.mcp.connected")}</span>
            {:else if state === "disconnected" || state === "failed"}
              <Button variant="secondary" size="sm" loading={connecting === agent} aria-describedby={ids.labelledby} onclick={() => void connect(agent)}>
                {t(state === "failed" ? "common.retry" : "settings.mcp.connect")}
              </Button>
            {/if}
          {/snippet}
        </Row>
      {/each}
      <Row label={t("settings.mcp.other")} desc={t("settings.mcp.other.desc")}>
        {#snippet control()}
          <Button variant="secondary" size="sm" icon="copy" onclick={copy}>{t("settings.mcp.copy")}</Button>
        {/snippet}
      </Row>
    {/if}
  </Group>

  <Group>
    <LinkRow
      label={t("settings.dict.engine")}
      desc={dict.status === "ready" && !dict.activeReady ? t("settings.transcribe.noModel") : null}
      alert
      to={{ section: "models" }}>{dict.active?.name ?? ""}</LinkRow>
    <LinkRow label={t("settings.section.transcribe")} desc={t("settings.mcp.files")} to={{ section: "transcribe" }} />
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
