// Window-level keyboard of the shelf: routes every key press — first to the open overlay
// layer, then through the key map (`keymap.ts`, physical keys) to the shelf / actions.
// Typing anywhere goes to the search field. Also tracks a held Ctrl (digits 1…9 on the
// first nine cards on screen) and a held Alt (the same on the pills).
import { isBrowserShortcut } from "$lib/browserKeys";
import { settingsOpen } from "$lib/ipc/commands";
import { errorMessage } from "$lib/ipc/errors";
import { feed } from "./feed.svelte";
import { overlays } from "./overlays.svelte";
import { selection } from "./selection.svelte";
import { shelf } from "./shelf.svelte";
import { toasts } from "./toasts.svelte";
import { view } from "./view.svelte";
import { drag } from "./drag.svelte";
import { copySnippet, moveCurrent, pasteSnippet, runAction } from "./actions.svelte";
import { confirmSnippetDelete } from "./overlays/layerActions";
import { isSwallowedRepeat, isTypingKey, resolveKey, type Command } from "./keymap";
import { isImageKind } from "$lib/ipc/types";
import { isMainModifier } from "$lib/platform";

/** Ctrl / Alt must be held this long before the digits appear (quick chords don't flash them). */
const HINT_DELAY_MS = 120;

/** Commands on records: they wait until the feed answers what is in the search field
 *  (`shelf.settle`) — in the order they were pressed ("type, ↓, Enter"). */
const NEEDS_FEED: ReadonlySet<Command["type"]> = new Set<Command["type"]>([
  "nav", "paste", "pastePlain", "copy", "pasteKeepOpen", "pasteNth", "favorite", "rename", "open", "reveal",
  "delete", "selectAll", "mark", "move", "preview", "actions", "edit", "pin", "stack",
]);

class Keyboard {
  /** The modifier held: "Control" — 1…9 on the first nine cards on screen, "Alt" — on the pills. */
  held = $state<"Control" | "Alt" | null>(null);
  #heldTimer: ReturnType<typeof setTimeout> | undefined;

  onKeydown = (e: KeyboardEvent): void => {
    // An input method is composing a character: its Enter / arrows / Esc are not the shelf's.
    if (!shelf.open || e.isComposing) return;
    const mod = modifier(e);
    if (mod && !e.repeat) {
      this.release();
      // AltGr is Ctrl+Alt: no digits for a letter being typed with it.
      if (!(e.ctrlKey && e.altKey)) this.#heldTimer = setTimeout(() => (this.held = mod), HINT_DELAY_MS);
    }
    if (overlays.handleKey(e)) {
      // A layer took the keyboard but not this key: no browser feature behind its back either.
      if (!e.defaultPrevented && isBrowserShortcut(e)) e.preventDefault();
      return;
    }
    if (drag.active && e.code === "Escape") {
      e.preventDefault();
      drag.cancel();
      return;
    }

    const el = e.target instanceof HTMLElement ? e.target : null;
    const inSearch = el !== null && el === shelf.searchEl;
    const inOtherInput = !inSearch && el !== null && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el.isContentEditable);
    const input = shelf.searchEl;
    const caretAtEnd = !input || (input.selectionStart === input.value.length && input.selectionEnd === input.value.length);
    if (e.ctrlKey && e.code === "KeyA") shelf.autoSelected = false;
    const ctx = {
      inSearch,
      inOtherInput,
      onButton: el instanceof HTMLButtonElement,
      searchEmpty: shelf.draft.length === 0,
      caretAtEnd,
      textSelected: inSearch && input !== null && input.selectionStart !== input.selectionEnd && !shelf.autoSelected,
      undoAvailable: toasts.canUndo,
    };
    if (isSwallowedRepeat(e, ctx)) {
      e.preventDefault();
      return;
    }
    const cmd = resolveKey(e, ctx);
    if (!cmd) {
      if (isBrowserShortcut(e)) {
        e.preventDefault();
        return;
      }
      // Type-to-search: focusing the field during keydown makes the character land in it.
      if (!inSearch && !inOtherInput && (isTypingKey(e) || e.code === "Backspace")) shelf.focusSearch(false);
      return;
    }
    e.preventDefault();
    void this.#run(cmd);
  };

  onKeyup = (e: KeyboardEvent): void => {
    const mod = modifier(e);
    if (!mod) return;
    // A lone Alt would hand the keyboard to the window menu.
    if (mod === "Alt" && shelf.open) e.preventDefault();
    this.release();
  };

  release = (): void => {
    clearTimeout(this.#heldTimer);
    this.held = null;
  };

  async #run(cmd: Command): Promise<void> {
    if (NEEDS_FEED.has(cmd.type) && shelf.stale && !(await shelf.settle())) return;
    // Nothing found: Enter takes what is offered instead (the other keyboard layout, the filter the
    // word names, the place where it is).
    if (cmd.type === "paste" && feed.count === 0) return shelf.takeOffer();
    const ids = shelf.targets();
    const snippet = feed.mode === "snippets" && selection.current !== null ? feed.snippet(selection.current) : undefined;
    switch (cmd.type) {
      case "nav":
        return shelf.navigate(cmd.dir, cmd.extend ? "extend" : cmd.keep ? "keep" : "move");
      case "mark":
        if (feed.mode === "clips" && selection.current !== null) selection.toggle(selection.current);
        return;
      case "move":
        return moveCurrent(cmd.dir);
      case "paste":
        if (snippet) return pasteSnippet(snippet, false);
        return runAction("paste", ids);
      case "pastePlain":
        if (snippet) return pasteSnippet(snippet, true);
        return runAction("pastePlain", ids);
      case "pasteKeepOpen":
        if (snippet) return pasteSnippet(snippet, false, true);
        return runAction("pasteKeepOpen", ids);
      case "copy":
        if (snippet) return copySnippet(snippet);
        return runAction("copy", ids);
      case "pasteNth": {
        const index = view.onScreen()[cmd.n - 1];
        const id = index === undefined ? null : feed.idAt(index);
        if (id === null) return;
        selection.focus(id);
        const s = feed.mode === "snippets" ? feed.snippet(id) : undefined;
        if (s) return pasteSnippet(s, cmd.plain);
        return runAction(cmd.plain ? "pastePlain" : "paste", [id]);
      }
      case "pill":
        return shelf.pillAt(cmd.n);
      case "pillCycle":
        return shelf.cyclePill(cmd.delta);
      case "favorite":
        if (feed.mode === "clips") return runAction("toggleFavorite", ids);
        return;
      case "rename":
        return shelf.startRename(selection.current);
      case "open":
        return runAction("open", ids.slice(0, 1));
      case "reveal":
        return runAction("reveal", ids.slice(0, 1));
      case "delete":
        if (feed.mode === "clips") return runAction("delete", ids);
        // A snippet has no undo: Delete asks first (as the menu's "Delete snippet…").
        if (snippet) confirmSnippetDelete(snippet);
        return;
      case "undo":
        return shelf.undo();
      case "selectAll":
        return shelf.selectAll();
      case "focusSearch":
        return shelf.focusSearch(true);
      case "settings":
        try {
          await settingsOpen();
        } catch (e) {
          toasts.error(errorMessage(e));
        }
        return;
      case "escape":
        return shelf.escape();
      case "preview":
        if (ids.length) overlays.open("preview", { ids });
        return;
      case "actions":
        // No record (an empty feed): the general menu — "Take a screenshot" (SPEC §9.1).
        if (ids.length) overlays.open("actions", { ids, anchor: cardAnchor(selection.current), snippet: snippet ?? null });
        else if (feed.mode === "clips") overlays.open("actions", { ids: [] });
        return;
      case "edit": {
        // Text records open Quick Look in edit mode; a snippet opens its editor sheet; a
        // picture opens the editor window (SPEC §9.5 — plain `E` belongs to the search here).
        const c = selection.current !== null ? feed.clip(selection.current) : undefined;
        if (snippet) overlays.open("snippet", { mode: "edit", snippet });
        else if (c && isImageKind(c.kind)) return runAction("shotEdit", [c.id]);
        else if (c) overlays.open("preview", { ids: [c.id], edit: true });
        return;
      }
      case "pin":
        if (feed.mode === "clips" && selection.current !== null) return runAction("shotPin", [selection.current]);
        return;
      case "stack":
        if (feed.mode === "clips") return runAction("stack", ids);
        return;
    }
  }
}

/** Viewport point under the bottom-left of a card (where the actions menu opens). */
export function cardAnchor(id: number | null): { x: number; y: number } | undefined {
  if (id === null) return undefined;
  const el = document.querySelector<HTMLElement>(`[data-card="${id}"]`);
  const r = el?.getBoundingClientRect();
  return r ? { x: r.left + 8, y: r.bottom - 40 } : undefined;
}

function modifier(e: KeyboardEvent): "Control" | "Alt" | null {
  if (isMainModifier(e)) return "Control";
  return e.key === "Alt" || e.code.startsWith("Alt") ? "Alt" : null;
}

export const keyboard = new Keyboard();
