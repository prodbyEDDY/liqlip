// The choreography of the dictation overlay (docs/dictation.md §6.3): one requestAnimationFrame
// loop that writes transforms and opacities. Every part continues from where it is, so a new
// dictation takes over a leaving capsule without a jump. When nothing moves there are no frames.
//
//   circle (listening) → capsule (first word) → rewind + light (processing) → check → gone
//   nowhere to put the text: … processing → the capsule grows away from the edge into a card → check
//
// The width is never laid out: the body is two halves of one pill, each clipped at the centre and
// moved apart by a transform (`half`), so the ends, the shadow and the text stay undistorted.
import type { DictationState } from "$lib/ipc/types";
import { Light } from "./light";
import { Line } from "./line";
import { Liquid } from "./liquid";
import { Spring, Tween, blurred, clamp, easeInOut, easeOut, easeRewind, linear, mix, pulse, sweep, type Ms } from "./motion";
import { CARD_EXIT_MS, DONE_MS, EXIT_MS, READ_MS, isTimed, isVisible, messageOf } from "./view";

export const BODY = { width: 400, height: 44 } as const;
/** The text: from the left end, its room, the gap kept before the indicator. */
const VIEW = { left: 18, width: 338, gap: 20 } as const;
const DISC = 28;
/** The success circle. */
const SMALL = 36;
/** Fading edges: the length over which they come in. */
const EDGE = 22;

/** After "inserted": the text is gone, the empty capsule waits, then closes; the check. */
const DISSOLVE_MS = 165;
const PAUSE_MS = 90;
const CHECK_AFTER_MS = 100;
const LEAVE_MS = 200;
const REWIND_MS = 435;
/** The card rises when the circle is wide enough for it; its words follow the edge. */
const RISE_AFTER_MS = 150;
const WORDS_AFTER_MS = 110;
const GLOW_OFF_MS = 90;
/** The first dip of the text comes when the line has almost arrived. */
const PULSE_AFTER_MS = 130;

/** The card the capsule opens into. */
export interface CardParts {
  /** The room between the row and the far edge, as high as the card has grown. */
  sheet: HTMLElement;
  words: HTMLElement;
  /** Where the capsule was: the caption and the buttons. */
  row: HTMLElement;
  /** Grows out of the indicator. */
  main: HTMLElement;
}

export interface Parts {
  group: HTMLElement;
  halo: HTMLCanvasElement;
  rim: HTMLCanvasElement;
  leftPill: HTMLElement;
  rightPill: HTMLElement;
  /** The text's window: `textRight` ends at the indicator, `textLeft` inside it starts the text. */
  textRight: HTMLElement;
  textLeft: HTMLElement;
  line: HTMLElement;
  startVeil: HTMLElement;
  endVeil: HTMLElement;
  beam: HTMLElement;
  disc: HTMLElement;
  liquid: HTMLCanvasElement;
  messageRight: HTMLElement;
  messageLeft: HTMLElement;
  message: HTMLElement;
  check: HTMLElement;
  tick: SVGPathElement;
  /** Absent where no card is ever shown (the website). */
  card?: CardParts;
}

type Mode = "circle" | "capsule" | "message" | "card" | "done";

export class Stage {
  private line: Line;
  private liquid: Liquid;
  private light: Light;

  private mode: Mode = "circle";
  private session = -1;
  private recording = false;
  /** The dictation is on screen and not on its way out. */
  private present = false;
  private level = 0;
  private top = false;

  private presence = new Tween(0);
  private width = new Spring(BODY.height, 268, 27);
  private height = new Spring(BODY.height, 900, 58);
  /** How far the body has grown above the capsule. */
  private tall = new Spring(0, 236, 27);
  private scroll = new Spring(0, 281, 33.5);
  private rewind: Tween | null = null;
  private text = new Tween(0);
  private indicator = new Tween(0);
  private said = new Tween(0);
  private card = new Tween(0);
  private check = new Tween(0);
  private poured = new Tween(0);
  private drop = new Tween(0);
  private glow = new Tween(0);
  private claude = new Tween(0);
  private processingSince: Ms = 0;
  private claudeSince: Ms = 0;
  private messageWidth = 0;
  private contentLeaves = false;

  private cues: { at: Ms; run: (now: Ms) => void }[] = [];
  private raf = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private last: Ms = 0;
  private styles = new Map<ElementCSSInlineStyle, Record<string, string>>();

  /** `still`: the person asked for less motion — only opacity changes. */
  constructor(
    private parts: Parts,
    private still: boolean,
  ) {
    this.line = new Line(parts.line, still);
    this.liquid = new Liquid(parts.liquid, still);
    this.light = new Light(parts.halo, parts.rim, BODY);
    this.write(performance.now(), 0);
  }

  destroy(): void {
    cancelAnimationFrame(this.raf);
    clearTimeout(this.timer);
  }

  setTop(top: boolean): void {
    this.top = top;
    this.wake();
  }

  setLevel(session: number, level: number): void {
    if (session === this.session && this.recording) this.level = level;
  }

  // ── What happens ──────────────────────────────────────────────────────────

  /** `measure` lays the sentence out (the component has rendered it) and returns its width; for a
   *  card, the height of its words. */
  setState(s: DictationState, measure: () => number): void {
    const now = performance.now();
    const recording = s.phase === "starting" || s.phase === "listening";
    if (!isVisible(s)) {
      if (!this.present) return;
      if (s.done && this.mode !== "message") this.succeed(now);
      else this.leave(now, this.mode === "card" ? CARD_EXIT_MS : EXIT_MS);
      return this.wake();
    }
    // Another dictation's turn while its predecessor is processed keeps what is on screen.
    if (!this.present || (recording && s.session !== this.session)) this.begin(now, s.session);
    this.recording = recording;

    const message = messageOf(s);
    if (s.phase === "card") {
      this.open(now, measure());
    } else if (message) {
      this.messageWidth = Math.min(BODY.width, 2 * Math.ceil((measure() + (recording ? DISC + 8 : 0)) / 2));
      if (this.mode !== "message") this.say(now);
      this.spread(this.messageWidth);
      if (this.presence.at(now) === 0) this.indicator.set(recording ? 1 : 0);
      else this.indicator.to(recording ? 1 : 0, now, 120);
      this.setGlow(now, false);
    } else {
      if (this.mode === "message") this.resume(now);
      if (!recording) this.process(now, s.phase === "polishing", s.phase === "inserting");
    }
    if (isTimed(s)) this.cue(now + READ_MS, (at) => this.leave(at, EXIT_MS));
    this.wake();
  }

  setText(session: number, text: string): void {
    if (session !== this.session || !this.recording || !this.present) return;
    const now = performance.now();
    if (this.contentLeaves) this.dropText();
    if (this.line.empty && text.trim() === "") return;
    const moved = this.line.set(text, now);
    if (this.mode === "circle") {
      this.mode = "capsule";
      this.width.stiffness = 268;
      this.width.damping = 27;
      this.spread(BODY.width);
    }
    if (this.mode === "capsule") this.text.set(1);
    this.follow(moved);
    this.wake();
  }

  private begin(now: Ms, session: number): void {
    this.cues = [];
    this.present = true;
    this.session = session;
    this.level = 0;
    this.rewind = null;
    if (this.presence.at(now) === 0) {
      // Nobody sees it: start from nothing.
      this.dropText();
      this.width.set(BODY.height);
      this.height.set(BODY.height);
      this.tall.set(0);
      for (const t of [this.indicator, this.card, this.said, this.check, this.glow, this.claude, this.drop, this.poured]) t.set(0);
      this.indicator.set(1);
      this.liquid.reset();
    } else {
      if (this.indicator.at(now) === 0) {
        this.drop.set(0);
        this.poured.set(0);
        this.liquid.reset();
      }
      this.text.to(0, now, 100, linear);
      this.said.to(0, now, 100, linear);
      this.card.to(0, now, 100, linear);
      this.rise(0);
      this.check.to(0, now, 90, linear);
      this.indicator.to(1, now, 160);
      this.contentLeaves = !this.line.empty;
      this.cue(now + 100, () => this.contentLeaves && this.dropText());
    }
    this.mode = "circle";
    this.spread(BODY.height);
    if (this.still) this.height.set(BODY.height);
    this.height.target = BODY.height;
    this.setGlow(now, false);
    this.drop.to(0, now, 220, easeInOut);
    this.poured.to(1, now, 420, easeOut, 60);
    this.presence.to(1, now, 175);
  }

  /** Recognition or Claude. `same` = the last step, which looks like the one before it. */
  private process(now: Ms, claude: boolean, same: boolean): void {
    this.level = 0;
    if (this.glow.target === 0) {
      this.processingSince = now;
      this.drop.to(1, now, 240, easeInOut);
      if (this.mode === "capsule") this.toStart(now);
      this.claude.set(0);
    }
    this.setGlow(now, true);
    if (same) return;
    if (claude && this.claude.target === 0) this.claudeSince = now;
    this.claude.to(claude ? 1 : 0, now, 320, easeInOut);
  }

  /** Nowhere to put the text: the capsule opens and shows it. */
  private open(now: Ms, height: number): void {
    if (this.mode === "card") return this.rise(height);
    const narrow = this.width.value < BODY.width * 0.6;
    this.mode = "card";
    this.width.stiffness = 268;
    this.width.damping = 27;
    this.spread(BODY.width);
    this.text.to(0, now, 130, linear);
    this.said.to(0, now, 100, linear);
    // The light runs along the capsule: it is gone before the capsule stops being one.
    this.glow.to(0, now, GLOW_OFF_MS, linear);
    const from = now + (this.still ? 0 : narrow ? RISE_AFTER_MS : GLOW_OFF_MS);
    this.cue(from, (at) => {
      this.rise(height);
      this.indicator.to(0, at, 200, easeOut, 40);
      this.card.to(1, at, 340, easeOut, WORDS_AFTER_MS);
    });
  }

  private rise(height: number): void {
    if (this.still) this.tall.set(height);
    else this.tall.target = height;
  }

  /** The whole line runs back to its first words. */
  private toStart(now: Ms): void {
    const from = this.scroll.value + this.line.restoreHead();
    this.scroll.set(from);
    if (this.still || from < 1) return this.scroll.set(0);
    this.rewind = new Tween(from);
    this.rewind.to(0, now, REWIND_MS, easeRewind);
    this.scroll.set(0);
  }

  private succeed(now: Ms): void {
    this.present = false;
    this.recording = false;
    this.cues = [];
    this.mode = "done";
    const wide = this.width.value > BODY.height + 1;
    this.text.to(0, now, DISSOLVE_MS, linear);
    this.indicator.to(0, now, wide ? DISSOLVE_MS : 110, linear);
    this.setGlow(now, false);
    this.card.to(0, now, 130, linear);
    this.rise(0);
    const close = now + (wide ? DISSOLVE_MS + PAUSE_MS : 70);
    this.cue(close, (at) => {
      this.width.stiffness = 264;
      this.width.damping = 26;
      this.spread(SMALL);
      if (this.still) this.height.set(SMALL);
      this.height.target = SMALL;
      this.check.to(1, at, 150, easeOut, wide ? CHECK_AFTER_MS : 40);
    });
    this.cue(now + (wide ? DONE_MS - LEAVE_MS : 760), (at) => this.leave(at, LEAVE_MS));
  }

  private leave(now: Ms, ms: number): void {
    this.present = false;
    this.recording = false;
    this.cues = [];
    this.card.to(0, now, 130, linear);
    this.rise(0);
    this.presence.to(0, now, ms, easeInOut);
  }

  /** A sentence instead of the words. */
  private say(now: Ms): void {
    this.mode = "message";
    this.width.stiffness = 268;
    this.width.damping = 27;
    this.text.to(0, now, 110, linear);
    this.said.to(1, now, 180, easeOut, 90);
  }

  /** The remark was read; back to the dictation. */
  private resume(now: Ms): void {
    this.said.to(0, now, 100, linear);
    this.indicator.to(1, now, 160);
    this.mode = this.line.empty ? "circle" : "capsule";
    if (this.mode === "capsule") this.text.to(1, now, 160, easeOut, 60);
    this.spread(this.mode === "capsule" ? BODY.width : BODY.height);
  }

  private dropText(): void {
    this.line.clear();
    this.contentLeaves = false;
    this.scroll.set(0);
    this.text.set(0);
    this.rewind = null;
  }

  private spread(width: number): void {
    if (this.still) this.width.set(width);
    else this.width.target = width;
  }

  private setGlow(now: Ms, on: boolean): void {
    this.glow.to(on ? 1 : 0, now, on ? 320 : 180, easeInOut, on ? 60 : 0);
  }

  /** The end of the line stays in view; `moved` keeps what is read in place. */
  private follow(moved: number | null): void {
    const dpr = devicePixelRatio || 1;
    const over = Math.max(0, this.line.width - (VIEW.width - VIEW.gap));
    const was = this.scroll.value;
    this.scroll.target = Math.round(over * dpr) / dpr;
    // A line that fits stands at its start: its words never slide. Nothing kept (null): the new
    // line appears where it will stay.
    if (moved === null || this.still) this.scroll.set(this.scroll.target);
    else if (was > 0) this.scroll.value = Math.max(0, was + moved);
    this.line.shiftLeaving(this.scroll.value - was);
  }

  private cue(at: Ms, run: (now: Ms) => void): void {
    this.cues.push({ at, run });
  }

  // ── Frames ────────────────────────────────────────────────────────────────

  private wake(): void {
    clearTimeout(this.timer);
    if (this.raf === 0) {
      this.last = 0;
      this.raf = requestAnimationFrame(this.frame);
    }
  }

  private frame = (now: Ms): void => {
    // After a stall the springs continue, the timed parts arrive.
    const dt = this.last ? clamp((now - this.last) / 1000, 0, 0.05) : 1 / 120;
    this.last = now;
    const due = this.cues.filter((c) => c.at <= now);
    this.cues = this.cues.filter((c) => c.at > now);
    for (const c of due) c.run(now);

    if (this.write(now, dt)) {
      this.raf = requestAnimationFrame(this.frame);
      return;
    }
    this.raf = 0;
    if (!this.present && this.presence.at(now) === 0) {
      this.cues = [];
      if (!this.line.empty) this.dropText();
      return;
    }
    const next = Math.min(...this.cues.map((c) => c.at));
    if (Number.isFinite(next)) this.timer = setTimeout(() => this.wake(), Math.max(0, next - performance.now()));
  };

  /** Draw this moment. True = the next one is different. */
  private write(now: Ms, dt: number): boolean {
    const p = this.parts;
    const shown = this.presence.at(now);
    const width = this.width.step(dt);
    const small = this.height.step(dt) / BODY.height;
    const scroll = this.rewind ? this.rewind.at(now) : this.scroll.step(dt);
    if (this.rewind?.done(now)) this.rewind = null;
    const glow = this.glow.at(now);
    const claude = this.claude.at(now);
    const since = now - this.processingSince;
    const read = sweep(now - this.claudeSince);
    // Breathing belongs to the recognition; Claude reads the line with a beam instead.
    const breath = glow > 0 && !this.still ? mix(1, 0.9 * mix(pulse(since - PULSE_AFTER_MS), 1, claude), glow) : 1;

    // The whole: enters and leaves a little smaller, stands on the edge of the screen.
    const size = this.still ? 1 : 1 - (1 - shown) * 0.1;
    // Narrower than a circle (the spring passes its target) is a squeezed circle.
    const free = width / small;
    const body = Math.max(BODY.height, free);
    const centre = ((1 - size) * small * BODY.height * (this.top ? 1 : -1)) / 2;
    this.set(p.group, {
      opacity: shown.toFixed(3),
      transform: `translate3d(0, ${centre.toFixed(2)}px, 0) scale(${((size * small * free) / body).toFixed(4)}, ${(size * small).toFixed(4)})`,
      filter: this.still ? "none" : blurred((1 - shown) * (this.present ? 2 : 3)),
      visibility: shown === 0 ? "hidden" : "visible",
      "transform-origin": this.top ? "50% 0" : "50% 100%",
    });

    const half = (BODY.width - body) / 2;
    const move = (x: number) => `translate3d(${x.toFixed(2)}px, 0, 0)`;
    this.set(p.leftPill, { transform: move(half) });
    this.set(p.rightPill, { transform: move(-half) });

    if (p.card) this.writeCard(p.card, now, dt, half);

    const text = this.text.at(now);
    const rtl = this.line.rtl;
    const over = this.line.width - VIEW.width;
    this.set(p.textRight, {
      transform: move(-half),
      opacity: (text * breath).toFixed(3),
      filter: this.still ? "none" : blurred((1 - text) * 3),
      visibility: text === 0 ? "hidden" : "visible",
    });
    this.set(p.textLeft, { transform: move(2 * half) });
    this.set(p.line, { transform: move(rtl ? scroll - 2 * half : -scroll) });
    // `scroll` px are hidden before the start of the line, the rest of `over` after its end.
    const [before, after] = [clamp(scroll / EDGE), clamp((over - scroll) / EDGE)];
    this.set(p.startVeil, { opacity: (rtl ? after : before).toFixed(3) });
    this.set(p.endVeil, { opacity: (rtl ? before : after).toFixed(3) });
    this.set(p.beam, {
      opacity: (claude * glow).toFixed(3),
      transform: move(this.still ? 0 : (read - 0.5) * BODY.width),
      visibility: claude * glow === 0 ? "hidden" : "visible",
    });

    const disc = this.indicator.at(now);
    this.set(p.disc, {
      transform: move(-half),
      opacity: disc.toFixed(3),
      filter: this.still ? "none" : blurred((1 - disc) * 3),
      visibility: disc === 0 ? "hidden" : "visible",
    });
    const drop = this.drop.at(now);
    if (disc > 0) {
      const lean = this.still ? 0 : (read - 0.5) * 9 * claude;
      const throb = this.still ? 1 : mix(1, mix(1 - (1 - pulse(since - PULSE_AFTER_MS)) * 0.55, 1, claude), drop);
      this.liquid.draw(dt, this.recording ? this.level : 0, this.poured.at(now), drop, lean, throb);
    }

    const said = this.said.at(now);
    this.set(p.messageRight, { transform: move(-half), opacity: said.toFixed(3), visibility: said === 0 ? "hidden" : "visible" });
    this.set(p.messageLeft, { transform: move(2 * half) });
    // The sentence stands at the left end; the indicator, if it is there, at the right one.
    this.set(p.message, { transform: move(-half + (BODY.width - this.messageWidth) / 2) });

    const check = this.check.at(now);
    this.set(p.check, { opacity: check.toFixed(3), visibility: check === 0 ? "hidden" : "visible" });
    this.set(p.tick, { "stroke-dashoffset": this.still || this.check.target === 0 ? "0" : (1 - easeOut(check)).toFixed(3) });

    this.light.draw(body, glow, claude, this.still ? 0 : since, this.still ? 0 : now - this.claudeSince);

    const words = this.line.frame(now);
    if (shown === 0 && this.presence.done(now)) return false;
    const timed = [this.presence, this.text, this.indicator, this.said, this.card, this.check, this.poured, this.drop, this.glow, this.claude];
    const flowing = disc > 0 && (this.recording || drop < 1) && !this.still;
    return (
      words ||
      flowing ||
      (this.still && this.recording) ||
      (glow > 0 && !this.still) ||
      this.rewind !== null ||
      !this.width.still ||
      !this.height.still ||
      !this.tall.still ||
      !this.scroll.still ||
      timed.some((t) => !t.done(now))
    );
  }

  private writeCard(p: CardParts, now: Ms, dt: number, half: number): void {
    const tall = Math.max(0, this.tall.step(dt));
    const height = `${(BODY.height + tall).toFixed(2)}px`;
    this.set(this.parts.leftPill, { height });
    this.set(this.parts.rightPill, { height });
    const shown = this.card.at(now);
    const hidden = shown === 0 && tall === 0;
    // Nothing sticks out of a body that is still narrow.
    const inside = half > 0.1 ? `inset(0 ${half.toFixed(2)}px)` : "none";
    this.set(p.sheet, {
      height: `${tall.toFixed(2)}px`,
      visibility: hidden ? "hidden" : "visible",
      "clip-path": inside,
    });
    this.set(p.words, {
      opacity: shown.toFixed(3),
      transform: `translate3d(0, ${this.still ? 0 : ((1 - shown) * (this.top ? -10 : 10)).toFixed(2)}px, 0)`,
      filter: this.still ? "none" : blurred((1 - shown) * 3),
    });
    const live = this.mode === "card" && this.present;
    this.set(p.row, {
      opacity: shown.toFixed(3),
      visibility: shown === 0 ? "hidden" : "visible",
      "clip-path": inside,
      "pointer-events": live ? "auto" : "none",
    });
    this.set(p.sheet, { "pointer-events": live ? "auto" : "none" });
    const folded = this.still || !live ? 0 : 1 - shown;
    this.set(p.main, { "clip-path": folded > 0 ? `inset(0 0 0 calc((100% - ${DISC}px) * ${folded.toFixed(3)}) round 999px)` : "none" });
  }

  /** Write only what changed. */
  private set(el: ElementCSSInlineStyle, next: Record<string, string>): void {
    let was = this.styles.get(el);
    if (!was) this.styles.set(el, (was = {}));
    for (const name in next) {
      if (was[name] === next[name]) continue;
      was[name] = next[name];
      el.style.setProperty(name, next[name]);
    }
  }
}
