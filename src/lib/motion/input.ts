// What the user acted with last: `<html data-input="key | pointer">`. app.css drops the
// durations of everything that answers a key (design-system.md §6): a menu opened with Ctrl+K
// is there at once, the same menu opened with the mouse grows from the pointer.

export function setInput(kind: "key" | "pointer"): void {
  const root = document.documentElement;
  // Only on a change: the attribute restyles the page.
  if (root.dataset.input !== kind) root.dataset.input = kind;
}

/** Once per window, before mount. Capture phase: the mark is set before anything reacts. */
export function trackInput(): void {
  addEventListener("keydown", () => setInput("key"), { capture: true, passive: true });
  addEventListener("pointerdown", () => setInput("pointer"), { capture: true, passive: true });
}
