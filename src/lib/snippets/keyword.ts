// A snippet's keyword: what may be one and why not (SPEC §3.10). The rule is the same as `usable`
// in `src-tauri/src/expand/engine.rs`: 2–32 characters, no spaces, a sign first — so an ordinary
// word never turns into a snippet. Pure — node-tested (tests/snippetKeyword).

export const KEYWORD_MIN = 2;
export const KEYWORD_MAX = 32;

export interface KeywordOwner {
  id: number;
  name: string;
  keyword: string | null;
}

export type KeywordIssue =
  | { kind: "space" }
  | { kind: "sign" }
  | { kind: "short" }
  | { kind: "long" }
  /** Another snippet has it. */
  | { kind: "taken"; name: string }
  /** One of the two begins with the other: the shorter one would always fire first. */
  | { kind: "clash"; keyword: string; name: string };

/** Why `raw` can't be the keyword of snippet `id`; `null` = fine (an empty one means "none"). */
export function keywordIssue(raw: string, id: number | null, others: readonly KeywordOwner[]): KeywordIssue | null {
  const k = raw.trim();
  if (!k) return null;
  if (/[\s\p{Cc}]/u.test(k)) return { kind: "space" };
  if (/^[\p{L}\p{N}]/u.test(k)) return { kind: "sign" };
  const n = [...k].length;
  if (n < KEYWORD_MIN) return { kind: "short" };
  if (n > KEYWORD_MAX) return { kind: "long" };
  const mine = k.toLowerCase();
  for (const o of others) {
    if (o.id === id || !o.keyword) continue;
    const theirs = o.keyword.toLowerCase();
    if (theirs === mine) return { kind: "taken", name: o.name };
    if (theirs.startsWith(mine) || mine.startsWith(theirs)) return { kind: "clash", keyword: o.keyword, name: o.name };
  }
  return null;
}
