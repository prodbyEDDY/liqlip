// Pills of the shelf (SPEC §2.1, §3.9, §9.6): All · Favorites · Frequent · Text (text + contact) ·
// Links · Images (image + screenshot) · Screenshots · Files · Code · Colors · Snippets, then the
// user's folders in manual order — each with its counter from `clips_counts`. What one comes back
// for stands first, on every panel width; the built-in ones never move, so Alt+1…9 can be learned.
// Only Favorites and folders accept a dropped card. Pure — node-tested (tests/pickerPills).
import type { Counts, Filter, Folder, Kind } from "$lib/ipc/types";
import type { TranslationKey } from "$lib/i18n/en";

export type BuiltinPill = "all" | "favorites" | "frequent" | "text" | "link" | "image" | "screenshot" | "file" | "code" | "color" | "snippets";
/** `folder:<id>` for user folders. */
export type PillId = BuiltinPill | `folder:${number}`;

export interface Pill {
  id: PillId;
  /** Built-in pills are localized by id (`picker.pill.<id>`); folders show `name`. */
  builtin: boolean;
  name: string;
  count: number;
  /** Feed filter of this pill (snippets list their own store). */
  filter: Filter;
  mode: "clips" | "snippets";
  droppable: boolean;
  folderId: number | null;
}

export const BUILTIN_PILLS: readonly BuiltinPill[] = ["all", "favorites", "frequent", "text", "link", "image", "screenshot", "file", "code", "color", "snippets"];

const KIND_PILLS: Partial<Record<BuiltinPill, Kind[]>> = {
  text: ["text", "contact"],
  link: ["link"],
  image: ["image", "screenshot"], // §18.5: screenshots are pictures too…
  screenshot: ["screenshot"], // …and have their own pill (SPEC §9.6)
  file: ["file"],
  code: ["code"],
  color: ["color"],
};

export const folderPillId = (id: number): PillId => `folder:${id}`;

/** i18n key of a built-in pill's name (`picker.pill.<id>`; Screenshots and Frequent live in their
 *  rounds' blocks). */
export function pillLabelKey(id: BuiltinPill): TranslationKey {
  if (id === "screenshot") return "picker.shot.pill";
  return id === "frequent" ? "picker.use.frequent" : (`picker.pill.${id}` as TranslationKey);
}

export function folderIdOf(id: PillId): number | null {
  const m = /^folder:(\d+)$/.exec(id);
  return m ? Number(m[1]) : null;
}

/** Filter of a pill id (also for a pill that is not in the list any more). */
export function pillFilter(id: PillId): Filter {
  if (id === "favorites") return { favorites: true };
  if (id === "frequent") return { frequent: true };
  const kinds = KIND_PILLS[id as BuiltinPill];
  if (kinds) return { kinds: [...kinds] };
  const folder = folderIdOf(id);
  return folder !== null ? { folderId: folder } : {};
}

export function buildPills(counts: Counts | null, folders: readonly Folder[]): Pill[] {
  const kind = (k: Kind) => counts?.kinds[k] ?? 0;
  const count: Record<BuiltinPill, number> = {
    all: counts?.all ?? 0,
    text: kind("text") + kind("contact"),
    link: kind("link"),
    image: kind("image") + kind("screenshot"),
    screenshot: kind("screenshot"),
    file: kind("file"),
    code: kind("code"),
    color: kind("color"),
    favorites: counts?.favorites ?? 0,
    frequent: counts?.frequent ?? 0,
    snippets: counts?.snippets ?? 0,
  };
  const builtins: Pill[] = BUILTIN_PILLS.map((id) => ({
    id,
    builtin: true,
    name: id,
    count: count[id],
    filter: pillFilter(id),
    mode: id === "snippets" ? "snippets" : "clips",
    droppable: id === "favorites",
    folderId: null,
  }));
  const own: Pill[] = [...folders]
    .sort((a, b) => a.position - b.position)
    .map((f) => ({
      id: folderPillId(f.id),
      builtin: false,
      name: f.name,
      count: counts?.folders[f.id] ?? f.count,
      filter: { folderId: f.id },
      mode: "clips",
      droppable: true,
      folderId: f.id,
    }));
  return [...builtins, ...own];
}

/** Next/previous pill with wrap-around (Ctrl+Tab / Ctrl+Shift+Tab). */
export function cyclePill(pills: readonly Pill[], current: PillId, delta: number): PillId {
  if (pills.length === 0) return current;
  const i = Math.max(0, pills.findIndex((p) => p.id === current));
  return pills[(i + delta + pills.length) % pills.length].id;
}

/**
 * Whose order a feed is in (ARCHITECTURE §4.3): the user's — Favorites or a folder, where a card can
 * be dragged between others — or by use; `null` = by time.
 */
export function orderOf(filter: Filter): "favorites" | "folder" | "frequent" | null {
  if (filter.frequent) return "frequent";
  if (filter.favorites) return "favorites";
  return filter.folderId !== undefined ? "folder" : null;
}

/** Where a dragged folder pill lands: the folder id to insert before (`null` = the end). */
export function folderDropBefore(order: readonly number[], dragged: number, targetIndex: number): number | null {
  const rest = order.filter((id) => id !== dragged);
  return targetIndex >= rest.length ? null : rest[Math.max(0, targetIndex)];
}
