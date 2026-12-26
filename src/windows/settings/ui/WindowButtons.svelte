<script lang="ts">
  // The window's own buttons (Windows): the settings window has no system frame, this capsule
  // stands for its corner. Closing hides the window (`CloseRequested`, ARCHITECTURE §3). A Mac
  // keeps the lights of the system over the sidebar.
  import { onMount } from "svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { isTauri } from "$lib/ipc/runtime";
  import { isMac } from "$lib/platform";

  let maximized = $state(false);
  const own = async () => (await import("@tauri-apps/api/window")).getCurrentWindow();

  onMount(() => {
    if (!isTauri() || isMac) return;
    let off: (() => void) | undefined;
    let gone = false;
    void (async () => {
      const win = await own();
      const read = async () => void (maximized = await win.isMaximized());
      await read();
      off = await win.onResized(() => void read());
      if (gone) off();
    })().catch((e) => console.error("[settings] window state", e));
    return () => {
      gone = true;
      off?.();
    };
  });

  async function act(what: "minimize" | "toggleMaximize" | "close") {
    if (!isTauri()) return;
    try {
      await (await own())[what]();
    } catch (e) {
      console.error("[settings]", what, e);
    }
  }
</script>

{#snippet button(what: "minimize" | "toggleMaximize" | "close", label: string, path: string)}
  <button type="button" tabindex="-1" aria-label={label} title={label} onclick={() => void act(what)}>
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={path} /></svg>
  </button>
{/snippet}

{#if !isMac}
  <div class="buttons">
    {@render button("minimize", t("settings.win.min"), "M1.5 6h9")}
    {@render button(
      "toggleMaximize",
      t(maximized ? "settings.win.restore" : "settings.win.max"),
      maximized ? "M4 3.5v-1a1 1 0 0 1 1-1h4.5a1 1 0 0 1 1 1V7a1 1 0 0 1-1 1h-1M2.5 4H7a1 1 0 0 1 1 1v4.5a1 1 0 0 1-1 1H2.5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z" : "M3 1.5h6A1.5 1.5 0 0 1 10.5 3v6A1.5 1.5 0 0 1 9 10.5H3A1.5 1.5 0 0 1 1.5 9V3A1.5 1.5 0 0 1 3 1.5Z",
    )}
    {@render button("close", t("settings.win.close"), "M2 2l8 8M10 2l-8 8")}
  </div>
{/if}

<style>
  .buttons {
    position: absolute;
    z-index: 5;
    top: var(--gap-float);
    right: var(--gap-float);
    display: flex;
    height: var(--h-float);
    padding: 4px;
    border-radius: 999px;
    background: var(--color-tile);
    box-shadow: var(--shadow-float);
  }
  button {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    transition: var(--tr-control);
  }
  button:hover {
    background: var(--color-track);
    color: var(--color-ink);
  }
  button:last-child:hover {
    background: var(--color-ink);
    color: var(--color-paper);
  }
</style>
