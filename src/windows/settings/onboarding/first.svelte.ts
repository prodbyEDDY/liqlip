// What the first run knows about the keys (docs/settings.md §5). A key counts as working only when
// it reached Liqlip itself: `hotkeys:fired` for a shortcut, `dictation:state` for dictation. One
// that another app holds is swapped for a free one before the person gets to it; one that this
// window saw and Liqlip did not is called broken.
import { activeModifiers, isModifierCode, keyToken, modifierToken } from "$lib/hotkey";
import { onDictationState, onHotkeyFired } from "$lib/ipc/events";
import type { DictationState } from "$lib/ipc/types";
import { HOTKEY_DEFAULTS, hotkeySuggestions } from "../logic";
import { settings } from "../settings.svelte";
import { shotStatusStore } from "../shotStatus.svelte";

export type Step = "summon" | "shotRegion" | "dictation";
type Chord = Exclude<Step, "dictation">;

/** The engine answers within a few milliseconds; a busy computer gets this long. */
const ANSWER_MS = 900;

class FirstRun {
  works = $state<Record<Step, boolean>>({ summon: false, shotRegion: false, dictation: false });
  broken = $state<Record<Step, boolean>>({ summon: false, shotRegion: false, dictation: false });
  /** The usual key that was taken, when a free one stands in for it. */
  moved = $state<Record<Chord, string>>({ summon: "", shotRegion: "" });
  dictation = $state.raw<DictationState | null>(null);

  /** A modifier pressed with nothing after it. */
  #lone = "";

  /** From an `$effect`; returns the disposer. */
  watch(): () => void {
    const offs = [
      onHotkeyFired(({ field }) => {
        if (field === "hotkeys.summon") this.#hear("summon");
        else if (field === "hotkeys.shotRegion") this.#hear("shotRegion");
      }),
      onDictationState((s) => {
        this.dictation = s;
        if (s.phase === "starting" || s.phase === "listening") this.#hear("dictation");
      }),
    ];
    void this.#secure();
    return () => offs.forEach((off) => void off.then((f) => f()));
  }

  #hear(step: Step): void {
    this.works[step] = true;
    this.broken[step] = false;
  }

  /** Both shortcuts, one after the other: each change is asked of the engine. */
  async #secure(): Promise<void> {
    const errors = await settings.recheck().catch(() => []);
    await shotStatusStore.refresh();
    const taken = (field: string) => [...errors, ...shotStatusStore.hotkeyErrors].some((e) => e.field === field && e.code === "taken");
    if (taken("hotkeys.summon")) await this.#move("summon");
    // Windows gives a bare PrtSc to the Snipping Tool whatever the engine says.
    const snipping = shotStatusStore.snippingKey && settings.value?.hotkeys.shotRegion === "PrtSc";
    if (snipping || taken("hotkeys.shotRegion")) await this.#move("shotRegion");
  }

  async #move(action: Chord): Promise<void> {
    const usual = settings.value?.hotkeys[action];
    // A key of the person's own choice is theirs to change.
    if (!usual || usual !== HOTKEY_DEFAULTS[action]) return;
    const field = `hotkeys.${action}`;
    for (const combo of hotkeySuggestions(action, settings.value!.hotkeys, [], Infinity)) {
      settings.set(field, combo);
      await settings.idle();
      if (settings.value?.hotkeys[action] === combo && !settings.error(field)) {
        this.moved[action] = usual;
        if (action === "shotRegion") void shotStatusStore.refresh();
        return;
      }
    }
    this.broken[action] = true;
  }

  /** The person changed the key: what was known is about the old one. */
  forget(step: Step): void {
    this.works[step] = this.broken[step] = false;
    if (step !== "dictation") this.moved[step] = "";
  }

  // This window has the focus, so a key the engine did not take arrives here.
  keydown(e: KeyboardEvent, step: Step): void {
    if (e.repeat) return;
    this.#lone = isModifierCode(e.code) ? (modifierToken(e.code) ?? "") : "";
    if (step === "dictation" || this.#lone) return;
    const key = keyToken(e);
    if (key && [...activeModifiers(e), key].join(" + ") === settings.value?.hotkeys[step]) this.#expect(step);
  }
  keyup(e: KeyboardEvent, step: Step): void {
    const alone = this.#lone !== "" && modifierToken(e.code) === this.#lone;
    if (alone && step === "dictation" && settings.value?.dictation.triggers.some((x) => x.input === this.#lone)) this.#expect(step);
    this.#lone = "";
  }

  #expect(step: Step): void {
    setTimeout(() => {
      if (!this.works[step]) this.broken[step] = true;
    }, ANSWER_MS);
  }
}

export const first = new FirstRun();
