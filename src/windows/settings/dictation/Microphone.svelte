<script lang="ts">
  // Which microphone, and "is it hearing me": the meter runs only after "Check" and stops by
  // itself, so the open settings never keep the microphone busy.
  import Button from "$lib/components/Button.svelte";
  import Dropdown from "$lib/components/Dropdown.svelte";
  import Skeleton from "$lib/components/Skeleton.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { dictationMics, dictationMicTest } from "$lib/ipc/commands";
  import type { MicInfo } from "$lib/ipc/types";
  import { settings } from "../settings.svelte";
  import Row from "../ui/Row.svelte";
  import LevelMeter from "./LevelMeter.svelte";
  import { dictErrorCode } from "./logic";

  /** `busy` — "Try it" is recording: the check gives the microphone up. */
  let { busy = false }: { busy?: boolean } = $props();
  const TEST_MS = 30_000;

  const mic = $derived(settings.value!.dictation.mic);
  let mics = $state.raw<MicInfo[]>([]);
  let status = $state<"loading" | "ready" | "error">("loading");
  let testing = $state(false);
  let silent = $state(false);
  let testError = $state<string | null>(null);

  async function load() {
    try {
      mics = await dictationMics();
      status = "ready";
    } catch {
      if (status === "loading") status = "error";
    }
  }
  function retry() {
    status = "loading";
    void load();
  }
  $effect(() => void load());

  const options = $derived.by(() => {
    const def = mics.find((m) => m.isDefault);
    const list = [{ value: "", label: def ? t("settings.dict.mic.defaultNamed", { name: def.name }) : t("settings.dict.mic.default") }, ...mics.map((m) => ({ value: m.id, label: m.name }))];
    if (mic && !mics.some((m) => m.id === mic)) list.push({ value: mic, label: t("settings.dict.mic.missing") });
    return list;
  });

  function stopTest() {
    if (!testing) return;
    testing = false;
    silent = false;
    void dictationMicTest(false).catch(() => {});
  }
  async function startTest() {
    testError = null;
    testing = true;
    try {
      await dictationMicTest(true);
    } catch (e) {
      testing = false;
      testError = t(`settings.dict.error.${dictErrorCode(e)}`);
    }
  }
  $effect(() => {
    if (busy) stopTest();
  });
  $effect(() => {
    if (!testing) return;
    const timer = setTimeout(stopTest, TEST_MS);
    const onHide = () => {
      if (document.visibilityState === "hidden") stopTest();
    };
    document.addEventListener("visibilitychange", onHide);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onHide);
    };
  });
  $effect(() => stopTest);

  function choose(id: string) {
    const again = testing;
    stopTest();
    testError = null;
    settings.set("dictation.mic", id);
    if (again) void settings.idle().then(startTest);
  }
</script>

<!-- A headset plugged in meanwhile shows up when the window is back in front. -->
<svelte:window onfocus={() => void load()} />

<Row
  label={t("settings.dict.mic")}
  desc={t("settings.dict.mic.desc")}
  error={testError ?? settings.message("dictation.mic")}
  note={testing && silent
    ? t("settings.dict.mic.silent")
    : status === "error"
      ? t("settings.dict.mic.error")
      : status === "ready" && mics.length === 0
        ? t("settings.dict.mic.none")
        : null}
  stack
>
  {#snippet control(ids)}
    <div class="mic">
      <div class="mic__dd">
        {#if status === "loading"}
          <Skeleton height="36px" circle />
        {:else}
          <Dropdown {options} value={mic} onChange={choose} ariaLabel={t("settings.dict.mic")} describedby={ids.describedby} disabled={mics.length === 0} />
        {/if}
      </div>
      {#if status === "error" || (status === "ready" && mics.length === 0)}
        <Button variant="secondary" icon="refresh" onclick={retry}>{t("common.retry")}</Button>
      {:else}
        <div class="mic__test">
          <LevelMeter on={testing} bars={20} onSilence={(s) => (silent = s)} />
          <Button variant="secondary" icon={testing ? "stop" : "mic"} disabled={busy || status === "loading"} onclick={() => (testing ? stopTest() : startTest())}>
            {t(testing ? "settings.dict.mic.stop" : "settings.dict.mic.check")}
          </Button>
        </div>
      {/if}
    </div>
  {/snippet}
</Row>

<style>
  .mic {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
  }
  .mic__dd {
    flex: 1 1 240px;
    min-width: 0;
  }
  .mic__test {
    display: flex;
    align-items: center;
    gap: 12px;
  }
</style>
