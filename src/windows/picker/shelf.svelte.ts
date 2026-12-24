// The shelf session: open/close lifecycle (`picker:open` / `picker:close`), layout, settings,
// target, pills + folders, the search (chips + debounced text), counters, app icons, capture
// and stack state, live updates (`clips:changed`) and keyboard navigation. Records and
// selection live in `feed` / `selection`; actions on records in `actions.svelte.ts`.
import { tick, untrack } from "svelte";
import {
  appsList,
  captureResume,
  captureStatus,
  clipDetail,
  clipRename,
  clipsCounts,
  clipsList,
  clipsUndo,
  folderCreate,
  folderDelete,
  folderMove,
  folderRename,
  foldersList,
  pickerHide,
  pickerMakeInteractive,
  pickerTarget,
  settingsGet,
  snippetExpand,
  snippetsList,
  stackGet,
} from "$lib/ipc/commands";
import {
  onCaptureStatus,
  onClipsChanged,
  onPickerClose,
  onPickerLayout,
  onPickerOpen,
  onSettingsChanged,
  onSnippetExpand,
  onStackChanged,
} from "$lib/ipc/events";
import { errorCode, errorMessage } from "$lib/ipc/errors";
import { isTauri } from "$lib/ipc/runtime";
import type {
  AppInfo,
  CaptureStatus,
  Clip,
  ClipDetail,
  ClipsChanged,
  Counts,
  Folder,
  PickerLayout,
  PickerOpen,
  Settings,
  SnippetExpand,
  Stack,
  TargetInfo,
} from "$lib/ipc/types";
import { t } from "$lib/i18n/index.svelte";
import { feed, PAGE, type FeedSource } from "./feed.svelte";
import { selection } from "./selection.svelte";
import { overlays } from "./overlays.svelte";
import { toasts, type ToastAction, type UndoStep } from "./toasts.svelte";
import { view } from "./view.svelte";
import { buildPills, cyclePill, folderIdOf, folderPillId, orderOf, pillFilter, type Pill, type PillId } from "./pills";
import { extractChips, filterForWord, mergeFilters, parseQuery, type ParsedQuery, type SuggestContext, type Suggestion } from "./query";
import { setInput } from "$lib/motion/input";
import { expandNow } from "./overlays/snippetText";
import { searchTerms } from "./highlight";
import { swapLayout } from "./layoutSwap";
import { indexAfterRemoval, navGrid, navigate, rangeBetween, type NavDir } from "./gridNav";

const DEFAULT_LAYOUT: PickerLayout = { position: "center", centerRow: false, width: 760, height: 640, bleed: 72 };
/** Rows stay painted through the exit (`--dur-exit`, 140 ms), then are released (ARCHITECTURE
 *  §9.7). Equal to HIDE_GRACE in picker/mod.rs. */
const RELEASE_MS = 200;
/** A summoned shelf waits this long for its first rows before it appears without them. */
const FIRST_ROWS_MS = 50;
/** Short: the previous rows stay until the answer, so an extra query costs nothing visible. */
const SEARCH_DEBOUNCE_MS = 60;
/** A burst of live changes (copies, retention) becomes one refresh. */
const CHANGED_DEBOUNCE_MS = 250;
const REMEMBER_MS = 60_000;
/** Echo window for our own optimistic mutations (`clips:changed {origin:'user'}`). */
const OWN_ECHO_MS = 4_000;
/** Ctrl+A takes at most this many records. */
const SELECT_MAX = 1_000;

export type FolderError = "exists" | "invalid" | "failed";

/** A `ClipDetail` trimmed back to the list shape. */
function toClip(d: ClipDetail): Clip {
  const { text: _t, wordCount: _w, lineCount: _l, files: _f, imageUrl: _i, ocrText: _o, ...clip } = d;
  return clip;
}

class Shelf {
  // ── session ──
  /** Logical state: between `picker:open` and `picker:close`. */
  open = $state(false);
  /** The panel is in the DOM (from `picker:open` until the exit animation ends). While closed
   *  nothing is rendered: the armed hover window is visible and transparent (W1-D). */
  rendered = $state(false);
  /** The panel carries its open styles (one frame after mounting, so the entrance plays). */
  shown = $state(false);
  interactive = $state(true);
  mode = $state<PickerOpen["mode"]>("summon");
  target = $state.raw<TargetInfo | null>(null);
  layout = $state.raw<PickerLayout>(DEFAULT_LAYOUT);
  settings = $state.raw<Settings | null>(null);

  // ── around the feed ──
  counts = $state.raw<Counts | null>(null);
  folders = $state.raw<Folder[]>([]);
  apps = $state.raw<ReadonlyMap<number, AppInfo>>(new Map());
  capture = $state.raw<CaptureStatus>({ pausedUntil: null, ignoreNext: false, collectToStack: false });
  stack = $state.raw<Stack>({ items: [] });

  // ── filters ──
  pill = $state<PillId>("all");
  /** Committed filter tokens shown as chips (raw text, e.g. `app:chrome`). */
  chips = $state.raw<string[]>([]);
  /** Text in the search input (as typed). */
  draft = $state("");
  /** `draft` after the debounce — what the feed is queried with. */
  query = $state("");
  /** The clock `date:` tokens are relative to (set on open). */
  clock = $state(Date.now());

  // ── ui ──
  /** A capture arrived while scrolled down: "New items · Show". */
  pendingNew = $state(false);
  /** The search found nothing, but the same keys in the other layout would ("ghbdtn" → "привет"). */
  otherLayout = $state<string | null>(null);
  /** Nothing found here, but there is something in another place: every tab, or the snippets. */
  elsewhere = $state<{ where: "all" } | { where: "snippets"; n: number } | null>(null);
  /** Cards dropped on "+": the folder being named is for them. */
  newFolderFor = $state<number[] | null>(null);
  /** The remembered search was selected by the shelf on open (not by the user). */
  autoSelected = false;
  /** Card whose title is being edited inline (F2). */
  renamingId = $state<number | null>(null);
  /** Card under the pointer (its hover actions are rendered). */
  hoveredId = $state<number | null>(null);
  /** The mouse is what the user is acting with: it moved since the last key (`Picker.svelte`). A
   *  shelf that opens under a resting pointer belongs to the keyboard — no hover, keyboard hints. */
  pointing = $state(false);
  /** Folder pill being renamed inline (double click / context menu). */
  renamingFolder = $state<number | null>(null);
  /** Time from `picker:open` to the first cards in the DOM (ms), for the report / diagnostics. */
  lastOpenMs = $state<number | null>(null);
  searchEl: HTMLInputElement | null = null;
  /** The panel (overlay layers position themselves relative to it: its transform makes it
   *  the containing block of fixed descendants). */
  panelEl: HTMLElement | null = null;

  #closedAt = 0;
  /** Something was copied since the shelf closed. */
  #copiedSince = false;
  /** Reopened where the user left it (a search, a pill): the card they were on. */
  #returnTo: number | null = null;
  #lastKey = "";
  /** The latest feed load, selection included (`settle` waits for it). */
  #loading: Promise<void> = Promise.resolve();
  #releaseTimer: ReturnType<typeof setTimeout> | undefined;
  #searchTimer: ReturnType<typeof setTimeout> | undefined;
  #changedTimer: ReturnType<typeof setTimeout> | undefined;
  #changes: ClipsChanged[] = [];
  #own = new Map<number, number>();
  #appsAt = 0;
  #captureSynced = false;
  #stackSynced = false;

  // ── derived ──
  horizontal = $derived(
    this.layout.position === "top" || this.layout.position === "bottom" || (this.layout.position === "center" && this.layout.centerRow),
  );
  pills: Pill[] = $derived(buildPills(this.counts, this.folders));
  activePill: Pill | null = $derived(this.pills.find((p) => p.id === this.pill) ?? null);
  queryCtx: SuggestContext = $derived({ apps: [...this.apps.values()], folders: this.folders, now: this.clock });
  parsed: ParsedQuery = $derived(parseQuery([...this.chips, this.query].join(" "), this.queryCtx));
  source: FeedSource = $derived.by(() => {
    const p = this.parsed;
    if (p.snippets || this.pill === "snippets") return { mode: "snippets", text: p.text };
    if (p.impossible) return { mode: "none" };
    const filter = mergeFilters(pillFilter(this.pill), p.filter);
    if (!filter) return { mode: "none" };
    return { mode: "clips", query: { text: p.text, exclude: p.exclude, filter, cursor: null, limit: PAGE } };
  });
  sourceKey = $derived(JSON.stringify(this.source));
  /** Whose order the cards are in; `null` = by time (`orderOf`). */
  order = $derived(this.source.mode === "clips" ? orderOf(this.source.query.filter) : null);
  /** The order is the user's own: cards can be moved in it. */
  manual = $derived(this.order === "favorites" || this.order === "folder" ? this.order : null);
  /** Terms highlighted in previews and titles. */
  terms: string[] = $derived(searchTerms(this.parsed.text));
  /** No text and no chips in the search. */
  searchEmpty = $derived(this.draft.trim() === "" && this.chips.length === 0);
  /** The last word typed names a filter ("telegram", "вчера"): offered next to the search (Tab), and
   *  on "Nothing found" (Enter). */
  offeredFilter: Suggestion | null = $derived.by(() => {
    const word = /\S+$/.exec(this.draft)?.[0];
    if (!word || this.parsed.snippets || this.pill === "snippets") return null;
    const f = filterForWord(word, this.queryCtx);
    // "Links" on the Images pill: together they can show nothing.
    return f && mergeFilters(pillFilter(this.pill), parseQuery(f.insert, this.queryCtx).filter) ? f : null;
  });
  paused = $derived(this.capture.pausedUntil !== null);
  /** Nothing was ever copied, filed or saved: the shelf shows how to start, not filters over nothing. */
  untouched = $derived(
    this.pill === "all" &&
      this.searchEmpty &&
      this.folders.length === 0 &&
      // The counters may answer after the first page: an empty page says the same.
      (this.counts ? this.counts.all === 0 && this.counts.snippets === 0 : feed.status === "ready" && feed.mode === "clips" && feed.count === 0),
  );

  // ── lifecycle ──

  /** Subscribe to the backend and start the reactive wiring. Returns the disposer. */
  async start(): Promise<() => void> {
    const offs = await Promise.all([
      onPickerOpen((p) => this.#onOpen(p)),
      onPickerClose(() => this.#onClose()),
      onPickerLayout((l) => (this.layout = l)),
      onClipsChanged((c) => this.#onChanged(c)),
      onCaptureStatus((s) => {
        this.capture = s;
        this.#captureSynced = true;
      }),
      onStackChanged((s) => {
        this.stack = s;
        this.#stackSynced = true;
      }),
      onSettingsChanged((s) => this.#onSettings(s)),
      onSnippetExpand((p) => void this.#expandSnippet(p)),
    ]);
    // A cursor of another order (e.g. favoritesFirst flipped between pages) is rejected by
    // the store with `invalid: cursor`: start the feed again from the first page.
    feed.onInvalidCursor = () => void this.#reload(true);
    const stopEffects = $effect.root(() => {
      $effect(() => {
        view.horizontal = this.horizontal;
        // = the panel padding (--pad-panel): the first card lines up with the pills.
        view.stripLead = 12;
      });
      // Typing is debounced; chips and pills apply at once.
      $effect(() => {
        const d = this.draft;
        if (d === untrack(() => this.query)) return;
        clearTimeout(this.#searchTimer);
        this.#searchTimer = setTimeout(() => (this.query = d), SEARCH_DEBOUNCE_MS);
      });
      // Any change of what the grid shows reloads it from the top.
      $effect(() => {
        if (!this.open) return;
        const key = this.sourceKey;
        untrack(() => {
          if (key === this.#lastKey) return;
          this.#lastKey = key;
          void this.#reload(false);
        });
      });
    });
    void settingsGet()
      .then((s) => (this.settings ??= s))
      .catch(() => {});
    // `picker_target` is a safe read in Rust. The browser mock answers it by "summoning" the
    // shelf (there is no hotkey in a browser tab). Inside Tauri, a window that is already
    // visible at mount was summoned before these listeners existed: open it here.
    void pickerTarget()
      .then(async (target) => {
        if (!isTauri() || this.open) return;
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        if ((await getCurrentWindow().isVisible()) && !this.open) {
          this.#onOpen({ mode: "summon", target, interactive: document.hasFocus() });
        }
      })
      .catch(() => {});
    return () => {
      for (const off of offs) off();
      stopEffects();
      clearTimeout(this.#releaseTimer);
      clearTimeout(this.#searchTimer);
      clearTimeout(this.#changedTimer);
    };
  }

  /** A snippet's keyword was typed in some window: fill in the placeholders and hand the text back
   *  (ARCHITECTURE §6.10). The person is typing elsewhere — a failure stays quiet, the keyword
   *  just remains as typed. */
  async #expandSnippet({ token, snippet }: SnippetExpand): Promise<void> {
    try {
      const { text, caretBack } = await expandNow(snippet.body);
      await snippetExpand({ token, text, caretBack: caretBack || undefined });
    } catch {
      /* late or refused: nothing was erased */
    }
  }

  #onSettings(s: Settings): void {
    const prev = this.settings;
    this.settings = s;
    // The feed order changed: the old cursor is now `invalid: cursor` — start from page one.
    if (prev && prev.picker.favoritesFirst !== s.picker.favoritesFirst && this.open) void this.#reload(false);
  }

  #onOpen(p: PickerOpen): void {
    // A second `picker:open` without a close in between (hover → summon by the hotkey) only
    // switches the mode and focus — search, selection and scroll stay (W1-D, ARCHITECTURE §7.8).
    if (this.open) {
      this.mode = p.mode;
      this.target = p.target;
      this.interactive = p.interactive;
      if (p.interactive) this.#focusAfterOpen();
      return;
    }
    clearTimeout(this.#releaseTimer);
    const remember = this.settings?.picker.rememberSearch ?? "60s";
    const closedFor = this.#closedAt ? Date.now() - this.#closedAt : 0;
    // Back within a minute — to where one was. Unless something was copied meanwhile: then the shelf
    // is opened for that, and it must be the first card ("hotkey, Enter" pastes the last copy).
    if (this.#closedAt && (remember === "never" || (remember === "60s" && (closedFor > REMEMBER_MS || this.#copiedSince)))) {
      this.pill = "all";
      this.chips = [];
      this.draft = "";
    }
    if (this.pill === "all" && this.searchEmpty) this.#returnTo = null;
    this.#copiedSince = false;
    clearTimeout(this.#searchTimer);
    this.query = this.draft;
    this.clock = Date.now();
    this.mode = p.mode;
    this.target = p.target;
    this.interactive = p.interactive;
    this.pendingNew = false;
    // Reopened within the exit animation with the same query: the rows are still there — from
    // the top, like any other open.
    const keep = feed.status === "ready" && !feed.pending && this.sourceKey === this.#lastKey;
    if (keep) {
      view.scrollToStart();
      selection.clearMulti();
      this.#focusFirst();
    }
    selection.userMoved = false;
    this.pointing = p.mode === "hover";
    this.open = true;
    this.rendered = true;
    this.#lastKey = this.sourceKey;
    // Mount in the closed pose, flush layout, then switch to the open pose: the slide of a
    // hover-opened shelf plays without waiting for an animation frame.
    if (p.mode === "hover") setInput("pointer");
    const whole = keep || p.mode === "hover";
    void tick().then(() => {
      void this.panelEl?.getBoundingClientRect();
      if (whole) this.shown = this.open;
      if (!this.open || !this.interactive) return;
      this.#focusAfterOpen();
      // A remembered search is selected: typing starts a new one instead of continuing the old.
      if (this.draft && this.searchEl) {
        this.searchEl.select();
        this.autoSelected = true;
      }
    });
    const t0 = performance.now();
    const loaded = this.#reload(keep);
    // Summoned: one finished picture instead of a flash of skeletons — the panel appears with
    // its cards, or without them if they take longer than a few frames. Keys work meanwhile.
    if (!whole) {
      const show = () => (this.shown = this.open);
      setTimeout(show, FIRST_ROWS_MS);
      void loaded.then(tick).then(show, show);
    }
    void loaded.then(async () => {
      // Cards are in the DOM after the next microtask flush; the browser paints them on the
      // following frame. (Measured without requestAnimationFrame: it is throttled while the
      // window is not composited, which would inflate the number.)
      await tick();
      this.lastOpenMs = Math.round(performance.now() - t0);
      if (import.meta.env.DEV) console.info(`[picker] ${feed.count} cards in the DOM ${this.lastOpenMs} ms after picker:open`);
    });
    void this.refreshMeta();
    // Both capture status and paste stack are pushed live via events after initial hydration.
    if (!this.#captureSynced) {
      void captureStatus()
        .then((s) => {
          this.capture = s;
          this.#captureSynced = true;
        })
        .catch(() => {});
    }
    if (!this.#stackSynced) {
      void stackGet()
        .then((s) => {
          this.stack = s;
          this.#stackSynced = true;
        })
        .catch(() => {});
    }
  }

  /** Focus the search now and on the next frame: focusing in the same tick as the OS
   *  activation can be swallowed by that transition (Liquid Tools), and a frame may never
   *  come while the window isn't composited. */
  #focusAfterOpen(): void {
    this.focusSearch(false);
    requestAnimationFrame(() => {
      if (!this.open) return;
      // The frame can come late (a window that isn't composited yet): by then the user may
      // have moved on — Ctrl+K's filter, a new-folder field. Don't pull focus back from them.
      const a = document.activeElement;
      if (a && a !== document.body && a !== this.searchEl && this.panelEl?.contains(a)) return;
      this.focusSearch(false);
    });
  }

  #onClose(): void {
    if (!this.open) return;
    this.open = false;
    this.otherLayout = null;
    this.elsewhere = null;
    this.newFolderFor = null;
    this.#returnTo = selection.current;
    this.#copiedSince = false;
    this.shown = false;
    this.#closedAt = Date.now();
    overlays.closeAll();
    this.renamingId = null;
    clearTimeout(this.#releaseTimer);
    this.#releaseTimer = setTimeout(() => {
      this.rendered = false;
      feed.release();
      selection.reset();
      this.pendingNew = false;
      this.#lastKey = "";
    }, RELEASE_MS);
  }

  /** Esc reached the end of the chain, or the user dismissed: close and give focus back. */
  async hide(): Promise<void> {
    try {
      await pickerHide(true);
    } catch (e) {
      toasts.error(errorMessage(e));
    }
  }

  // ── loading ──

  #reload(keep: boolean): Promise<void> {
    // A live refresh in the middle of a new query answers that query: it is not a quiet one.
    this.#loading = this.#load(keep && !feed.pending);
    return this.#loading;
  }

  /** What is on screen does not answer the search field yet (typed text not queried, answer on
   *  its way, first rows after opening). */
  get stale(): boolean {
    return this.draft !== this.query || feed.pending || (this.open && this.sourceKey !== this.#lastKey);
  }

  /** Bring the feed up to date with the search field NOW (no debounce) and wait for it: Enter
   *  right after typing — or right after the hotkey — acts on the record the search finds, never
   *  on the one left from the previous query. False = nothing to act on (closed, failed). */
  async settle(): Promise<boolean> {
    while (this.open && this.stale) {
      clearTimeout(this.#searchTimer);
      this.query = this.draft;
      if (this.sourceKey !== this.#lastKey) {
        this.#lastKey = this.sourceKey;
        void this.#reload(false);
      }
      await this.#loading;
    }
    return this.open && feed.status === "ready";
  }

  async #load(keep: boolean): Promise<void> {
    const source = this.source;
    const prevId = selection.current;
    const prevIndex = feed.indexOf(prevId);
    if (!keep) {
      this.otherLayout = null;
      this.elsewhere = null;
    }
    let ok: boolean;
    try {
      ok = await feed.load(source, keep);
    } catch (e) {
      toasts.error(errorMessage(e));
      return;
    }
    if (!ok) return;
    this.pendingNew = false; // whatever arrived meanwhile is in these rows
    if (!keep) {
      view.scrollToStart();
      if (feed.count === 0) void this.#lookElsewhere();
    }
    if (!keep || !selection.userMoved) {
      this.#focusFirst();
      selection.userMoved = false;
      if (!keep) selection.clearMulti();
    } else if (feed.indexOf(prevId) < 0) {
      selection.focus(feed.idAt(Math.max(0, Math.min(prevIndex, feed.count - 1))), false);
    }
    selection.prune((id) => feed.index.has(id));
    this.#ensureApps();
  }

  /** The cursor of a fresh list: the first card — or, reopened, the one the user was on. */
  #focusFirst(): void {
    const back = feed.indexOf(this.#returnTo);
    this.#returnTo = null;
    selection.focus(feed.idAt(Math.max(0, back)), false);
    if (back > 0) void tick().then(() => view.reveal(back));
  }

  /** Nothing found: what would find something? The text typed in the other keyboard layout, the same
   *  search in every tab, the snippets. Each is offered only when it does. */
  async #lookElsewhere(): Promise<void> {
    const source = this.source;
    const p = this.parsed;
    const key = this.#lastKey;
    const current = () => this.open && key === this.#lastKey && this.draft === this.query;
    const finds = async (text: string, filter = p.filter) =>
      (await clipsList({ text, exclude: p.exclude, filter, cursor: null, limit: 1 })).items.length > 0;
    try {
      const other = swapLayout(this.query);
      if (source.mode === "clips" && p.text && other) {
        const text = parseQuery([...this.chips, other].join(" "), this.queryCtx).text;
        if (await finds(text, source.query.filter)) {
          if (current()) this.otherLayout = other;
          return;
        }
      }
      if (p.impossible || (this.searchEmpty && !p.text)) return; // an empty pill explains itself
      if (this.pill !== "all" && !p.snippets && (await finds(p.text))) {
        if (current()) this.elsewhere = { where: "all" };
        return;
      }
      if (source.mode !== "snippets" && p.text) {
        const n = (await snippetsList(p.text)).length;
        if (n && current()) this.elsewhere = { where: "snippets", n };
      }
    } catch {
      // Only suggestions: "Nothing found" stands without them.
    }
  }

  /** Enter on "Nothing found": the offer on screen, if there is one. */
  takeOffer(): void {
    if (this.otherLayout !== null) this.useOtherLayout();
    else if (this.offeredFilter) this.takeOfferedFilter();
    else if (this.elsewhere) this.goElsewhere();
  }

  /** The same search where it finds something. */
  goElsewhere(): void {
    const to = this.elsewhere;
    if (!to) return;
    this.elsewhere = null;
    // Filters are for records; the snippets know only words.
    if (to.where === "snippets") this.chips = [];
    this.setPill(to.where);
  }

  /** "Search for «привет»" (the button, or Enter while it is offered). */
  useOtherLayout(): void {
    const other = this.otherLayout;
    if (other === null) return;
    this.otherLayout = null;
    this.draft = other;
    this.query = other;
  }

  /** Scrolled back up to the newest records while "New items" was waiting: show them, keeping
   *  the card under the cursor. */
  catchUp(): void {
    if (this.pendingNew && !overlays.top && this.renamingId === null) void this.#reload(true);
  }

  /** Error state → "Try again". */
  retry(): void {
    void this.#reload(false);
    void this.refreshMeta();
  }

  /** "New items · Show": back to the top with the fresh records. */
  showNew(): void {
    this.pendingNew = false;
    void this.#reload(false);
  }

  /** Counters, folders and (when stale) app icons. */
  async refreshMeta(): Promise<void> {
    try {
      const [counts, folders] = await Promise.all([clipsCounts(), foldersList()]);
      this.counts = counts;
      this.folders = folders;
    } catch {
      // The grid shows the error state for the feed itself; stale counters are harmless.
    }
    this.#ensureApps(true);
  }

  #ensureApps(force = false): void {
    const missing = feed.items.some((c) => c.appId !== null && !this.apps.has(c.appId));
    const stale = Date.now() - this.#appsAt > 5_000;
    if (!(force || missing) || !stale) return;
    this.#appsAt = Date.now();
    void appsList()
      .then((list) => (this.apps = new Map(list.map((a) => [a.id, a]))))
      .catch(() => {});
  }

  // ── live updates ──

  /** Our own mutation of these records — its `clips:changed` echo needs no refresh. */
  markOwn(ids: readonly number[]): void {
    const now = Date.now();
    for (const id of ids) this.#own.set(id, now);
    if (this.#own.size > 500) {
      for (const [id, at] of this.#own) if (now - at > OWN_ECHO_MS) this.#own.delete(id);
    }
  }

  #isOwn(c: ClipsChanged): boolean {
    const now = Date.now();
    return c.origin === "user" && !!c.ids?.length && c.ids.every((id) => now - (this.#own.get(id) ?? 0) < OWN_ECHO_MS);
  }

  #onChanged(c: ClipsChanged): void {
    if (!this.open && c.origin === "capture" && c.change !== "deleted") this.#copiedSince = true;
    this.#changes.push(c);
    clearTimeout(this.#changedTimer);
    this.#changedTimer = setTimeout(() => void this.#applyChanges(), CHANGED_DEBOUNCE_MS);
  }

  async #applyChanges(): Promise<void> {
    const batch = this.#changes;
    this.#changes = [];
    if (!this.open) return; // a closed shelf reloads on open anyway
    void this.refreshMeta();
    if (batch.some((c) => c.change === "reset")) {
      await this.#reload(false);
      return;
    }
    const foreign = batch.filter((c) => !this.#isOwn(c));
    if (foreign.length === 0) return;
    // No ids = "re-read everything" (folder / snippet edits, the tray's "delete recent").
    if (foreign.some((c) => !c.ids?.length)) {
      await this.#reload(true);
      return;
    }
    if (feed.mode === "snippets") return;

    const deleted = foreign.filter((c) => c.change === "deleted").flatMap((c) => c.ids ?? []);
    if (deleted.length) this.#dropRows(deleted);

    // A capture (new copy, or a re-copy raising an old record) belongs at the top.
    const captured = foreign.some((c) => c.origin === "capture" && c.change !== "deleted");
    const added = foreign.some((c) => c.change === "added");
    if (captured || added) {
      const busy = view.scrolled || overlays.top !== null || this.renamingId !== null;
      if (!busy) await this.#reload(true);
      else if (captured && (await this.#hasNewer())) this.pendingNew = true; // own/other-window additions never show the plaque
      return;
    }
    const updated = [...new Set(foreign.filter((c) => c.change === "updated").flatMap((c) => c.ids ?? []))].filter((id) => feed.clip(id));
    if (updated.length > 20) {
      if (!view.scrolled) await this.#reload(true);
      return;
    }
    for (const id of updated) {
      clipDetail(id)
        .then((d) => feed.replace(toClip(d)))
        .catch((e) => {
          if (errorCode(e) === "not_found") this.#dropRows([id]);
        });
    }
  }

  /** Is there a record in this very list that was copied after everything shown? ("New items" over a
   *  folder, or over pictures when a word was copied, would lead nowhere.) */
  async #hasNewer(): Promise<boolean> {
    const s = this.source;
    if (s.mode !== "clips" || this.order !== null) return false;
    const newest = Math.max(0, ...feed.items.map((c) => c.copiedAt));
    const since = Math.max(newest + 1, s.query.filter.since ?? 0);
    try {
      return (await clipsList({ ...s.query, filter: { ...s.query.filter, since }, limit: 1 })).items.length > 0;
    } catch {
      return false;
    }
  }

  /** Remove rows and keep the cursor on the card that took the removed one's place. */
  #dropRows(ids: readonly number[]): { clip: Clip; index: number }[] {
    const at = feed.indexOf(selection.current);
    const removed = feed.remove(ids);
    if (selection.current !== null && !feed.index.has(selection.current)) {
      const next = indexAfterRemoval(at, removed.map((r) => r.index), feed.count);
      selection.focus(next < 0 ? null : feed.idAt(next), false);
    }
    selection.prune((id) => feed.index.has(id));
    return removed;
  }

  /** Optimistic removal used by actions (delete, move out of the shown folder…); returns
   *  the removed rows for a rollback (`feed.restore`). */
  dropRows(ids: readonly number[]): { clip: Clip; index: number }[] {
    return this.#dropRows(ids);
  }

  // ── search ──

  /** Input text changed. Finished tokens become chips; returns the text the input should
   *  now hold (differs from `value` when a chip was taken out). */
  setDraft(value: string): string {
    this.autoSelected = false;
    const { chips, rest } = extractChips(value, this.queryCtx);
    if (chips.length) {
      this.chips = [...this.chips, ...chips];
      this.draft = rest;
      return rest;
    }
    this.draft = value;
    return value;
  }

  /** Accept an autocomplete suggestion: the word `[start, end)` becomes a chip. */
  acceptToken(insert: string, start: number, end: number): string {
    const rest = (this.draft.slice(0, start) + this.draft.slice(end)).replace(/\s{2,}/g, " ").trimStart();
    this.chips = [...this.chips, insert];
    this.draft = rest;
    return rest;
  }

  /** Take the offered filter: the word becomes its chip. */
  takeOfferedFilter(): void {
    const f = this.offeredFilter;
    if (!f) return;
    clearTimeout(this.#searchTimer);
    this.acceptToken(f.insert, this.draft.length - (/\S+$/.exec(this.draft)?.[0].length ?? 0), this.draft.length);
    this.query = this.draft;
  }

  removeChip(index: number): void {
    this.chips = this.chips.filter((_, i) => i !== index);
  }

  clearSearch(): void {
    clearTimeout(this.#searchTimer);
    this.chips = [];
    this.draft = "";
    this.query = "";
  }

  focusSearch(select = true): void {
    const el = this.searchEl;
    if (!el) return;
    el.focus({ preventScroll: true });
    if (select) el.select();
  }

  /** Hover-opened shelf: the first click into the search makes it keyboard-interactive. */
  async makeInteractive(): Promise<void> {
    if (this.interactive) return;
    try {
      await pickerMakeInteractive();
      this.interactive = true;
    } catch (e) {
      toasts.error(errorMessage(e));
    }
  }

  // ── pills ──

  setPill(id: PillId): void {
    if (this.pill === id) return;
    this.pill = id;
    selection.clearMulti();
  }

  cyclePill(delta: number): void {
    this.setPill(cyclePill(this.pills, this.pill, delta));
  }

  pillAt(n: number): void {
    const p = this.pills[n - 1];
    if (p) this.setPill(p.id);
  }

  // ── navigation ──

  /** `extend` — the range from the anchor grows (Shift); `keep` — the marks stay (Ctrl). */
  navigate(dir: NavDir, how: "move" | "extend" | "keep"): void {
    if (feed.count === 0) return;
    const from = feed.indexOf(selection.current);
    const r = navigate(from, dir, navGrid(view.geometry, view.extent));
    this.#moveTo(r.index, how);
    if (r.hitEnd && feed.hasMore) {
      void feed.loadMore().then((added) => {
        if (!added || dir === "end" || feed.indexOf(selection.current) !== r.index) return;
        this.#moveTo(navigate(from, dir, navGrid(view.geometry, view.extent)).index, how);
      });
    }
  }

  #moveTo(index: number, how: "move" | "extend" | "keep"): void {
    const id = feed.idAt(index);
    if (id === null) return;
    if (how === "extend" && feed.mode === "clips") {
      if (selection.anchor === null || !feed.index.has(selection.anchor)) selection.anchor = selection.current ?? id;
      const a = feed.indexOf(selection.anchor);
      selection.setMany(this.pasteOrder(rangeBetween(a, index)));
    } else if (how !== "keep") {
      selection.clearMulti();
    }
    selection.focus(id);
    view.reveal(index);
  }

  /** Shift+click: range from the anchor (or the current card) to `id`. */
  selectRange(id: number): void {
    const anchor = selection.anchor ?? selection.current ?? id;
    const a = feed.indexOf(anchor);
    const b = feed.indexOf(id);
    if (a < 0 || b < 0) return;
    selection.anchor = anchor;
    selection.setMany(this.pasteOrder(rangeBetween(a, b)));
    selection.focus(id);
  }

  /** A range in the order to paste it. Things copied one after another go back in the order they were
   *  copied — the feed shows them the other way round, the last one first. Where the order is not by
   *  time, as they are shown. */
  pasteOrder(indices: readonly number[]): number[] {
    const list = indices.map((i) => feed.items[i]);
    if (this.order === null) list.sort((a, b) => a.copiedAt - b.copiedAt || a.id - b.id);
    return list.map((c) => c.id);
  }

  /** Everything the view has, not just the pages loaded so far (up to SELECT_MAX). */
  async selectAll(): Promise<void> {
    if (feed.mode !== "clips" || feed.count === 0) return;
    const key = this.#lastKey;
    await feed.loadAll(SELECT_MAX);
    if (!this.open || key !== this.#lastKey) return;
    selection.setMany(this.pasteOrder(feed.items.map((_, i) => i)));
    selection.anchor = feed.idAt(0);
  }

  /** Records an action applies to: the multi-selection, else the current card. */
  targets(): number[] {
    return selection.targets();
  }

  // ── Esc chain (SPEC §3.5): layers → selection → search → close ──

  escape(): void {
    if (overlays.top) {
      overlays.close();
      return;
    }
    if (this.renamingId !== null) {
      this.renamingId = null;
      return;
    }
    if (selection.multi) {
      selection.clearMulti();
      return;
    }
    if (!this.searchEmpty) {
      this.clearSearch();
      return;
    }
    void this.hide();
  }

  // ── rename (F2) ──

  startRename(id: number | null): void {
    if (id === null || feed.mode !== "clips" || !feed.clip(id)) return;
    // The title field needs the keyboard (a hover-opened shelf doesn't have it).
    void this.makeInteractive();
    selection.focus(id);
    view.reveal(feed.indexOf(id));
    this.renamingId = id;
  }

  async commitRename(id: number, title: string): Promise<void> {
    this.renamingId = null;
    this.focusSearch(false);
    const clip = feed.clip(id);
    const next = title.trim() || null;
    if (!clip || next === clip.title) return;
    await this.#setTitle(id, next, clip.title);
  }

  async #setTitle(id: number, title: string | null, prev: string | null): Promise<void> {
    this.markOwn([id]);
    feed.patch(id, { title });
    try {
      feed.replace(await clipRename(id, title));
      toasts.rememberUndo({ ids: [id], run: async () => (await clipRename(id, prev)) !== null });
    } catch (e) {
      feed.patch(id, { title: prev });
      toasts.error(errorMessage(e));
    }
  }

  // ── folders ──

  folderName(id: number | null): string {
    return this.folders.find((f) => f.id === id)?.name ?? "";
  }

  #folderError(e: unknown): FolderError {
    const raw = String(e);
    if (errorCode(e) === "invalid") return raw.includes("exists") ? "exists" : "invalid";
    return "failed";
  }

  /** Create a folder and switch to it; returns an error code to show inline, or null. */
  async createFolder(name: string): Promise<FolderError | null> {
    const n = name.trim();
    if (!n || [...n].length > 64) return "invalid";
    try {
      const f = await folderCreate(n);
      this.folders = [...this.folders, f];
      this.setPill(folderPillId(f.id));
      void this.refreshMeta();
      return null;
    } catch (e) {
      return this.#folderError(e);
    }
  }

  async renameFolder(id: number, name: string): Promise<FolderError | null> {
    const n = name.trim();
    if (!n || [...n].length > 64) return "invalid";
    if (n === this.folderName(id)) return null;
    try {
      const f = await folderRename(id, n);
      this.folders = this.folders.map((x) => (x.id === id ? { ...x, name: f.name } : x));
      return null;
    } catch (e) {
      return this.#folderError(e);
    }
  }

  async deleteFolder(id: number, withClips: boolean): Promise<void> {
    const name = this.folderName(id);
    const before = this.folders;
    this.folders = this.folders.filter((f) => f.id !== id);
    if (folderIdOf(this.pill) === id) this.setPill("all");
    try {
      const { undoToken } = await folderDelete(id, withClips);
      const step = this.rememberUndo(undoToken, []);
      toasts.show(t("picker.toast.folderDeleted", { name }), { icon: "trash", action: this.undoAction(step) });
    } catch (e) {
      this.folders = before;
      toasts.error(errorMessage(e));
    }
    void this.refreshMeta();
  }

  /** Reorder folders (drag on the pills); `beforeId: null` = to the end. */
  async moveFolder(id: number, beforeId: number | null): Promise<void> {
    const before = this.folders;
    const list = before.filter((f) => f.id !== id);
    const moved = before.find((f) => f.id === id);
    if (!moved) return;
    const at = beforeId === null ? list.length : list.findIndex((f) => f.id === beforeId);
    list.splice(at < 0 ? list.length : at, 0, moved);
    this.folders = list.map((f, i) => ({ ...f, position: i + 1 }));
    try {
      await folderMove(id, beforeId);
    } catch (e) {
      this.folders = before;
      toasts.error(errorMessage(e));
    }
  }

  // ── undo (Ctrl+Z / toast) ──

  /** An operation the store can take back (`clips_undo`). */
  rememberUndo(token: string, ids: readonly number[]): UndoStep {
    return toasts.rememberUndo({ ids, run: () => clipsUndo(token) });
  }

  /** The "Undo" of a toast. */
  undoAction(step: UndoStep): ToastAction {
    return { label: t("common.undo"), run: () => void this.undo(step) };
  }

  /** Take back the last operation (Ctrl+Z), or the given one. */
  async undo(which?: UndoStep): Promise<void> {
    const step = toasts.takeUndo(which);
    if (!step) {
      if (which) toasts.error(t("picker.toast.undoExpired"));
      return;
    }
    toasts.dismiss();
    this.markOwn(step.ids);
    try {
      if (await step.run()) {
        toasts.show(t("picker.toast.restored"), { icon: "undo" });
        await Promise.all([this.#reload(true), this.refreshMeta()]);
        // Back to what came back.
        const at = feed.indexOf(step.ids[0] ?? null);
        if (at >= 0) {
          selection.focus(feed.idAt(at));
          await tick();
          view.reveal(at);
        }
      } else {
        toasts.error(t("picker.toast.undoExpired"));
      }
    } catch (e) {
      toasts.error(errorMessage(e));
    }
  }

  // ── capture ──

  async resume(): Promise<void> {
    try {
      this.capture = await captureResume();
    } catch (e) {
      toasts.error(errorMessage(e));
    }
  }
}

export const shelf = new Shelf();
