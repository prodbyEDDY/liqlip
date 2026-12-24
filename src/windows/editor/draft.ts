// The unsaved work of the editor window, kept through a crash or an app exit (SPEC §9.0 "nothing
// is lost", ARCHITECTURE §18.9). One slot in `localStorage`: the record, a fingerprint of the
// stored document it was started from, and the current annotations. Saving, "Don't save" and an
// undo back to the start clear it; a draft of a record that was changed since is not used.
// Pure (storage is passed in), node-tested (tests/editorDraft.test.mjs).
import type { AnnotDoc } from "$lib/ipc/types";

export const DRAFT_KEY = "liqlip.editor.draft";
/** Pasted pictures are stored inside the document; past this many characters no draft is kept. */
export const DRAFT_MAX = 4_000_000;

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/** FNV-1a over the document's JSON — tells "the same starting point", not a security hash. */
export function fingerprint(doc: AnnotDoc): string {
  const s = JSON.stringify(doc);
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
  return `${s.length}-${(h >>> 0).toString(36)}`;
}

export function saveDraft(store: Store, clipId: number, from: string, doc: AnnotDoc): void {
  try {
    const s = JSON.stringify({ clipId, from, doc });
    if (s.length > DRAFT_MAX) store.removeItem(DRAFT_KEY); // an older draft would be misleading
    else store.setItem(DRAFT_KEY, s);
  } catch {
    clearDraft(store); // quota / blocked storage: no draft rather than a stale one
  }
}

/** The draft of this record, if it was started from this very document. */
export function readDraft(store: Store, clipId: number, from: string): AnnotDoc | null {
  try {
    const d = JSON.parse(store.getItem(DRAFT_KEY) ?? "null") as { clipId?: unknown; from?: unknown; doc?: unknown } | null;
    if (!d || d.clipId !== clipId || d.from !== from || !d.doc || typeof d.doc !== "object") return null;
    return d.doc as AnnotDoc;
  } catch {
    return null;
  }
}

export function clearDraft(store: Store): void {
  try {
    store.removeItem(DRAFT_KEY);
  } catch {
    /* blocked storage: nothing was kept either */
  }
}
