// Search string → feed query (SPEC §3.4). The backend receives free text WITHOUT tokens
// (ARCHITECTURE §9.3): this module parses the filter tokens
//   app:<app> · type:<kind>[,<kind>] (`type:shot` = `type:screenshot`) · in:<folder> · is:fav · is:frequent ·
//   is:snippet ·
//   date:today|yesterday|week|month · -word / -"phrase" (exclude) · "quoted phrase"
// into `FeedQuery.filter` / `exclude`, and powers the chips and the `:` autocomplete of the
// search field. Unknown keys and unknown values stay plain text (`https://x` is a word, not
// a token). Keys and values accept Russian aliases (`тип:ссылки`, `дата:вчера`), so a filter can
// be typed without switching the keyboard layout. A lone `:` lists the keys.
// Pure — node-tested (tests/pickerQuery).
import type { Filter, Kind } from "$lib/ipc/types";
import { startOfDay } from "./format";

export type TokenKey = "app" | "type" | "in" | "is" | "date";
export const TOKEN_KEYS: readonly TokenKey[] = ["app", "type", "in", "is", "date"];

/** Russian names of the keys (typed ones; the canonical key is Latin). */
const KEY_ALIASES: Record<string, TokenKey> = {
  приложение: "app", прил: "app",
  тип: "type",
  папка: "in",
  только: "is",
  дата: "date",
};

/** `key:` at the start of a word → its canonical key: any Latin word (unknown ones stay text), or
 *  a known Russian name. */
function keyAt(s: string): { key: string; length: number } | null {
  const m = /^([A-Za-z]+|[А-Яа-яЁё]+):/.exec(s);
  if (!m) return null;
  const typed = m[1].toLowerCase();
  const key = /^[a-z]/.test(typed) ? typed : KEY_ALIASES[typed];
  return key ? { key, length: m[0].length } : null;
}

export type DateRange = "today" | "yesterday" | "week" | "month";
export type IsFlag = "fav" | "frequent" | "snippet";

export interface QueryToken {
  key: TokenKey;
  /** Canonical value: kind(s) joined by ",", `fav`/`frequent`/`snippet`, a date range, or the
   *  app/folder text as typed. */
  value: string;
  /** The token as typed (what a chip shows and serializes back to). */
  raw: string;
}

export interface QueryContext {
  apps: readonly { id: number; exe: string; name: string }[];
  folders: readonly { id: number; name: string }[];
  /** Unix ms — the clock `date:` is relative to. */
  now: number;
}

export interface ParsedQuery {
  /** Free text without tokens: terms joined by one space, phrases kept in quotes (the store
   *  ANDs the terms). */
  text: string;
  exclude: string[];
  filter: Filter;
  tokens: QueryToken[];
  /** `is:snippet` — list snippets instead of clips. */
  snippets: boolean;
  /** A token resolved to nothing (unknown app or folder): the result is known to be empty. */
  impossible: boolean;
}

// ── aliases ──────────────────────────────────────────────────────────────────

const KIND_ALIASES: Record<string, Kind> = {
  text: "text", texts: "text", текст: "text", тексты: "text",
  link: "link", links: "link", url: "link", ссылка: "link", ссылки: "link",
  code: "code", код: "code",
  color: "color", colors: "color", colour: "color", цвет: "color", цвета: "color",
  contact: "contact", contacts: "contact", контакт: "contact", контакты: "contact",
  image: "image", images: "image", img: "image", picture: "image", картинка: "image", картинки: "image", изображение: "image",
  file: "file", files: "file", файл: "file", файлы: "file",
  // SPEC §3.4 / §9.6: `shot` is the short synonym. `type:image` stays copied pictures only —
  // a token filters one kind; the Images pill is the one that shows both.
  screenshot: "screenshot", screenshots: "screenshot", shot: "screenshot", shots: "screenshot",
  скриншот: "screenshot", скриншоты: "screenshot", снимок: "screenshot", снимки: "screenshot",
};

const IS_ALIASES: Record<string, IsFlag> = {
  fav: "fav", favs: "fav", favorite: "fav", favorites: "fav", favourite: "fav", избранное: "fav",
  frequent: "frequent", often: "frequent", частое: "frequent", частые: "frequent", часто: "frequent",
  snippet: "snippet", snippets: "snippet", сниппет: "snippet", сниппеты: "snippet",
};

const DATE_ALIASES: Record<string, DateRange> = {
  today: "today", сегодня: "today",
  yesterday: "yesterday", вчера: "yesterday",
  week: "week", неделя: "week",
  month: "month", месяц: "month",
};

/** Canonical values offered by the autocomplete, per key (app/in come from the context). */
export const KIND_VALUES: readonly Kind[] = ["text", "link", "code", "color", "contact", "image", "screenshot", "file"];
export const IS_VALUES: readonly IsFlag[] = ["fav", "frequent", "snippet"];
export const DATE_VALUES: readonly DateRange[] = ["today", "yesterday", "week", "month"];

// ── scanner ──────────────────────────────────────────────────────────────────

interface Word {
  raw: string;
  neg: boolean;
  /** Lower-cased key before ":" (any Latin word), or null. */
  key: string | null;
  value: string;
  quoted: boolean;
  /** Input continues with whitespace after this word (the word is finished). */
  closed: boolean;
}

const isSpace = (c: string) => /\s/.test(c);

function scan(input: string): Word[] {
  const s = input;
  const out: Word[] = [];
  let i = 0;
  while (i < s.length) {
    while (i < s.length && isSpace(s[i])) i++;
    if (i >= s.length) break;
    const start = i;
    let neg = false;
    if (s[i] === "-" && i + 1 < s.length && !isSpace(s[i + 1])) {
      neg = true;
      i++;
    }
    let key: string | null = null;
    const k = keyAt(s.slice(i));
    if (k) {
      key = k.key;
      i += k.length;
    }
    let value = "";
    let quoted = false;
    if (s[i] === '"') {
      quoted = true;
      const close = s.indexOf('"', i + 1);
      value = s.slice(i + 1, close < 0 ? s.length : close);
      i = close < 0 ? s.length : close + 1;
    }
    while (i < s.length && !isSpace(s[i])) value += s[i++];
    out.push({ raw: s.slice(start, i), neg, key, value, quoted, closed: i < s.length });
  }
  return out;
}

// ── resolution ───────────────────────────────────────────────────────────────

const lower = (s: string) => s.toLocaleLowerCase();
const exeBase = (exe: string) => lower(exe.split(/[\\/]/).pop() ?? exe).replace(/\.exe$/, "");

/** Apps matching an `app:` value: exact exe basename / name first, else substring. */
export function resolveApps(value: string, apps: QueryContext["apps"]): number[] {
  const v = lower(value.trim());
  if (!v) return [];
  const exact = apps.filter((a) => exeBase(a.exe) === v || lower(a.name) === v);
  const hits = exact.length ? exact : apps.filter((a) => exeBase(a.exe).includes(v) || lower(a.name).includes(v));
  return [...new Set(hits.map((a) => a.id))].sort((a, b) => a - b);
}

/** Folder matching an `in:` value: exact name (case-insensitive), else the first prefix match. */
export function resolveFolder(value: string, folders: QueryContext["folders"]): number | null {
  const v = lower(value.trim());
  if (!v) return null;
  const exact = folders.find((f) => lower(f.name) === v);
  return (exact ?? folders.find((f) => lower(f.name).startsWith(v)))?.id ?? null;
}

function kindsOf(value: string): Kind[] | null {
  const parts = value.split(/[,|]/).map((p) => lower(p.trim())).filter(Boolean);
  if (parts.length === 0) return null;
  const kinds = parts.map((p) => KIND_ALIASES[p]);
  return kinds.every(Boolean) ? [...new Set(kinds)] : null;
}

/** `[since, until]` (Unix ms, inclusive) of a date range in local time. Whole days: "a week ago"
 *  said on Thursday afternoon includes last Thursday morning. */
export function dateBounds(range: DateRange, now: number): { since: number; until?: number } {
  switch (range) {
    case "today":
      return { since: startOfDay(now) };
    case "yesterday":
      return { since: startOfDay(now, 1), until: startOfDay(now) - 1 };
    case "week":
      return { since: startOfDay(now, 7) };
    case "month":
      return { since: startOfDay(now, 30) };
  }
}

type Interpreted =
  | { type: "token"; token: QueryToken; apply: (f: Filter, state: { snippets: boolean; impossible: boolean }) => void }
  | { type: "text"; term: string }
  | { type: "exclude"; term: string }
  | { type: "pending" };

/** A word that starts like a filter token (`app:`, `type:li`) — while it is still being typed
 *  it is neither a filter nor text. */
function looksLikeToken(w: Word): boolean {
  return !w.neg && w.key !== null && (TOKEN_KEYS as readonly string[]).includes(w.key);
}

function interpret(w: Word, ctx: QueryContext): Interpreted {
  if (w.neg) return { type: "exclude", term: w.key !== null ? w.raw.slice(1) : w.value };
  if (w.raw === ":" && !w.closed) return { type: "pending" }; // the list of filters is open
  if (!looksLikeToken(w)) {
    // A quoted phrase stays quoted: the store splits the text into AND-ed terms and keeps
    // `"…"` together (ARCHITECTURE §4.4).
    const term = w.key !== null ? w.raw : w.quoted ? `"${w.value}"` : w.value;
    return { type: "text", term: w.quoted && !w.value.trim() ? "" : term };
  }
  const key = w.key as TokenKey;
  const value = w.value.trim();
  const token = (canonical: string): QueryToken => ({ key, value: canonical, raw: w.raw });
  switch (key) {
    case "app":
      if (!value) break;
      return {
        type: "token",
        token: token(value),
        apply: (f, st) => {
          const ids = resolveApps(value, ctx.apps);
          if (ids.length === 0) st.impossible = true;
          f.appIds = [...new Set([...(f.appIds ?? []), ...ids])].sort((a, b) => a - b);
        },
      };
    case "type": {
      const kinds = kindsOf(value);
      if (!kinds) break;
      return {
        type: "token",
        token: token(kinds.join(",")),
        apply: (f) => {
          f.kinds = [...new Set([...(f.kinds ?? []), ...kinds])];
        },
      };
    }
    case "in":
      if (!value) break;
      return {
        type: "token",
        token: token(value),
        apply: (f, st) => {
          const id = resolveFolder(value, ctx.folders);
          if (id === null) st.impossible = true;
          else f.folderId = id;
        },
      };
    case "is": {
      const flag = IS_ALIASES[lower(value)];
      if (!flag) break;
      return {
        type: "token",
        token: token(flag),
        apply: (f, st) => {
          if (flag === "fav") f.favorites = true;
          else if (flag === "frequent") f.frequent = true;
          else st.snippets = true;
        },
      };
    }
    case "date": {
      const range = DATE_ALIASES[lower(value)];
      if (!range) break;
      return {
        type: "token",
        token: token(range),
        apply: (f) => {
          const b = dateBounds(range, ctx.now);
          f.since = b.since;
          if (b.until !== undefined) f.until = b.until;
          else delete f.until;
        },
      };
    }
  }
  // Known key, unusable value: still being typed → pending; finished → plain text.
  return w.closed ? { type: "text", term: w.raw } : { type: "pending" };
}

// ── public API ───────────────────────────────────────────────────────────────

/** Parse a search string. The last, unfinished word (no trailing space) that only *looks*
 *  like a token (`type:li`) is ignored instead of being searched as text. */
export function parseQuery(input: string, ctx: QueryContext): ParsedQuery {
  const filter: Filter = {};
  const state = { snippets: false, impossible: false };
  const text: string[] = [];
  const exclude: string[] = [];
  const tokens: QueryToken[] = [];
  for (const w of scan(input)) {
    const r = interpret(w, ctx);
    if (r.type === "token") {
      tokens.push(r.token);
      r.apply(filter, state);
    } else if (r.type === "text") {
      if (r.term) text.push(r.term);
    } else if (r.type === "exclude") {
      if (r.term) exclude.push(r.term);
    }
  }
  return { text: text.join(" "), exclude, filter, tokens, snippets: state.snippets, impossible: state.impossible };
}

/** Combine the active pill's filter with the tokens' filter; `null` = no record can match
 *  (e.g. pill "Links" + `type:image`), so the shelf shows "Nothing found" without a call. */
export function mergeFilters(pill: Filter, tokens: Filter): Filter | null {
  const out: Filter = { ...pill, ...tokens };
  if (pill.kinds && tokens.kinds) {
    const kinds = pill.kinds.filter((k) => tokens.kinds!.includes(k));
    if (kinds.length === 0) return null;
    out.kinds = kinds;
  }
  if (pill.folderId !== undefined && tokens.folderId !== undefined && pill.folderId !== tokens.folderId) return null;
  if (pill.favorites || tokens.favorites) out.favorites = true;
  if (pill.frequent || tokens.frequent) out.frequent = true;
  return out;
}

/** Serialize a token back to text (`in:"My folder"`). */
export function serializeToken(key: TokenKey, value: string): string {
  const v = value.replace(/"/g, "").trim();
  return /\s/.test(v) || v === "" ? `${key}:"${v}"` : `${key}:${v}`;
}

/** Split the text being typed into finished, valid tokens (they become chips) and the rest
 *  (stays in the input). Only words followed by whitespace are chipped, so a token is never
 *  taken away while the user is still typing it. */
export function extractChips(draft: string, ctx: QueryContext): { chips: string[]; rest: string } {
  const chips: string[] = [];
  const rest: string[] = [];
  for (const w of scan(draft)) {
    const r = interpret(w, ctx);
    if (r.type === "token" && w.closed) chips.push(w.raw);
    else rest.push(w.raw);
  }
  const trailing = draft.length > 0 && isSpace(draft[draft.length - 1]) && rest.length > 0 ? " " : "";
  return { chips, rest: rest.join(" ") + trailing };
}

/** Parse one chip (always a valid token by construction). */
export function chipToken(raw: string, ctx: QueryContext): QueryToken | null {
  return parseQuery(raw, ctx).tokens[0] ?? null;
}

export interface Suggestion {
  key: TokenKey;
  /** Canonical value (kind, flag, range) or the app/folder text to insert. */
  value: string;
  /** Text that replaces the word being typed (+ a trailing space by the caller). */
  insert: string;
  /** Display label for app/folder suggestions (others are localized by the UI). */
  label?: string;
  /** App icon URL (app suggestions). */
  icon?: string | null;
  /** The typed value is a prefix of this suggestion (safe to complete on Space). */
  prefix?: boolean;
}

export interface SuggestContext extends QueryContext {
  apps: readonly { id: number; exe: string; name: string; iconUrl?: string | null }[];
}

/** Autocomplete for the word being typed once it reads `key:` (SPEC §3.4): apps, kinds,
 *  folders, flags, dates — filtered by the typed value (prefix matches first), ≤ 8. */
export function suggest(word: string, ctx: SuggestContext, limit = 8): Suggestion[] {
  const k = keyAt(word);
  if (!k) return [];
  const key = k.key as TokenKey;
  if (!(TOKEN_KEYS as readonly string[]).includes(key)) return [];
  const typed = lower(word.slice(k.length).replace(/"/g, "").trim());
  const rank = (labels: string[]) => {
    const ls = labels.map(lower);
    if (!typed) return 1;
    if (ls.some((l) => l.startsWith(typed))) return 0;
    if (ls.some((l) => l.includes(typed))) return 1;
    return -1;
  };
  const items: { s: Suggestion; r: number }[] = [];
  const push = (s: Suggestion, labels: string[]) => {
    const r = rank(labels);
    if (r >= 0) items.push({ s, r });
  };
  switch (key) {
    case "app":
      for (const a of ctx.apps) {
        const value = exeBase(a.exe) || lower(a.name);
        push({ key, value, insert: serializeToken(key, value), label: a.name, icon: a.iconUrl ?? null }, [a.name, value]);
      }
      break;
    case "type":
      for (const k of KIND_VALUES) {
        const aliases = Object.keys(KIND_ALIASES).filter((a) => KIND_ALIASES[a] === k);
        push({ key, value: k, insert: serializeToken(key, k) }, aliases);
      }
      break;
    case "in":
      for (const f of ctx.folders) push({ key, value: f.name, insert: serializeToken(key, f.name), label: f.name }, [f.name]);
      break;
    case "is":
      for (const v of IS_VALUES) {
        const aliases = Object.keys(IS_ALIASES).filter((a) => IS_ALIASES[a] === v);
        push({ key, value: v, insert: serializeToken(key, v) }, aliases);
      }
      break;
    case "date":
      for (const v of DATE_VALUES) {
        const aliases = Object.keys(DATE_ALIASES).filter((a) => DATE_ALIASES[a] === v);
        push({ key, value: v, insert: serializeToken(key, v) }, aliases);
      }
      break;
  }
  return items
    .map((x, i) => ({ ...x, i }))
    .sort((a, b) => a.r - b.r || a.i - b.i)
    .slice(0, limit)
    .map((x) => (typed && x.r === 0 ? { ...x.s, prefix: true } : x.s));
}

/** Cyrillic spelling of a Latin app name ("телеграм" → "telegram"), letter by letter. */
const CYRILLIC: Record<string, string> = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ё: "e", ж: "zh", з: "z", и: "i", й: "y", к: "k", л: "l", м: "m", н: "n", о: "o", п: "p",
  р: "r", с: "s", т: "t", у: "u", ф: "f", х: "h", ц: "ts", ч: "ch", ш: "sh", щ: "sch", ъ: "", ы: "y", ь: "", э: "e", ю: "yu", я: "ya",
};

/**
 * A plain word that happens to name a filter — "telegram", "вчера", "ссылки", a folder's name: the
 * search offers that filter (Tab), which is how people learn that filters exist. From four letters
 * on, a prefix is enough; shorter words must match whole. `null` = an ordinary word.
 */
export function filterForWord(word: string, ctx: SuggestContext): Suggestion | null {
  const w = lower(word.trim());
  if (w.length < 2 || /[:"]/.test(w) || w.startsWith("-")) return null;
  const hit = (label: string) => {
    const l = lower(label);
    return l === w || (w.length >= 4 && l.startsWith(w));
  };
  const latin = [...w].map((c) => CYRILLIC[c] ?? c).join("");
  const folder = ctx.folders.find((f) => hit(f.name));
  if (folder) return { key: "in", value: folder.name, insert: serializeToken("in", folder.name), label: folder.name };
  const app = ctx.apps.find((a) => {
    const names = [a.name, exeBase(a.exe), ...a.name.split(/\s+/)];
    return names.some((n) => hit(n) || (latin !== w && w.length >= 4 && lower(n).startsWith(latin)));
  });
  if (app) {
    const value = exeBase(app.exe) || lower(app.name);
    return { key: "app", value, insert: serializeToken("app", value), label: app.name, icon: app.iconUrl ?? null };
  }
  const lookups: [TokenKey, Record<string, string>][] = [["date", DATE_ALIASES], ["is", IS_ALIASES], ["type", KIND_ALIASES]];
  for (const [key, aliases] of lookups) {
    const alias = Object.keys(aliases).find(hit);
    if (alias) return { key, value: aliases[alias], insert: serializeToken(key, aliases[alias]) };
  }
  return null;
}

/** Space after an unfinished token (`type:te `): the first suggestion when the typed value
 *  is a prefix of it — the token completes instead of turning into search text. */
export function completeToken(word: string, ctx: SuggestContext): string | null {
  if (parseQuery(word, ctx).tokens.length) return null;
  const first = suggest(word, ctx, 1)[0];
  return first?.prefix ? first.insert : null;
}

/** The word under the caret (from the previous whitespace to the caret) and where it starts. */
export function wordAt(text: string, caret: number): { word: string; start: number } {
  let start = caret;
  while (start > 0 && !isSpace(text[start - 1])) start--;
  return { word: text.slice(start, caret), start };
}
