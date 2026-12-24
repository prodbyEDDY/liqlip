// `runAction(action, ids, opts)` — the ONE entry point for every action on records: keys,
// clicks, card buttons, drag-and-drop and the overlay layers (W2-C adds menu items and Quick
// Look by calling it). Mutations are optimistic (the click answers in the same frame) and
// roll back with a toast on failure; their `clips:changed` echo is ignored (`markOwn`).
// Paste results (`PasteOutcome`): `pasted` — Rust already hid the shelf; `copied` — a toast
// when the shelf stays visible (keepOpen); `failed` — a toast with the reason.
import {
  clipCopy,
  clipDragOut,
  clipMoveFavorite,
  clipMoveInFolder,
  clipOpen,
  clipOpenWith,
  clipPaste,
  clipReveal,
  clipSetFavorite,
  clipSetFolder,
  clipsDelete,
  pickerHide,
  shotCapture,
  shotEdit,
  shotPin,
  shotReveal,
  shotSaveAs,
  snippetMarkUsed,
  stackAdd,
  textCopy,
  textPaste,
} from "$lib/ipc/commands";
import { errorCode, errorMessage } from "$lib/ipc/errors";
import { isImageKind, type Clip, type Kind, type PasteMode, type PasteOutcome, type Snippet } from "$lib/ipc/types";
import { t, type TranslationKey } from "$lib/i18n/index.svelte";
import { feed } from "./feed.svelte";
import { selection } from "./selection.svelte";
import { shelf } from "./shelf.svelte";
import { toasts } from "./toasts.svelte";
import { view } from "./view.svelte";
import { overlays } from "./overlays.svelte";
import { separatorPref } from "./overlays/separator.svelte";
import { savedPathOf } from "./overlays/menuModel";
import { expandNow, noteWrite, type SnippetExpansion } from "./overlays/snippetText";

export type ActionName =
  | "paste" // into the target (copy when there is none)
  | "pastePlain" // CF_UNICODETEXT only
  | "pasteKeepOpen" // paste, keep the shelf open
  | "pasteAs" // opts.mode = { format }
  | "copy" // clipboard only; closes per settings.picker.closeOnCopy
  | "toggleFavorite"
  | "favorite" // set
  | "unfavorite" // clear
  | "delete" // soft delete + "Deleted N · Undo"
  | "moveToFolder" // opts.folderId
  | "removeFromFolder"
  | "rename" // opts.title (null = automatic) — F2 edits inline via shelf.startRename
  | "open" // link → browser, file → default app
  | "openWith" // files: "Open with…"
  | "reveal" // show in Explorer
  | "stack" // add to the paste stack
  | "dragOut" // native drag out of the shelf
  // Pictures (image + screenshot), SPEC §9.5–9.6 (W6-F). One record; other kinds — nothing.
  | "shotEdit" // the editor window (the shelf hides)
  | "shotPin" // pin on the screen (the shelf hides)
  | "shotSaveAs" // "Save as…" dialog (the shelf hides first: it is always on top)
  | "shotReveal"; // Explorer with the saved file selected

export interface ActionOptions {
  folderId?: number;
  title?: string | null;
  mode?: PasteMode;
  /** Separator text for several records (default: the remembered one, `separator.svelte`). */
  separator?: string;
}

const OPENABLE: readonly Kind[] = ["link", "file", "image", "screenshot"];
const REVEALABLE: readonly Kind[] = ["file", "image", "screenshot"];

let pasting = false;

function clipsOf(ids: readonly number[]): Clip[] {
  return ids.map((id) => feed.clip(id)).filter((c): c is Clip => c !== undefined);
}

function separator(ids: readonly number[], override?: string): string | undefined {
  return ids.length > 1 ? (override ?? separatorPref.text) : undefined;
}

/**
 * Toast for a paste/copy outcome (coordinator rules, W1-C acceptance): failures, `partial`,
 * `clipboard_busy`, `not_found` — always; `no_target` / `elevated` / `focus_lost` only while
 * the shelf stays visible (keepOpen, or no target with `closeOnCopy` off) — otherwise Rust
 * hides the shelf and shows the HUD.
 */
export function reportOutcome(o: PasteOutcome, keepOpen: boolean): void {
  if (o.result === "failed") {
    toasts.error(t(o.reason ? (`picker.outcome.${o.reason}` as TranslationKey) : "picker.outcome.failed"));
    if (o.reason === "not_found") void shelf.refreshMeta();
    return;
  }
  if (o.reason === "partial" || o.reason === "clipboard_busy" || o.reason === "not_found") {
    toasts.show(t(`picker.outcome.${o.result}_${o.reason}` as TranslationKey), { icon: "info" });
    return;
  }
  const closeOnCopy = shelf.settings?.picker.closeOnCopy ?? true;
  const visible = keepOpen || (o.reason === "no_target" && !closeOnCopy);
  if (!visible) return;
  if (o.result === "pasted") toasts.show(t("picker.outcome.pasted"));
  else toasts.show(t(o.reason ? (`picker.outcome.copied_${o.reason}` as TranslationKey) : "picker.outcome.copied"));
}

/** Paste through Rust's flow (ARCHITECTURE §6): it knows the live target, hides the shelf,
 *  copies instead when there is no target (per `closeOnCopy`) and honours `alwaysPlain`. */
async function paste(ids: number[], mode: PasteMode, keepOpen: boolean, sep?: string): Promise<void> {
  if (ids.length === 0 || pasting) return;
  pasting = true;
  try {
    const joint = separator(ids, sep);
    const o = await clipPaste({ ids, mode, separator: joint, keepOpen: keepOpen || undefined });
    if (o.result !== "failed") noteWrite({ ids, separator: joint });
    reportOutcome(o, keepOpen);
  } catch (e) {
    toasts.error(errorMessage(e));
  } finally {
    pasting = false;
  }
}

async function copy(ids: number[], mode: PasteMode = "auto", sep?: string): Promise<void> {
  if (ids.length === 0) return;
  try {
    const joint = separator(ids, sep);
    const o = await clipCopy({ ids, mode, separator: joint });
    if (o.result === "failed") return reportOutcome(o, true);
    noteWrite({ ids, separator: joint });
    if (shelf.settings?.picker.closeOnCopy ?? true) {
      await shelf.hide();
      return;
    }
    if (o.reason === "partial") reportOutcome(o, true);
    else toasts.show(ids.length > 1 ? t("picker.outcome.copiedMany", { n: ids.length }) : t("picker.outcome.copied"));
  } catch (e) {
    toasts.error(errorMessage(e));
  }
}

async function setFavorite(ids: number[], value: boolean): Promise<void> {
  const list = clipsOf(ids).filter((c) => c.favorite !== value);
  if (list.length === 0) return;
  const changed = list.map((c) => c.id);
  shelf.markOwn(changed);
  const leaveList = !value && shelf.manual === "favorites";
  const removed = leaveList ? shelf.dropRows(changed) : [];
  if (!leaveList) for (const c of list) feed.patch(c.id, { favorite: value });
  try {
    const { undoToken } = await clipSetFavorite(changed, value);
    const step = shelf.rememberUndo(undoToken, changed);
    // On a card in the feed the heart says it; a card that left the list needs a way back in sight.
    if (leaveList) {
      selection.clearMulti();
      toasts.show(t("picker.use.unfavorited"), { icon: "heart", action: shelf.undoAction(step) });
    }
  } catch (e) {
    if (leaveList) feed.restore(removed);
    else for (const c of list) feed.patch(c.id, { favorite: c.favorite });
    toasts.error(errorMessage(e));
  }
}

async function remove(ids: number[]): Promise<void> {
  shelf.markOwn(ids);
  const removed = shelf.dropRows(ids);
  if (removed.length === 0) return;
  selection.clearMulti();
  try {
    const { undoToken } = await clipsDelete(removed.map((r) => r.clip.id));
    const step = shelf.rememberUndo(undoToken, removed.map((r) => r.clip.id));
    toasts.show(t("picker.toast.deleted", { n: removed.length }), { icon: "trash", action: shelf.undoAction(step) });
  } catch (e) {
    feed.restore(removed);
    toasts.error(errorMessage(e));
  }
}

async function setFolder(ids: number[], folderId: number | null): Promise<void> {
  const list = clipsOf(ids).filter((c) => c.folderId !== folderId);
  if (list.length === 0) return;
  const changed = list.map((c) => c.id);
  shelf.markOwn(changed);
  const leaveList = shelf.manual === "folder"; // it shows one folder, and these are leaving it
  const removed = leaveList ? shelf.dropRows(changed) : [];
  if (!leaveList) for (const c of list) feed.patch(c.id, { folderId });
  try {
    const { undoToken } = await clipSetFolder(changed, folderId);
    const step = shelf.rememberUndo(undoToken, changed);
    const message =
      folderId === null ? t("picker.toast.removedFromFolder") : t("picker.toast.moved", { name: shelf.folderName(folderId) });
    toasts.show(message, { icon: folderId === null ? "folderMinus" : "folder", action: shelf.undoAction(step) });
  } catch (e) {
    if (leaveList) feed.restore(removed);
    else for (const c of list) feed.patch(c.id, { folderId: c.folderId });
    toasts.error(errorMessage(e));
  }
  void shelf.refreshMeta();
}

async function openLike(ids: number[], kinds: readonly Kind[], run: (id: number) => Promise<void>): Promise<void> {
  const c = clipsOf(ids)[0];
  if (!c) return;
  if (!kinds.includes(c.kind)) {
    toasts.error(t("picker.toast.cannotOpen"));
    return;
  }
  try {
    await run(c.id);
  } catch (e) {
    toasts.error(errorMessage(e));
  }
}

/** Run an action on records (ids in the order they should be pasted / acted on). */
export async function runAction(action: ActionName, ids: number[], opts: ActionOptions = {}): Promise<void> {
  if (ids.length === 0) return;
  switch (action) {
    case "paste":
      return paste(ids, "auto", false, opts.separator);
    case "pastePlain":
      return paste(ids, "plain", false, opts.separator);
    case "pasteKeepOpen":
      return paste(ids, "auto", true, opts.separator);
    case "pasteAs":
      return paste(ids, opts.mode ?? "auto", false, opts.separator);
    case "copy":
      return copy(ids, opts.mode ?? "auto", opts.separator);
    case "toggleFavorite": {
      const list = clipsOf(ids);
      return setFavorite(ids, list.some((c) => !c.favorite));
    }
    case "favorite":
      return setFavorite(ids, true);
    case "unfavorite":
      return setFavorite(ids, false);
    case "delete":
      return remove(ids);
    case "moveToFolder":
      if (opts.folderId === undefined) return;
      return setFolder(ids, opts.folderId);
    case "removeFromFolder":
      return setFolder(ids, null);
    case "rename":
      if (opts.title === undefined) return shelf.startRename(ids[0]);
      return shelf.commitRename(ids[0], opts.title ?? "");
    case "open":
      return openLike(ids, OPENABLE, clipOpen);
    case "openWith":
      return openLike(ids, ["file"], clipOpenWith);
    case "reveal": {
      // A picture with a saved file shows THAT file (SPEC §9.6 "Show in folder"), not
      // Liqlip's own copy in the data folder.
      const c = ids.length === 1 ? feed.clip(ids[0]) : undefined;
      if (c && savedPathOf(c)) return onPicture(ids, shotReveal);
      return openLike(ids, REVEALABLE, clipReveal);
    }
    case "shotEdit":
      // The editor is a window of this process: it takes the foreground from the shelf, whose
      // focus-loss exit then stays put (picker::blur_guard) — hide it explicitly.
      return onPicture(ids, async (id) => {
        await shotEdit(id);
        await pickerHide(false);
      });
    case "shotPin":
      return onPicture(ids, async (id) => {
        await shotPin(id);
        await pickerHide(true);
      });
    case "shotSaveAs":
      // The dialog is centred and not topmost: the always-on-top shelf would cover it (the
      // W3-A lesson of "Open with…"), so the shelf goes first, keeping the foreground in
      // this process for the dialog. Cancel (`null`) says nothing.
      return onPicture(ids, async (id) => {
        await pickerHide(false);
        await shotSaveAs(id);
      });
    case "shotReveal":
      return onPicture(ids, shotReveal);
    case "stack":
      try {
        const s = await stackAdd(ids);
        shelf.stack = s;
        toasts.show(t("picker.toast.stacked", { n: s.items.length }), {
          icon: "stack",
          action: { label: t("picker.stack.show"), icon: "stack", run: () => overlays.open("stack") },
        });
      } catch (e) {
        toasts.error(errorMessage(e));
      }
      return;
    case "dragOut":
      try {
        await clipDragOut(ids);
      } catch (e) {
        toasts.error(errorMessage(e));
      }
      return;
  }
}

/** Run a picture action on the first record; a record that isn't a picture is ignored (a key
 *  like Ctrl+P on a text card does nothing). Failures end in a toast. */
async function onPicture(ids: readonly number[], run: (id: number) => Promise<unknown>): Promise<void> {
  const c = clipsOf(ids)[0];
  if (!c || !isImageKind(c.kind)) return;
  try {
    await run(c.id);
  } catch (e) {
    toasts.error(shotErrorText(e));
  }
}

/** A screenshot command's failure in words: the saved file is gone (`not_found` from
 *  `shot_reveal`), screenshots not available yet (`unimplemented`), else the generic text. */
export function shotErrorText(e: unknown): string {
  const code = errorCode(e);
  if (code === "not_found") return t("picker.shot.error.notFound");
  if (code === "unimplemented") return t("picker.shot.error.unavailable");
  return errorMessage(e);
}

/** "Take a screenshot" from the shelf (SPEC §9.1): the shelf hides first, focus going back to
 *  the window it was opened over (so that window is the shot's source and gets the focus back
 *  after the overlay), then the region overlay opens. */
export async function captureScreen(): Promise<void> {
  try {
    await pickerHide(true);
    await shotCapture("region");
  } catch (e) {
    toasts.error(shotErrorText(e));
  }
}

/** A click on a card pastes (`settings.picker.clickAction`), rather than only copying. */
export function clickPastes(): boolean {
  return (shelf.settings?.picker.clickAction ?? "paste") === "paste";
}

/** Click / Enter on a card: paste when clicking pastes and there is a target, else copy. */
export function activate(id: number, byClick: boolean): Promise<void> {
  const ids = selection.multi && selection.has(id) ? shelf.targets() : [id];
  if (byClick && !clickPastes()) return runAction("copy", ids);
  return runAction("paste", ids);
}

/** The user's own order, in Favorites and in folders: put a card before another (`null` = the end). */
export async function moveManual(id: number, beforeId: number | null): Promise<void> {
  const from = feed.indexOf(id);
  const next = feed.idAt(from + 1);
  if (!shelf.manual || from < 0 || id === beforeId || beforeId === next) return;
  const move = shelf.manual === "favorites" ? clipMoveFavorite : clipMoveInFolder;
  shelf.markOwn([id]);
  const before = feed.items;
  feed.move(id, beforeId);
  try {
    const { undoToken } = await move(id, beforeId);
    shelf.rememberUndo(undoToken, [id]);
  } catch (e) {
    feed.items = before;
    toasts.error(errorMessage(e));
  }
}

/** Alt+arrows: the current card takes the place next to it (↑↓ — a row away). */
export async function moveCurrent(dir: "up" | "down" | "left" | "right"): Promise<void> {
  const id = selection.current;
  if (!shelf.manual || id === null) return;
  const row = view.horizontal ? 1 : view.geometry.columns;
  const delta = { left: -1, right: 1, up: -row, down: row }[dir];
  // What follows the new place must be loaded to be named.
  if (feed.indexOf(id) + delta + 1 >= feed.count && feed.hasMore) await feed.loadMore();
  const from = feed.indexOf(id);
  const to = from + delta;
  if (from < 0 || to < 0 || to >= feed.count) return;
  const moved = moveManual(id, feed.idAt(delta > 0 ? to + 1 : to));
  view.reveal(feed.indexOf(id));
  return moved;
}

// ── text (transform results, colour values, OCR text, paths) ──

/** Paste a text from the shelf (`text_paste`, through Rust's flow like a record). */
export async function pasteText(text: string, opts: { plain?: boolean; caretBack?: number; keepOpen?: boolean } = {}): Promise<boolean> {
  if (pasting) return false;
  pasting = true;
  try {
    const plain = opts.plain ?? true;
    const o = await textPaste({ text, plain, caretBack: opts.caretBack || undefined, keepOpen: opts.keepOpen || undefined });
    if (o.result !== "failed") noteWrite({ text });
    reportOutcome(o, opts.keepOpen ?? false);
    return o.result !== "failed";
  } catch (e) {
    toasts.error(errorMessage(e));
    return false;
  } finally {
    pasting = false;
  }
}

/** Copy a text; the shelf closes per `closeOnCopy`, otherwise `message` (or "Copied") toasts. */
export async function copyText(text: string, message?: string): Promise<boolean> {
  try {
    await textCopy(text);
    noteWrite({ text });
    if (shelf.settings?.picker.closeOnCopy ?? true) await shelf.hide();
    else toasts.show(message ?? t("picker.outcome.copied"));
    return true;
  } catch (e) {
    toasts.error(errorMessage(e));
    return false;
  }
}

// ── snippets: placeholders expand on paste / copy (`overlays/snippetText.ts`) ──

/**
 * Expand a snippet, or explain why not: a placeholder that can't be filled (unknown name, bad
 * format…) or an unreadable clipboard + history for {clipboard} is shown as a toast with "Paste anyway"
 * (`proceed` runs with the text as expanded) — never silently pasted or swallowed.
 */
async function expandOrAsk(s: Snippet, proceed: (x: SnippetExpansion) => void): Promise<SnippetExpansion | null> {
  let x: SnippetExpansion;
  try {
    x = await expandNow(s.body);
  } catch (e) {
    toasts.error(errorMessage(e));
    return null;
  }
  const problem = x.clipboardFailed
    ? t("picker.snippet.clipboardFailed")
    : x.issues.length
      ? t(`settings.snippets.issue.${x.issues[0].issue}` as TranslationKey, { ph: x.issues[0].raw })
      : null;
  if (!problem) return x;
  toasts.show(problem, { error: true, duration: 8_000, action: { label: t("picker.snippet.pasteAnyway"), icon: "paste", run: () => proceed(x) } });
  return null;
}

async function pasteExpanded(s: Snippet, x: SnippetExpansion, plain: boolean, keepOpen: boolean): Promise<void> {
  if (pasting) return;
  pasting = true;
  toasts.dismiss();
  try {
    const o = await textPaste({
      text: x.text,
      plain: plain || (shelf.settings?.picker.alwaysPlain ?? false),
      caretBack: x.caretBack || undefined,
      keepOpen: keepOpen || undefined,
    });
    if (o.result !== "failed") {
      noteWrite({ text: x.text });
      void snippetMarkUsed(s.id).catch(() => {});
    }
    reportOutcome(o, keepOpen);
  } catch (e) {
    toasts.error(errorMessage(e));
  } finally {
    pasting = false;
  }
}

/** Paste a snippet with its placeholders expanded; the caret lands on {cursor}. */
export async function pasteSnippet(s: Snippet, plain: boolean, keepOpen = false): Promise<void> {
  if (pasting) return;
  const x = await expandOrAsk(s, (x) => void pasteExpanded(s, x, plain, keepOpen));
  if (x) await pasteExpanded(s, x, plain, keepOpen);
}

async function copyExpanded(s: Snippet, x: SnippetExpansion): Promise<void> {
  toasts.dismiss();
  if (await copyText(x.text)) void snippetMarkUsed(s.id).catch(() => {});
}

/** Copy a snippet with its placeholders expanded ({cursor} has no meaning here). */
export async function copySnippet(s: Snippet): Promise<void> {
  const x = await expandOrAsk(s, (x) => void copyExpanded(s, x));
  if (x) await copyExpanded(s, x);
}
