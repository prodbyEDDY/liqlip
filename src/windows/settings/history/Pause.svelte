<script lang="ts">
  // Pause with the live state (`capture:status`), and skipping just the next copy.
  import Button from "$lib/components/Button.svelte";
  import { captureIgnoreNext, capturePause, captureResume, captureStatus } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import { onCaptureStatus } from "$lib/ipc/events";
  import type { CaptureStatus } from "$lib/ipc/types";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { pauseState } from "../logic";
  import { toasts } from "../ui.svelte";
  import Group from "../ui/Group.svelte";
  import Row from "../ui/Row.svelte";

  let cap = $state<CaptureStatus | null>(null);
  let status = $state<"loading" | "ready" | "error">("loading");
  let now = $state(Date.now());
  let acting = $state<string | null>(null);

  async function load() {
    status = "loading";
    try {
      cap = await captureStatus();
      status = "ready";
    } catch {
      status = "error";
    }
  }

  $effect(() => {
    void load();
    const off = onCaptureStatus((c) => {
      cap = c;
      status = "ready";
    });
    const tick = setInterval(() => (now = Date.now()), 15_000);
    return () => {
      clearInterval(tick);
      void off.then((f) => f());
    };
  });

  const pause = $derived(pauseState(cap, now));
  const paused = $derived(pause.kind !== "recording");
  const timeFmt = $derived(new Intl.DateTimeFormat(getLocale(), { hour: "2-digit", minute: "2-digit" }));
  const text = $derived(
    status === "loading"
      ? t("common.loading")
      : status === "error"
        ? t("settings.privacy.status.error")
        : pause.kind === "until"
          ? t("settings.privacy.status.until", { time: timeFmt.format(pause.at), n: pause.minutesLeft })
          : pause.kind === "indefinite"
            ? t("settings.privacy.status.indefinite")
            : t(cap?.ignoreNext ? "settings.privacy.status.ignoreNext" : "settings.privacy.status.recording"),
  );

  async function act(key: string, fn: () => Promise<CaptureStatus>) {
    acting = key;
    try {
      cap = await fn();
      now = Date.now();
      status = "ready";
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      acting = null;
    }
  }

  const durations = [
    { key: "5", minutes: 5 },
    { key: "30", minutes: 30 },
    { key: "60", minutes: 60 },
    { key: "forever", minutes: null },
  ] as const;
</script>

<Group>
  <Row label={t("settings.privacy.pause")} desc={text} stack={status !== "error" && !paused}>
    {#snippet control()}
      {#if status === "error"}
        <Button variant="secondary" size="sm" icon="refresh" onclick={load}>{t("common.retry")}</Button>
      {:else if paused}
        <Button variant="primary" size="sm" icon="play" loading={acting === "resume"} onclick={() => act("resume", captureResume)}>{t("settings.privacy.resume")}</Button>
      {:else}
        <div class="buttons">
          {#each durations as d (d.key)}
            <Button variant="secondary" size="sm" disabled={status !== "ready" || acting !== null} loading={acting === d.key} onclick={() => act(d.key, () => capturePause(d.minutes))}>
              {t(`settings.privacy.pause.${d.key}`)}
            </Button>
          {/each}
          <Button variant="secondary" size="sm" disabled={status !== "ready" || acting !== null || !!cap?.ignoreNext} loading={acting === "ignore"} onclick={() => act("ignore", captureIgnoreNext)}>
            {t("settings.privacy.ignoreNext")}
          </Button>
        </div>
      {/if}
    {/snippet}
  </Row>
</Group>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
