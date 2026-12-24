// The site's only script: the liquid, the live dictation demo and the direct download.
// Every page reads and works without it. The capsule is the app's own overlay code
// (`src/lib/overlay/stage.ts`), so the site always shows the animation the app has.
import type { DictationPhase, DictationState } from "$lib/ipc/types";
import { Stage, type Parts } from "$lib/overlay/stage";

const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

// ── Liquid ──────────────────────────────────────────────────────────────────
// A row of water columns: a spring to the rest level and a pull from the neighbours. It moves only
// when something disturbs it, and when it has settled there are no frames.

const COLUMNS = 90;
const REST = 80;
const W = 1200;
const H = 160;
/** The farthest the water goes from its rest shape. */
const SWING = 54;
/** The rest shape, the same as the path in the HTML (build.mjs, `restLevel`). */
const rest = (u: number, t: number): number => REST + 15 * Math.sin(u * 7.4 + 0.6 + t) + 7 * Math.sin(u * 15.1 + 2 - t * 1.4);

class Water {
  private y = new Float32Array(COLUMNS + 1);
  private v = new Float32Array(COLUMNS + 1);
  private phase = 0;
  private flow = 0;
  private raf = 0;
  private last = 0;
  private seen = false;

  constructor(
    private svg: SVGSVGElement,
    private path: SVGPathElement,
    private afloat: HTMLElement | null,
  ) {
    new IntersectionObserver(([e]) => {
      this.seen = e.isIntersecting;
      if (this.seen) this.wake();
    }).observe(svg);
    let from = 0;
    svg.parentElement!.addEventListener("pointermove", (e) => {
      const box = svg.getBoundingClientRect();
      const near = 1 - Math.min(1, Math.abs(e.clientY - box.top - box.height / 2) / 140);
      if (near > 0) this.push((e.clientX - box.left) / box.width, Math.max(-7, Math.min(7, (e.clientY - from) * 0.5)) * near, 3);
      from = e.clientY;
    });
  }

  /** Pushes the water at `u` (0…1) with a speed, over `reach` columns to each side. */
  push(u: number, speed: number, reach: number): void {
    const at = u * COLUMNS;
    for (let i = Math.max(0, Math.floor(at - reach * 2)); i <= Math.min(COLUMNS, at + reach * 2); i++) {
      this.v[i] += speed * Math.exp(-(((i - at) / reach) ** 2));
    }
    this.flow = Math.min(1, this.flow + Math.abs(speed) * 0.05);
    this.wake();
  }

  private wake(): void {
    if (this.raf || !this.seen || still) return;
    this.last = performance.now();
    this.raf = requestAnimationFrame(this.frame);
  }

  private frame = (now: number): void => {
    // Fixed steps, so a 144 Hz screen shows the same water as a 60 Hz one.
    const steps = Math.min(4, Math.max(1, Math.round((now - this.last) / 8)));
    this.last = now;
    let energy = this.flow;
    for (let s = 0; s < steps; s++) {
      for (let i = 0; i <= COLUMNS; i++) {
        const left = this.y[Math.max(0, i - 1)];
        const right = this.y[Math.min(COLUMNS, i + 1)];
        this.v[i] = (this.v[i] + 0.22 * (left + right - 2 * this.y[i]) - 0.004 * this.y[i]) * 0.985;
      }
      for (let i = 0; i <= COLUMNS; i++) {
        this.y[i] += this.v[i] * 0.5;
        energy = Math.max(energy, Math.abs(this.v[i]) * 0.2, Math.abs(this.y[i]) * 0.02);
      }
      this.phase += 0.011 * this.flow;
      this.flow *= 0.996;
    }
    this.draw();
    this.raf = this.seen && energy > 0.012 ? requestAnimationFrame(this.frame) : 0;
  };

  private level(i: number): number {
    // Bends over near the edges of the picture, so a big splash is never cut flat.
    return rest(i / COLUMNS, this.phase) + SWING * Math.tanh(this.y[i] / SWING);
  }

  private draw(): void {
    let d = `M0 ${H}V${this.level(0).toFixed(1)}`;
    for (let i = 1; i <= COLUMNS; i++) d += `L${((i * W) / COLUMNS).toFixed(1)} ${this.level(i).toFixed(1)}`;
    this.path.setAttribute("d", `${d}V${H}Z`);
    if (!this.afloat) return;
    // Up and down only: tilted, the two halves of the capsule would show their seam.
    const lift = this.level(COLUMNS / 2) - rest(0.5, 0);
    this.afloat.style.transform = `translateY(${(lift * 0.4).toFixed(2)}px)`;
  }
}

let hero: Water | null = null;
for (const svg of document.querySelectorAll<SVGSVGElement>(".wave")) {
  const afloat = svg.closest(".sea")?.querySelector<HTMLElement>("[data-afloat]") ?? null;
  const water = new Water(svg, svg.querySelector("path")!, afloat);
  if (afloat) hero = water;
}

// ── The demo ────────────────────────────────────────────────────────────────

const demo = document.querySelector<HTMLElement>("[data-demo]");
if (demo) {
  const parts = Object.fromEntries([...demo.querySelectorAll<HTMLElement>("[data-part]")].map((el) => [el.dataset.part, el])) as unknown as Parts;
  const stage = new Stage(parts, still);
  const text = demo.querySelector<HTMLElement>("[data-typed]")!;
  const key = demo.querySelector<HTMLButtonElement>("[data-key]")!;
  const phrases: string[] = JSON.parse(demo.dataset.demo!);
  let session = 0;
  let timers: ReturnType<typeof setTimeout>[] = [];
  let voice: ReturnType<typeof setInterval> | undefined;

  const after = (ms: number, run: () => void) => timers.push(setTimeout(run, ms));
  const send = (phase: DictationPhase, done = false) =>
    stage.setState({ phase, session, error: null, target: null, triggerMode: "auto", startedAt: null, notice: null, done } satisfies DictationState, () => 0);

  /** The loudness of someone talking, for the disc and for the water. */
  const talk = () => {
    const from = performance.now();
    voice = setInterval(() => {
      const s = (performance.now() - from) / 1000;
      const level = s < 0.4 ? 0.004 : 0.004 + 0.16 * Math.abs(Math.sin(s * 9.3)) * (0.55 + 0.45 * Math.sin(s * 2.7));
      stage.setLevel(session, level);
      hero?.push(0.5 + 0.2 * Math.sin(s * 1.9), (level - 0.05) * 14, 5);
    }, 33);
  };
  const hush = () => {
    clearInterval(voice);
    key.classList.remove("down");
  };

  /** One phrase from the press of the key to the text at the caret; returns how long it takes. */
  const dictate = (at: number, phrase: string): number => {
    after(at, () => {
      session += 1;
      key.classList.add("down");
      send("starting");
    });
    after(at + 120, () => {
      send("listening");
      talk();
    });
    const words = phrase.match(/\S+\s*/g) ?? [];
    words.forEach((_, i) => after(at + 850 + i * 250, () => stage.setText(session, words.slice(0, i + 1).join("").trimEnd())));
    const end = at + 850 + words.length * 250 + 350;
    after(end, () => {
      hush();
      send("transcribing");
    });
    after(end + 420, () => send("inserting"));
    after(end + 540, () => {
      text.append(`${text.textContent ? " " : ""}${phrase}`);
      send("idle", true);
    });
    return end + 540;
  };

  const play = () => {
    timers.forEach(clearTimeout);
    timers = [];
    hush();
    send("idle");
    text.textContent = "";
    let at = 300;
    for (const phrase of phrases) at = dictate(at, phrase) + 1500;
  };

  key.addEventListener("click", play);
  if (!still) {
    const start = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return;
      start.disconnect();
      void document.fonts.ready.then(play);
    }, { threshold: 0.4 });
    start.observe(demo);
  }
}

// ── Download ────────────────────────────────────────────────────────────────
// The link leads to the latest release. A click asks GitHub for the installer's own address, so the
// file starts at once; no answer in time, and the release page opens as usual. Other systems than
// Windows get the page, where they can see what there is.

if (/Windows/.test(navigator.userAgent)) {
  for (const a of document.querySelectorAll<HTMLAnchorElement>("a[data-download]")) {
    a.addEventListener("click", async (e) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey) return;
      e.preventDefault();
      let to = a.href;
      try {
        const r = await fetch("https://api.github.com/repos/prodbyEDDY/liqlip/releases/latest", { signal: AbortSignal.timeout(1500) });
        const release: { assets: { name: string; browser_download_url: string }[] } = await r.json();
        to = release.assets.find((f) => f.name.endsWith("-setup.exe"))?.browser_download_url ?? to;
      } catch {
        // The release page it is.
      }
      location.href = to;
    });
  }
}
