<script lang="ts">
  // Pages inside the section: the same capsule track and thumb as SegmentedControl, with tab
  // semantics (←/→, Home, End; only the chosen tab is a tab stop).
  import type { DictTab } from "./logic";
  import { stepIndex } from "../logic";

  interface Props {
    tabs: { key: DictTab; label: string }[];
    value: DictTab;
    onChange: (key: DictTab) => void;
    ariaLabel: string;
    /** `aria-controls` of every tab. */
    panel: string;
  }
  let { tabs, value, onChange, ariaLabel, panel }: Props = $props();
  let btns = $state<HTMLButtonElement[]>([]);

  function onKeydown(e: KeyboardEvent) {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const i = tabs.findIndex((x) => x.key === value);
    const n =
      e.key === "ArrowRight" ? stepIndex(i, 1, tabs.length) : e.key === "ArrowLeft" ? stepIndex(i, -1, tabs.length) : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : -1;
    if (n < 0) return;
    e.preventDefault();
    onChange(tabs[n].key);
    btns[n]?.focus();
  }
</script>

<div class="tabs" role="tablist" tabindex="-1" aria-label={ariaLabel} onkeydown={onKeydown}>
  <!-- The tabs are equal, so the thumb needs no measuring: one step is its own width. -->
  <span class="thumb" style:width="calc((100% - 6px) / {tabs.length})" style:transform="translateX({tabs.findIndex((x) => x.key === value) * 100}%)" aria-hidden="true"></span>
  {#each tabs as tab, i (tab.key)}
    <button
      type="button"
      role="tab"
      id="{panel}-{tab.key}"
      class="tab"
      class:tab--on={tab.key === value}
      aria-selected={tab.key === value}
      aria-controls={panel}
      tabindex={tab.key === value ? 0 : -1}
      bind:this={btns[i]}
      onclick={() => onChange(tab.key)}>{tab.label}</button
    >
  {/each}
</div>

<style>
  .tabs {
    position: relative;
    display: flex;
    height: var(--h-lg);
    margin-bottom: 20px;
    padding: 3px;
    border-radius: 999px;
    background: var(--color-track);
  }
  .thumb {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    border-radius: 999px;
    background: var(--color-thumb);
    box-shadow: var(--shadow-on-lift);
    transition: transform var(--dur-move) var(--ease-in-out);
  }
  .tab {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    padding: 0 12px;
    overflow: hidden;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-ink-2);
    font: inherit;
    font-size: var(--text-secondary);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
    transition: var(--tr-control);
  }
  .tab:hover {
    color: var(--color-ink);
  }
  .tab--on {
    color: var(--color-ink);
  }
  .tab:focus-visible {
    outline-offset: 0;
  }
</style>
