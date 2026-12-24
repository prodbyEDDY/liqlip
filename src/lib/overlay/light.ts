// The light that runs along the edge of the capsule while the text is processed: soft dabs placed
// on the outline, so it bends around the ends. Drawn twice: inside the capsule (white on the dark
// body, seen over any window) and around it (white in the dark theme, ink in the light one).
import { ORBIT_MS, clamp, mix, outline, outlineLength, sweep, type Ms } from "./motion";

/** Room around the capsule, px: the gap to the window edge. */
export const REACH = 24;
/** The first light appears on the top edge, right of the middle. */
const ORBIT_START = 0.29;
const DAB = 64;
const HALF = 7;

function dab(color: string): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = c.height = DAB;
  const ctx = c.getContext("2d", { willReadFrequently: true });
  if (!ctx) return c;
  const g = ctx.createRadialGradient(DAB / 2, DAB / 2, 0, DAB / 2, DAB / 2, DAB / 2);
  // A Gaussian that ends at zero.
  for (let i = 0; i <= 10; i++) {
    const a = Math.exp(-4.2 * (i / 10) ** 2) * (1 - (i / 10) ** 4);
    g.addColorStop(i / 10, `rgb(0 0 0 / ${a.toFixed(4)})`);
  }
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, DAB, DAB);
  ctx.globalCompositeOperation = "source-in";
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, DAB, DAB);
  return c;
}

export class Light {
  private out: CanvasRenderingContext2D | null;
  private in: CanvasRenderingContext2D | null;
  private outer: HTMLCanvasElement | null = null;
  private inner: HTMLCanvasElement | null = null;
  private color = "";
  private lit = false;

  constructor(
    private halo: HTMLCanvasElement,
    private rim: HTMLCanvasElement,
    private box: { width: number; height: number },
  ) {
    this.out = halo.getContext("2d", { willReadFrequently: true });
    this.in = rim.getContext("2d", { willReadFrequently: true });
  }

  /** `width` of the capsule, `power` 0..1, `claude` 0 = orbit … 1 = sweep. */
  draw(width: number, power: number, claude: number, orbitSince: Ms, sweepSince: Ms): void {
    if (power <= 0.002) return this.clear();
    if (!this.out || !this.in) return;
    if (!this.lit) this.prepare();
    this.lit = true;
    const { height } = this.box;
    const length = outlineLength(width, height);
    // Around the circle the two lights are shorter: they must stay two.
    const long = clamp((width - height) / 160);
    const gap = mix(3, 8, long) / length;
    const radius = mix(15, 22, long);

    const lights: [at: number, power: number][] = [];
    if (claude < 1) {
      const s = ORBIT_START + orbitSince / ORBIT_MS;
      lights.push([s, 1 - claude], [s + 0.5, 1 - claude]);
    }
    if (claude > 0) {
      const s = sweep(sweepSince) / 2;
      lights.push([s, claude], [-s, claude]);
    }

    const [out, rim] = [this.out, this.in];
    const [ow, oh] = [this.box.width + 2 * REACH, height + 2 * REACH];
    out.setTransform(this.halo.width / ow, 0, 0, this.halo.height / oh, this.halo.width / 2, this.halo.height / 2);
    out.clearRect(-ow / 2, -oh / 2, ow, oh);
    const dpr = this.rim.height / height;
    rim.setTransform(dpr, 0, 0, dpr, this.rim.width / 2, this.rim.height / 2);
    rim.clearRect(-this.box.width / 2, -height / 2, this.box.width, height);
    rim.save();
    rim.beginPath();
    rim.roundRect(-width / 2, -height / 2, Math.max(0, width), height, height / 2);
    rim.clip();
    for (const [at, share] of lights) {
      for (let j = -HALF; j <= HALF; j++) {
        const [x, y] = outline(width, height, at + j * gap);
        const a = power * share * Math.exp(-0.5 * (j / 3.4) ** 2);
        out.globalAlpha = a * mix(0.15, 0.13, claude);
        if (this.outer) out.drawImage(this.outer, x - radius, y - radius, radius * 2, radius * 2);
        rim.globalAlpha = a * 0.075;
        if (this.inner) rim.drawImage(this.inner, x - radius, y - radius, radius * 2, radius * 2);
      }
    }
    rim.restore();
  }

  private clear(): void {
    if (!this.lit) return;
    this.lit = false;
    for (const ctx of [this.out, this.in]) {
      ctx?.resetTransform();
      ctx?.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
    }
  }

  /** Sizes and colour for this appearance: the theme and the monitor may have changed. */
  private prepare(): void {
    const dpr = devicePixelRatio || 1;
    this.rim.width = Math.round(this.box.width * dpr);
    this.rim.height = Math.round(this.box.height * dpr);
    // Nothing sharp in it: half the pixels are enough.
    this.halo.width = Math.round((this.box.width + 2 * REACH) / 2);
    this.halo.height = Math.round((this.box.height + 2 * REACH) / 2);
    const color = getComputedStyle(this.halo).color;
    if (color !== this.color) {
      this.color = color;
      this.outer = dab(color);
      this.inner ??= dab("#fff");
    }
  }
}
