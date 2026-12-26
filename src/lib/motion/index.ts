// The JS side of the motion tokens (src/app.css, docs/design-system.md §6) — for Svelte
// transitions, which cannot read CSS variables. tests/motion.test.mjs keeps the two equal.
import { quintOut } from "svelte/easing";
import type { TransitionConfig } from "svelte/transition";

/** Durations, ms (`--dur-*`). */
export const duration = {
  /** A neighbour taking a new place. */
  move: 200,
  /** What comes by itself: toasts, HUD, QAO cards, the hover shelf. */
  notice: 240,
  /** A card growing into the head of its page. */
  flow: 320,
  /** Anything leaving: always faster than it came. */
  exit: 140,
} as const;

/** Before the first tooltip of a group, ms (`--tip-delay`). */
export const TIP_DELAY = 450;

/** True when the user asked the OS to reduce motion. */
export function prefersReducedMotion(): boolean {
  return (
    typeof matchMedia !== "undefined" &&
    matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/** Duration of a movement: 0 when reduced motion is requested. */
export function motionDuration(ms: number): number {
  return prefersReducedMotion() ? 0 : ms;
}

/**
 * A fade with a short travel, for `in:` / `out:` of what comes and goes by itself (toasts, QAO
 * cards). Under reduced motion only the fade is left. `translate` (not `transform`) composes with
 * the element's own transform. `quintOut` is `--ease-out`.
 */
export function drift(
  _node: Element,
  { x = 0, y = 0, duration: d = duration.exit }: { x?: number; y?: number; duration?: number } = {},
): TransitionConfig {
  const still = prefersReducedMotion();
  return {
    duration: d,
    easing: quintOut,
    css: (t, u) => `opacity:${t};${still ? "" : `translate:${u * x}px ${u * y}px;`}`,
  };
}
