// The motion primitives of the dictation overlay (pure, tested in tests/dictationMotion.test.mjs).
// Everything is a function of time or continues from its current value, so any moment of any
// animation can be interrupted without a jump. Values were measured on the reference video.

/** Milliseconds of `performance.now()` / requestAnimationFrame. */
export type Ms = number;
export type Ease = (t: number) => number;

/** CSS `cubic-bezier(x1, y1, x2, y2)`. */
export function bezier(x1: number, y1: number, x2: number, y2: number): Ease {
  const at = (a: number, b: number, t: number) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  return (x) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    // x(t) is monotonic: bisection is exact enough and cannot diverge.
    let lo = 0;
    let hi = 1;
    for (let i = 0; i < 22; i++) {
      const mid = (lo + hi) / 2;
      if (at(x1, x2, mid) < x) lo = mid;
      else hi = mid;
    }
    return at(y1, y2, (lo + hi) / 2);
  };
}

export const linear: Ease = (t) => t;
export const easeOut = bezier(0.2, 0.75, 0.25, 1);
export const easeInOut = bezier(0.45, 0, 0.35, 1);
export const easeRewind = bezier(0.16, 0.75, 0.25, 1);

export const clamp = (v: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, v));
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;

/** A value on its way to a target in a known time. */
export class Tween {
  private from: number;
  private start: Ms = 0;
  private ms = 0;
  private ease: Ease = linear;

  constructor(public target: number) {
    this.from = target;
  }

  /** Continue from where the value is; asked for the same target again, it goes on as it was. */
  to(target: number, now: Ms, ms: number, ease: Ease = easeOut, delay = 0): void {
    if (target === this.target) return;
    this.from = this.at(now);
    [this.target, this.start, this.ms, this.ease] = [target, now + delay, ms, ease];
  }

  set(value: number): void {
    [this.from, this.target, this.ms] = [value, value, 0];
  }

  at(now: Ms): number {
    if (this.ms <= 0 || now >= this.start + this.ms) return this.target;
    return mix(this.from, this.target, this.ease(clamp((now - this.start) / this.ms)));
  }

  done(now: Ms): boolean {
    return this.ms <= 0 || now >= this.start + this.ms;
  }
}

/** Longest step of the integration, s. */
const STEP = 1 / 240;

/** A unit mass on a spring. The target may move at any time: position and speed go on. */
export class Spring {
  speed = 0;
  target: number;

  constructor(
    public value: number,
    public stiffness: number,
    public damping: number,
  ) {
    this.target = value;
  }

  /** `seconds` since the last step. */
  step(seconds: number): number {
    for (let left = seconds; left > 1e-9; left -= STEP) {
      const dt = Math.min(STEP, left);
      this.speed += ((this.target - this.value) * this.stiffness - this.speed * this.damping) * dt;
      this.value += this.speed * dt;
    }
    if (Math.abs(this.target - this.value) < 0.05 && Math.abs(this.speed) < 2) this.set(this.target);
    return this.value;
  }

  set(value: number): void {
    [this.value, this.target, this.speed] = [value, value, 0];
  }

  get still(): boolean {
    return this.speed === 0 && this.value === this.target;
  }
}

/** The breath of the text while it is processed: a dip to 0.6, back, a rest. */
const PULSE_MS = 1500;
export function pulse(since: Ms): number {
  const t = (Math.max(0, since) % PULSE_MS) / PULSE_MS;
  if (t < 0.17) return mix(1, 0.6, easeInOut(t / 0.17));
  if (t < 0.37) return mix(0.6, 1, easeInOut((t - 0.17) / 0.2));
  return 1;
}

/** One turn of the light around the capsule while the text is recognised. */
export const ORBIT_MS = 4533;
/** Claude: there and back. */
export const SWEEP_MS = 2600;
/** 0 = left end … 1 = right end. */
export function sweep(since: Ms): number {
  return (1 - Math.cos((Math.max(0, since) / SWEEP_MS) * Math.PI * 2)) / 2;
}

/** A point of a pill's outline, from its centre. `s` 0..1 runs clockwise from the left end. */
export function outline(width: number, height: number, s: number): [x: number, y: number] {
  const r = Math.min(width, height) / 2;
  const line = Math.max(0, width - 2 * r);
  const arc = (Math.PI * r) / 2;
  let d = (s - Math.floor(s)) * (2 * line + 4 * arc);
  const half = line / 2;
  if (d < arc) return [-half - r * Math.cos(d / r), -r * Math.sin(d / r)];
  if ((d -= arc) < line) return [-half + d, -r];
  if ((d -= line) < 2 * arc) return [half + r * Math.sin(d / r), -r * Math.cos(d / r)];
  if ((d -= 2 * arc) < line) return [half - d, r];
  d -= line;
  return [-half - r * Math.sin(d / r), r * Math.cos(d / r)];
}

/** Length of that outline. */
export function outlineLength(width: number, height: number): number {
  const r = Math.min(width, height) / 2;
  return 2 * Math.max(0, width - 2 * r) + 2 * Math.PI * r;
}

/** `filter` for a blur of `px`, in three steps: every radius is a GPU program of its own, compiled
 *  (30–60 ms) when it is first seen, and nobody sees a finer step in a fade this short. */
export function blurred(px: number): string {
  const step = Math.min(3, Math.ceil(px - 0.25));
  return step <= 0 ? "none" : `blur(${step}px)`;
}
