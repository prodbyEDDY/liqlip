<script lang="ts" module>
  export type NoticeData = { kind: "confirm" } | { kind: "error"; message: string } | { kind: "color"; color: string };
</script>

<script lang="ts">
  // Overlay notices at the top centre: "The drawing isn't saved" + Close, by the button or Esc
  // (the last step of the Esc ladder with objects drawn, SPEC §9.2) and errors (a failed commit — the overlay stays, so
  // nothing is lost), and "Colour copied" (C in stage 1). Announced to screen readers (`Toast` is role=status).
  import Toast from "$lib/components/Toast.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { drift } from "$lib/motion";

  let { notice, low, onclose, onconfirm }: { notice: NoticeData; /** under the bar of the modes */ low: boolean; onclose: () => void; onconfirm: () => void } = $props();
</script>

<div class="notice" class:notice--low={low} out:drift={{ y: -8 }}>
  {#if notice.kind === "confirm"}
    <div class="confirm confirm--ask" role="alert">
      {t("capture.confirmClose")}
      <button type="button" class="confirm__close" onmousedown={(e) => e.preventDefault()} onclick={onconfirm}>{t("common.close")}<span class="confirm__key" aria-hidden="true">Esc</span></button>
    </div>
  {:else if notice.kind === "color"}
    <div class="confirm" role="status"><i class="swatch" style="background:{notice.color}"></i>{t("capture.v12.colorCopied", { color: notice.color })}</div>
  {:else}
    <Toast icon="warning" error message={notice.message} onClose={onclose} />
  {/if}
</div>

<style>
  .notice {
    position: fixed;
    z-index: 7;
    top: 24px;
    left: 50%;
    max-width: calc(100vw - 32px);
    transform: translateX(-50%);
  }
  .notice--low {
    top: 80px;
  }
  .swatch {
    width: 16px;
    height: 16px;
    border-radius: 999px;
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--color-ink) 20%, transparent);
  }
  .confirm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 40px;
    padding: 0 16px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-size: var(--text-row);
    font-weight: 600;
    white-space: nowrap;
    transition:
      opacity var(--dur-notice) var(--ease-out),
      transform var(--dur-notice) var(--ease-out);
  }
  /* the button: a 32 px capsule inset 4 (the toast geometry) */
  .confirm--ask {
    gap: 12px;
    padding: 0 4px 0 16px;
  }
  .confirm__close {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: var(--h-md);
    padding: 0 13px;
    border: 0;
    border-radius: 999px;
    background: var(--color-ink);
    color: var(--color-paper);
    font: inherit;
    font-size: var(--text-secondary);
    transition: var(--tr-control);
  }
  .confirm__close:hover {
    background: var(--color-ink-hover);
  }
  .confirm__close:active {
    background: var(--color-ink-active);
  }
  .confirm__key {
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 500;
    opacity: 0.6;
  }
  @starting-style {
    .confirm {
      opacity: 0;
      transform: translateY(-8px) scale(0.97);
    }
  }
</style>
