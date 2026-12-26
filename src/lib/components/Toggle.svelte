<script lang="ts">
  // On/off switch: a capsule track with a circular knob inset 2 px (concentric by
  // construction). `id` and `describedby` let a settings row label and describe it.
  interface Props {
    checked: boolean;
    onChange?: (checked: boolean) => void;
    disabled?: boolean;
    ariaLabel?: string;
    id?: string;
    describedby?: string;
  }
  let { checked, onChange, disabled = false, ariaLabel, id, describedby }: Props = $props();
</script>

<button
  type="button"
  role="switch"
  {id}
  aria-checked={checked}
  aria-label={ariaLabel}
  aria-describedby={describedby}
  class="toggle"
  class:toggle--on={checked}
  {disabled}
  onclick={() => onChange?.(!checked)}
>
  <span class="toggle__knob"></span>
</button>

<style>
  .toggle {
    position: relative;
    flex: 0 0 auto;
    width: 40px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--color-toggle-track);
    transition: var(--tr-control);
  }
  /* The switch is 24 px tall, the place to hit is 44. */
  .toggle::after {
    position: absolute;
    inset: -10px -12px;
    content: "";
  }
  .toggle:hover:not(:disabled) {
    background: color-mix(in srgb, var(--color-ink) 28%, transparent);
  }
  .toggle--on,
  .toggle--on:hover:not(:disabled) {
    background: var(--color-ink);
  }
  .toggle--on:hover:not(:disabled) {
    background: var(--color-ink-hover);
  }
  .toggle:disabled {
    opacity: 0.45;
  }
  .toggle__knob {
    position: absolute;
    top: 2px;
    bottom: 2px;
    left: 2px;
    right: 18px;
    border-radius: 999px;
    background: #ffffff; /* light: a white knob on both tracks */
    box-shadow: var(--shadow-on-lift);
    transition:
      left var(--dur-lead) var(--ease-out),
      right var(--dur-flow) var(--ease-out),
      scale var(--dur-press) var(--ease-out);
  }
  /* The knob flows over: the edge in front runs ahead, the other one catches up. */
  .toggle--on .toggle__knob {
    right: 2px;
    left: 18px;
    transition:
      left var(--dur-flow) var(--ease-out),
      right var(--dur-lead) var(--ease-out),
      scale var(--dur-press) var(--ease-out);
  }
  /* Dark: a light knob on the dark OFF track, a dark knob on the near-white ON track. */
  :global([data-theme="dark"]) .toggle__knob {
    background: var(--color-ink-2);
  }
  :global([data-theme="dark"]) .toggle--on .toggle__knob {
    background: var(--color-paper);
  }
  /* Held: the knob stretches a little under the finger. Transitions only — a switch flipped
     back half-way turns around where it is. */
  .toggle:active:not(:disabled) .toggle__knob {
    scale: 1.15 1;
  }
</style>
