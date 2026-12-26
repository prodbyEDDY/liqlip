<script lang="ts">
  // The developer's Telegram channel, at the foot of the sidebar: a drop of the same liquid as the
  // dictation, with eyes. They follow the cursor and blink; the click opens the browser.
  import { t } from "$lib/i18n/index.svelte";
  import { openChannel } from "$lib/ipc/commands";
  import { prefersReducedMotion } from "$lib/motion";
  import { toasts } from "../ui.svelte";

  let face = $state<HTMLElement>();
  let look = $state({ x: 0, y: 0 });

  function follow(e: PointerEvent) {
    if (!face || prefersReducedMotion()) return;
    const r = face.getBoundingClientRect();
    const x = e.clientX - r.x - r.width / 2;
    const y = e.clientY - r.y - r.height / 2;
    const far = Math.hypot(x, y) || 1;
    const reach = (4 * Math.min(1, far / 160)) / far;
    look = { x: x * reach, y: y * reach };
  }

  async function open() {
    try {
      await openChannel();
    } catch {
      toasts.show({ message: t("settings.channel.error"), icon: "warning", duration: 6000 });
    }
  }
</script>

<svelte:window onpointermove={follow} />

<button type="button" class="channel" title={t("settings.channel.open")} onclick={open}>
  <span class="face" bind:this={face} aria-hidden="true" style:--x="{look.x}px" style:--y="{look.y}px"><i></i><i></i></span>
  <span class="text"><b>{t("settings.channel.title")}</b><span>{t("settings.channel.action")}</span></span>
</button>

<style>
  .channel {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    height: 56px;
    padding: 0 14px 0 7px;
    border: 0;
    border-radius: 999px;
    background: var(--color-cap);
    color: var(--color-on-cap);
    font: inherit;
    font-size: var(--text-row);
    line-height: 1.3;
    text-align: left;
    transition: var(--tr-control);
  }
  .channel:hover {
    background: var(--color-cap-hover);
  }
  .face {
    position: relative;
    flex: none;
    width: 42px;
    height: 42px;
    border-radius: 52% 48% 50% 50% / 56% 56% 44% 44%;
    background: var(--color-on-cap);
    transition: border-radius var(--dur-flow) var(--ease-in-out);
  }
  .channel:hover .face {
    border-radius: 48% 52% 46% 54% / 48% 48% 52% 52%;
  }
  .face i {
    position: absolute;
    top: 36%;
    left: 29%;
    width: 13%;
    height: 26%;
    border-radius: 999px;
    background: var(--color-cap);
    translate: var(--x) var(--y);
  }
  .face i + i {
    left: 58%;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .text > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text b {
    font-weight: 600;
  }
  .text span {
    opacity: 0.72;
  }
  @media (prefers-reduced-motion: no-preference) {
    .face i {
      animation: blink var(--dur-blink) infinite;
    }
  }
  @keyframes blink {
    0%,
    94%,
    100% {
      scale: 1 1;
    }
    97% {
      scale: 1 0.1;
    }
  }
</style>
