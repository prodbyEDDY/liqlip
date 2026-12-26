// Arrow keys between things that stand in no regular grid: cards of different widths, the pieces
// of the tray menu. Pure part: `nearest`.

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

const WAYS: Readonly<Record<string, readonly [number, number]>> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** The box to go to from `from`: the closest one that way, a step aside counts 2.5 times. −1 — none. */
export function nearest(from: Box, boxes: readonly Box[], [dx, dy]: readonly [number, number]): number {
  let best = -1;
  let least = Infinity;
  boxes.forEach((b, i) => {
    const x = b.x + b.w / 2 - from.x - from.w / 2;
    const y = b.y + b.h / 2 - from.y - from.h / 2;
    const ahead = x * dx + y * dy;
    if (ahead < 10) return;
    const cost = ahead + 2.5 * Math.abs(dx ? y : x);
    if (cost < least) [least, best] = [cost, i];
  });
  return best;
}

/** Moves the focus between the elements of `root` that match `items`. `true` — the key was an arrow. */
export function moveFocus(e: KeyboardEvent, root: HTMLElement, items: string): boolean {
  const way = WAYS[e.key];
  if (!way || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return false;
  const all = [...root.querySelectorAll<HTMLElement>(items)];
  const box = (el: Element): Box => {
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y, w: r.width, h: r.height };
  };
  e.preventDefault();
  const at = all.indexOf(document.activeElement as HTMLElement);
  const next = at < 0 ? 0 : nearest(box(all[at]), all.map(box), way);
  all[next]?.focus();
  return true;
}
