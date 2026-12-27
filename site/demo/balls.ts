// What the recording demo records: three marbles on a table. One of them can be taken and thrown.

/** x, y and radius, in heights of the picture; the home places are those of the picture in the shelf. */
const BALLS = [
  { hue: ["#ff8a70", "#f2553b", "#8f2416", "#4a1410"], r: 0.255, home: [0.5, 0.56] },
  { hue: ["#8d8bff", "#4540e0", "#23208c", "#131246"], r: 0.18, home: [1.02, 0.36] },
  { hue: ["#ffe27a", "#efb634", "#8d6613", "#4d380c"], r: 0.115, home: [0.9, 0.79] },
] as const;

/** Where every marble is: x, y, x, y, … */
export type Frame = number[];
export const HOME: Frame = BALLS.flatMap((b) => b.home);

export function paint(canvas: HTMLCanvasElement, at: Frame): void {
  const ctx = canvas.getContext("2d")!;
  const { width, height: h } = canvas;
  const table = ctx.createLinearGradient(0, 0, 0, h);
  table.addColorStop(0, "#ffd0ba");
  table.addColorStop(1, "#ebdcf8");
  ctx.fillStyle = table;
  ctx.fillRect(0, 0, width, h);
  const disc = (x: number, y: number, r: number, fill: CanvasGradient) => {
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, 7);
    ctx.fill();
  };
  const soft = (x: number, y: number, r: number, stops: [number, string][]) => {
    const g = ctx.createRadialGradient(x, y, 0, x, y, r);
    for (const [where, color] of stops) g.addColorStop(where, color);
    return g;
  };
  BALLS.forEach(({ r: radius }, i) => {
    const [x, y, r] = [at[i * 2] * h, at[i * 2 + 1] * h, radius * h];
    disc(x + r * 0.16, y + r * 0.24, r * 1.25, soft(x + r * 0.16, y + r * 0.24, r * 1.25, [[0.6, "rgb(90 50 80 / 0.42)"], [1, "rgb(90 50 80 / 0)"]]));
  });
  BALLS.forEach(({ r: radius, hue }, i) => {
    const [x, y, r] = [at[i * 2] * h, at[i * 2 + 1] * h, radius * h];
    const g = ctx.createRadialGradient(x - r * 0.32, y - r * 0.38, 0, x - r * 0.1, y - r * 0.12, r * 1.12);
    hue.forEach((color, n) => g.addColorStop([0, 0.36, 0.86, 1][n], color));
    disc(x, y, r, g);
    disc(x - r * 0.28, y - r * 0.34, r * 0.22, soft(x - r * 0.28, y - r * 0.34, r * 0.22, [[0, "rgb(255 255 255 / 0.95)"], [0.35, "rgb(255 255 255 / 0.6)"], [1, "rgb(255 255 255 / 0)"]]));
  });
}

/** The table at work: `wide` is its width in heights. */
export class Table {
  at: Frame = [...HOME];
  private speed: Frame = HOME.map(() => 0);
  /** Where the hand holds the first marble. */
  hand: { x: number; y: number } | null = null;
  /** The marbles go back to their places. */
  home = false;

  constructor(private wide: number) {}

  step(dt: number): void {
    const { at, speed, hand } = this;
    if (hand) {
      // The speed of the hand stays in the marble when it lets go.
      for (const [i, to] of [hand.x, hand.y].entries()) {
        speed[i] += ((to - at[i]) / dt - speed[i]) * 0.35;
        at[i] = to;
      }
    }
    for (let i = hand ? 2 : 0; i < at.length; i++) {
      if (this.home) speed[i] += (HOME[i] - at[i]) * 40 * dt;
      speed[i] *= Math.exp(-dt * (this.home ? 9 : 0.45));
      at[i] += speed[i] * dt;
    }
    BALLS.forEach(({ r }, i) => {
      for (const [n, end] of [[i * 2, this.wide], [i * 2 + 1, 1]] as const) {
        if (at[n] < r) [at[n], speed[n]] = [r, Math.abs(speed[n]) * 0.86];
        if (at[n] > end - r) [at[n], speed[n]] = [end - r, -Math.abs(speed[n]) * 0.86];
      }
    });
    if (this.home) return;
    for (let a = 0; a < BALLS.length; a++)
      for (let b = a + 1; b < BALLS.length; b++) {
        const [dx, dy] = [at[b * 2] - at[a * 2], at[b * 2 + 1] - at[a * 2 + 1]];
        const far = Math.hypot(dx, dy) || 1;
        const deep = BALLS[a].r + BALLS[b].r - far;
        if (deep <= 0) continue;
        const [nx, ny, ma, mb] = [dx / far, dy / far, BALLS[a].r ** 2, BALLS[b].r ** 2];
        // What is held does not give way.
        const share = hand && a === 0 ? 0 : mb / (ma + mb);
        at[a * 2] -= nx * deep * share;
        at[a * 2 + 1] -= ny * deep * share;
        at[b * 2] += nx * deep * (1 - share);
        at[b * 2 + 1] += ny * deep * (1 - share);
        const meet = (speed[a * 2] - speed[b * 2]) * nx + (speed[a * 2 + 1] - speed[b * 2 + 1]) * ny;
        if (meet <= 0) continue;
        speed[a * 2] -= 1.92 * meet * share * nx;
        speed[a * 2 + 1] -= 1.92 * meet * share * ny;
        speed[b * 2] += 1.92 * meet * (1 - share) * nx;
        speed[b * 2 + 1] += 1.92 * meet * (1 - share) * ny;
      }
  }
}
