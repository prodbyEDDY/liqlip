// The Mac side of the UI: one place that knows about it, so the windows keep speaking "Ctrl".
//
// In the app "Ctrl" is the main modifier, as on Windows. On a Mac that is Cmd: `initPlatform`
// swaps `ctrlKey` and `metaKey` of the events once, and `keycap` / `macText` print the keys the
// Mac way. Two exceptions, because the system takes Cmd+Tab and Cmd+Space: there the real Control
// key stays Ctrl. Global shortcuts ("Alt + V" in the settings) are never swapped: their "Ctrl" is
// Control and "Super" is Cmd — `physicalModifiers`, `globalKeycap`.

/** Node has a `navigator` too: the unit tests always speak Windows. */
export const isMac: boolean = typeof document !== "undefined" && typeof navigator !== "undefined" && /Mac/.test(navigator.userAgent);

/** Media of the `liq` scheme: `http://liq.localhost/…` in WebView2, `liq://localhost/…` in WKWebView. */
export const LIQ_BASE: string = isMac ? "liq://localhost" : "http://liq.localhost";

const REAL_CONTROL: ReadonlySet<string> = new Set(["Tab", "Space"]);

/** Swap the two flags on a prototype; `keep` = this event tells the truth. */
function swap(proto: object, keep: (e: Event) => boolean): void {
  const ctrl = Object.getOwnPropertyDescriptor(proto, "ctrlKey")?.get;
  const meta = Object.getOwnPropertyDescriptor(proto, "metaKey")?.get;
  if (!ctrl || !meta) return;
  Object.defineProperty(proto, "ctrlKey", { configurable: true, enumerable: true, get(this: Event) { return (keep(this) ? ctrl : meta).call(this); } });
  Object.defineProperty(proto, "metaKey", { configurable: true, enumerable: true, get(this: Event) { return (keep(this) ? meta : ctrl).call(this); } });
}

let ready = false;

/** Once per window, before anything listens to the keyboard (`initAppearance`). */
export function initPlatform(): void {
  if (!isMac || ready) return;
  ready = true;
  document.documentElement.dataset.os = "mac";
  swap(KeyboardEvent.prototype, (e) => REAL_CONTROL.has((e as KeyboardEvent).code));
  swap(MouseEvent.prototype, () => false);
}

/** The keys that are really down, for recording a global shortcut. */
export function physicalModifiers(e: Pick<KeyboardEvent, "ctrlKey" | "metaKey"> & { code?: string }): { ctrl: boolean; meta: boolean } {
  const swapped = ready && !REAL_CONTROL.has(e.code ?? "");
  return swapped ? { ctrl: e.metaKey, meta: e.ctrlKey } : { ctrl: e.ctrlKey, meta: e.metaKey };
}

/** Is this the main modifier itself (its own keydown / keyup)? */
export function isMainModifier(e: Pick<KeyboardEvent, "key" | "code">): boolean {
  return isMac ? e.key === "Meta" || e.code.startsWith("Meta") : e.key === "Control" || e.code.startsWith("Control");
}

const SYMBOLS: Record<string, string> = { Ctrl: "⌘", Alt: "⌥", Shift: "⇧" };

/** Shortcuts inside a text, as Mac users read them: "Copy (Ctrl+Shift+C)" → "Copy (⌘⇧C)". */
export function macText(s: string): string {
  return s
    .replace(/\bCtrl(?=(\s*\+\s*|\s)(Shift(\s*\+\s*|\s))?(Tab|Space)\b)/g, "⌃")
    .replace(/\b(Ctrl|Alt|Shift)\b/g, (k) => SYMBOLS[k])
    .replace(/([⌘⌥⇧⌃])\s*\+\s*/g, "$1");
}

/** A shortcut of the app for a keycap: "Ctrl K" → "⌘ K". */
export function keycap(keys: string): string {
  return isMac ? macText(keys) : keys;
}

/** The same for a chord given key by key. */
export function keycaps(keys: string[]): string[] {
  return isMac ? macText(keys.join("\u0000 ").replaceAll("\u0000", "")).split(" ") : keys;
}

const GLOBAL: Record<string, string> = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Super: "⌘" };

/** One key of a global shortcut ("Super" is the Win key on Windows). */
export function globalKeycap(key: string): string {
  return isMac ? (GLOBAL[key] ?? key) : key === "Super" ? "Win" : key;
}
