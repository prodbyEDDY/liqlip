<script lang="ts">
  // Screenshot or video (SPEC §9.11, ARCHITECTURE §21): a capsule at the top of the overlay; in video
  // also what to record. The mouse only: `V` switches from the keyboard, so nothing here takes the focus
  // away from the keys of the overlay.
  import SegmentedControl from "$lib/components/SegmentedControl.svelte";
  import type { RecordTarget } from "$lib/ipc/types";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    video: boolean;
    target: RecordTarget;
    /** a gesture runs or something lies there: out of the way */
    hidden: boolean;
    /** the cursor is over the bar: nothing below is being aimed at */
    over: boolean;
    onmode: (video: boolean) => void;
    ontarget: (target: RecordTarget) => void;
  }
  let { video, target, hidden, over = $bindable(), onmode, ontarget }: Props = $props();
</script>

<div
  class="bar"
  class:bar--hidden={hidden}
  role="toolbar"
  tabindex="-1"
  aria-label={t("capture.mode")}
  onmousedown={(e) => e.preventDefault()}
  onpointerenter={() => (over = true)}
  onpointerleave={() => (over = false)}
>
  <SegmentedControl
    full={false}
    ariaLabel={t("capture.mode")}
    options={[
      { value: "shot", label: t("capture.mode.shot") },
      { value: "video", label: t("capture.mode.video") },
    ]}
    value={video ? "video" : "shot"}
    onChange={(v) => onmode(v === "video")}
  />
  {#if video}
    <SegmentedControl
      full={false}
      ariaLabel={t("capture.video.target")}
      options={[
        { value: "screen", label: t("capture.video.screen") },
        { value: "window", label: t("capture.video.window") },
        { value: "area", label: t("capture.video.area") },
      ]}
      value={target}
      onChange={(v) => ontarget(v as RecordTarget)}
    />
  {/if}
</div>

<style>
  .bar {
    position: fixed;
    z-index: 6;
    top: 24px;
    left: 50%;
    display: flex;
    gap: 8px;
    padding: 4px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    cursor: default;
    transform: translateX(-50%);
    transition: opacity var(--dur-press) ease;
  }
  .bar--hidden {
    opacity: 0;
    pointer-events: none;
  }
</style>
