// The liquid of the Liqlip cap in a 28 px disc: it is poured in, rises and splashes with the voice,
// gathers into one drop while the text is processed. One small canvas; every shape is the same
// list of points, so any shape flows into any other.
import { clamp, mix } from "./motion";
import { LevelShaper } from "./view";

const SIZE = 28;
const R = SIZE / 2;
const POINTS = 36;
/** Half the side of the drop and the radius of its corners. */
const DROP = 4.25;
const CORNER = 3;
/** Two waves run against each other (px, px, px/s). */
const WAVES = [
  { period: 31, height: 1, speed: 9 },
  { period: 19, height: 0.65, speed: -7 },
];
const REST = 0.24;
const REACH = 0.52;
const ATTACK = 0.065;
const RELEASE = 0.29;
/** The wall hears the voice this much later than the middle, s. */
const LAG = 0.1;
const BREATH_MS = 700;
/** Samples of the level, enough for LAG at 144 Hz. */
const MEMORY = 32;

/** From the left wall to the right one, denser at the walls. */
const X = Array.from({ length: POINTS + 1 }, (_, i) => -Math.cos((Math.PI * i) / POINTS));

export class Liquid {
  private ctx: CanvasRenderingContext2D | null;
  private shaper = new LevelShaper();
  private smooth = 0;
  private voice = 0;
  private clock = 0;
  private past: { at: number; v: number }[] = [];
  private time = 0;
  private scale = 0;

  constructor(
    private canvas: HTMLCanvasElement,
    private still: boolean,
    /** Drawn this many times larger than the 28 px of the overlay. */
    private zoom = 1,
  ) {
    this.ctx = canvas.getContext("2d", { willReadFrequently: true });
  }

  /** An empty disc and a silent room. */
  reset(): void {
    this.shaper = new LevelShaper();
    [this.smooth, this.voice, this.past] = [0, 0, []];
  }

  /** `level` — microphone RMS, `poured` — 0 empty … 1 filled, `drop` — 0 liquid … 1 drop,
   *  `lean` — the drop's place, px, `size` — its scale. */
  draw(dt: number, level: number, poured: number, drop: number, lean: number, size: number): void {
    const ctx = this.ctx;
    if (!ctx) return;
    this.time += dt;
    // Levels come 30 times a second: ride over the steps.
    this.smooth += (level - this.smooth) * (1 - Math.exp(-dt / 0.03));
    const want = dt > 0 ? this.shaper.step(this.smooth, dt) : this.voice;
    this.voice += (want - this.voice) * (1 - Math.exp(-dt / (want > this.voice ? ATTACK : RELEASE)));
    this.clock += dt * (0.7 + 2.6 * this.voice);
    this.past.unshift({ at: this.time, v: this.voice });
    if (this.past.length > MEMORY) this.past.pop();

    const breath = this.still ? 0 : 0.018 * Math.sin((this.time * 1000 * Math.PI * 2) / BREATH_MS);
    const wave = this.still ? 0 : 0.8 + 1.4 * this.voice;
    const top: number[] = [];
    const bottom: number[] = [];
    for (const u of X) {
      const x = u * R;
      const wall = Math.sqrt(Math.max(0, R * R - x * x));
      const v = this.still ? this.voice : this.heard(u * u * LAG);
      let y = R - SIZE * poured * (REST + breath + REACH * v);
      for (const w of WAVES) y += wave * w.height * Math.sin(((x + this.clock * w.speed) / w.period) * Math.PI * 2) * 0.6;
      const side = Math.max(0, Math.abs(u) * DROP - (DROP - CORNER));
      const half = DROP - CORNER + Math.sqrt(Math.max(0, CORNER * CORNER - side * side));
      const flat = Math.abs(u) === 1 ? 0 : half;
      top.push(mix(clamp(y, -wall, wall), -flat * size, drop));
      bottom.push(mix(wall, flat * size, drop));
    }

    const scale = (devicePixelRatio || 1) * this.zoom;
    if (scale !== this.scale) {
      this.scale = scale;
      this.canvas.width = this.canvas.height = Math.round(SIZE * scale);
    }
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.clearRect(0, 0, SIZE, SIZE);
    ctx.fillStyle = "#fff";
    ctx.beginPath();
    const px = (i: number) => R + mix(X[i] * R, lean + X[i] * DROP * size, drop);
    X.forEach((_, i) => ctx.lineTo(px(i), R + top[i]));
    for (let i = POINTS; i >= 0; i--) ctx.lineTo(px(i), R + bottom[i]);
    ctx.fill();
  }

  /** The voice `ago` seconds earlier. */
  private heard(ago: number): number {
    const at = this.time - ago;
    for (let i = 1; i < this.past.length; i++) {
      const [b, a] = [this.past[i - 1], this.past[i]];
      if (a.at <= at) return mix(a.v, b.v, b.at > a.at ? (at - a.at) / (b.at - a.at) : 1);
    }
    return this.past.at(-1)?.v ?? 0;
  }
}
