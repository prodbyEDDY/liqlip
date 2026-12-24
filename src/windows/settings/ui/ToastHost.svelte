<script lang="ts">
  // Bottom-center toast of the settings window (the shared capsule Toast, with an optional
  // action such as Undo).
  import Toast from "$lib/components/Toast.svelte";
  import { drift } from "$lib/motion";
  import { toasts } from "../ui.svelte";

  const toast = $derived(toasts.current);
  let busy = false;

  async function run() {
    const a = toast?.action;
    if (!a || busy) return;
    busy = true;
    try {
      await a.run();
    } finally {
      busy = false;
    }
  }
</script>

<div class="host" aria-live="polite">
  <!-- One toast at a time; a replaced one leaves under the new one (same grid cell). -->
  {#each toast ? [toast] : [] as cur (cur.id)}
    <div class="slot" out:drift={{ y: 8 }}>
      <Toast
        icon={cur.icon}
        message={cur.message}
        action={cur.action ? { label: cur.action.label, run: () => void run() } : null}
        onClose={() => toasts.dismiss()}
      />
    </div>
  {/each}
</div>

<style>
  .host {
    position: fixed;
    left: 50%;
    bottom: 20px;
    z-index: 50;
    display: grid;
    justify-items: center;
    width: max-content;
    max-width: calc(100vw - 32px);
    transform: translateX(-50%);
    pointer-events: none;
  }
  .slot {
    grid-area: 1 / 1;
    min-width: 0;
    max-width: 100%;
    pointer-events: auto;
  }
</style>
