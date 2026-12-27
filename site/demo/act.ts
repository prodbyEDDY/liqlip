// The hands of a demo: a cursor, a mouse and a keyboard that drive the real windows of the app, and a
// clock that stands still while most of the frame is off screen.

export const lang = document.documentElement.lang as "en" | "ru";
/** The narrow scene, for phones. */
export const small = innerWidth < 1000;

let seen = false;
let wake: (() => void)[] = [];
new IntersectionObserver(
  ([e]) => {
    seen = e.isIntersecting;
    if (seen) for (const run of wake.splice(0)) run();
  },
  { threshold: 0.35 },
).observe(document.documentElement);

export async function wait(ms: number): Promise<void> {
  await new Promise((r) => setTimeout(r, ms));
  if (!seen) await new Promise<void>((r) => wake.push(r));
}

/** The page lights the keys of the caption up. */
export const tell = (message: "ready" | "down" | "up"): void => parent.postMessage({ demo: message }, location.origin);

/** Plays `scene` again and again. */
export async function loop(scene: () => Promise<void>): Promise<void> {
  tell("ready");
  await wait(600);
  for (;;) await scene();
}

// ── Keyboard ────────────────────────────────────────────────────────────────

type Mods = Partial<Pick<KeyboardEventInit, "altKey" | "ctrlKey" | "shiftKey">>;

export function key(code: string, mods: Mods = {}, target: EventTarget = document.body): void {
  const name = code.startsWith("Key") ? code.slice(3).toLowerCase() : code;
  for (const type of ["keydown", "keyup"]) target.dispatchEvent(new KeyboardEvent(type, { code, key: name, bubbles: true, cancelable: true, ...mods }));
}

/** The shortcut from the caption: seen going down, then it acts. */
export async function shortcut(act: () => void): Promise<void> {
  tell("down");
  await wait(260);
  act();
  setTimeout(() => tell("up"), 200);
}

export async function type(input: HTMLInputElement, text: string): Promise<void> {
  for (const letter of text) {
    input.value += letter;
    input.dispatchEvent(new InputEvent("input", { bubbles: true, data: letter, inputType: "insertText" }));
    await wait(70 + Math.random() * 60);
  }
}

// ── Mouse ───────────────────────────────────────────────────────────────────

// There is no real pointer to capture: remember who asked, send it the moves.
let captured: Element | null = null;
Element.prototype.setPointerCapture = function () {
  captured = this;
};
Element.prototype.hasPointerCapture = function () {
  return captured === this;
};
Element.prototype.releasePointerCapture = function () {
  captured = null;
};

const ARROW = '<path d="M1 1v17.5l4.3-4 2.9 6.6 3-1.3-2.9-6.5h5.8z" fill="#fff" stroke="#000" stroke-width="1.2" stroke-linejoin="round"/>';
const CROSS = '<path d="M12 2v20M2 12h20" stroke="#fff" stroke-width="3"/><path d="M12 2v20M2 12h20" stroke="#000" stroke-width="1"/>';

export class Mouse {
  private el = document.createElement("div");
  private down = false;
  private shape = "";
  /** What goes along with the cursor. */
  onmove: ((x: number, y: number) => void) | null = null;

  constructor(
    public x: number,
    public y: number,
  ) {
    this.el.style.cssText = "position:fixed;left:0;top:0;z-index:99;width:24px;height:24px;pointer-events:none;will-change:transform";
    document.body.append(this.el);
    this.draw();
  }

  private send(type: string, buttons: number): void {
    const target = captured ?? document.elementFromPoint(this.x, this.y) ?? document.body;
    const init = { clientX: this.x, clientY: this.y, screenX: this.x, screenY: this.y, bubbles: true, cancelable: true, button: type.endsWith("move") ? -1 : 0, buttons, pointerId: 1, isPrimary: true, pointerType: "mouse" };
    target.dispatchEvent(new PointerEvent(type, init));
  }

  private draw(): void {
    const under = document.elementFromPoint(this.x, this.y);
    const cross = !!under && /crosshair|url/.test(getComputedStyle(captured ?? under).cursor);
    const shape = cross ? CROSS : ARROW;
    if (shape !== this.shape) this.el.innerHTML = `<svg width="24" height="24" viewBox="0 0 24 24" fill="none">${(this.shape = shape)}</svg>`;
    this.el.style.transform = `translate(${this.x - (cross ? 12 : 1)}px,${this.y - (cross ? 12 : 1)}px)`;
  }

  /** A hand's way: it starts and stops softly and bends a little. */
  async to(x: number, y: number, ms: number, bend = 0.06): Promise<void> {
    const [x0, y0, from] = [this.x, this.y, performance.now()];
    for (let t = 0; t < 1; ) {
      await new Promise(requestAnimationFrame);
      t = Math.min(1, (performance.now() - from) / ms);
      const e = t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2;
      const arc = Math.sin(Math.PI * e) * bend;
      this.x = x0 + (x - x0) * e - (y - y0) * arc;
      this.y = y0 + (y - y0) * e + (x - x0) * arc;
      this.send("pointermove", this.down ? 1 : 0);
      this.draw();
      this.onmove?.(this.x, this.y);
    }
  }

  async drag(x: number, y: number, ms: number, bend = 0): Promise<void> {
    this.down = true;
    this.send("pointerdown", 1);
    await wait(120);
    await this.to(x, y, ms, bend);
    await wait(160);
    this.down = false;
    this.send("pointerup", 0);
    captured = null;
    this.draw();
  }

  /** A press where the cursor stands, for what listens to the pointer and not to a click. */
  press(): Promise<void> {
    return this.drag(this.x + 1, this.y, 40);
  }

  async click(el: HTMLElement): Promise<void> {
    const box = el.getBoundingClientRect();
    await this.to(box.x + box.width / 2, box.y + box.height / 2, 700);
    await wait(180);
    el.click();
    this.draw();
  }
}
