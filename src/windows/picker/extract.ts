// What can be taken out of a longer text (SPEC §3.7 "Take from the text ▸"): links, e-mails,
// phones, codes and numbers — and links without their tracking tail. Pure — node-tested
// (tests/pickerExtract).

export type PartKind = "link" | "email" | "phone" | "code";
export interface TextPart {
  kind: PartKind;
  text: string;
}

/** Only the start of a huge text is read: the menu opens at once whatever was copied. */
const SCAN_CHARS = 200_000;
/** Rows of one kind; the rest is reachable through the text itself. */
const PER_KIND = 12;

const URL_RE = /\b(?:https?:\/\/|www\.)[^\s<>"«»“”`]+/giu;
/** "github.com/acme/app": a link without the scheme, recognised by a common zone and a path. */
const BARE_RE = /(?<![\p{L}\p{N}@./-])(?:[\p{L}\p{N}-]{1,63}\.){1,5}(?:com|org|net|io|dev|app|ai|me|co|info|ru|рф|su|by|kz|ua|uk|de|eu)\/[^\s<>"«»“”`]+/giu;
const EMAIL_RE = /(?<![\p{L}\p{N}._%+-])[\p{L}\p{N}._%+-]{1,64}@(?:[\p{L}\p{N}-]{1,63}\.){1,5}\p{L}{2,24}(?![\p{L}\p{N}])/giu;
const CARD_RE = /(?<![\p{L}\p{N}.-])\d{4}([ -])\d{4}\1\d{4}\1\d{4}(?![\p{L}\p{N}])/gu;
const PHONE_RE = /(?<![\p{L}\p{N}.+-])(?:\+|\()?\d[\d \u00a0().‑–-]{5,22}\d(?![\p{L}\p{N}])/gu;
const CODE_RE = /(?<![\p{L}\p{N}])[\p{L}\p{N}]+(?:-[\p{L}\p{N}]+)*(?![\p{L}\p{N}])/gu;

/** A sentence's punctuation after a link is not part of it; a closing bracket is, when its pair
 *  is inside ("…/Rust_(language)"). */
function trimUrl(url: string): string {
  let s = url;
  for (;;) {
    const last = s[s.length - 1];
    if (last === undefined) return s;
    if (".,;:!?…'*".includes(last)) {
      s = s.slice(0, -1);
      continue;
    }
    const open = last === ")" ? "(" : last === "]" ? "[" : last === "}" ? "{" : null;
    if (open && s.split(last).length > s.split(open).length) {
      s = s.slice(0, -1);
      continue;
    }
    return s;
  }
}

function isPhone(s: string): boolean {
  const digits = s.replace(/\D/g, "");
  if (s.startsWith("+")) return digits.length >= 8 && digits.length <= 15;
  // Without a plus: a Russian number (8 or 7 first), or one with its area code in brackets.
  if (digits.length === 11) return /^[78][3489]/.test(digits);
  return digits.length === 10 && /^\(\d{3,5}\)/.test(s);
}

/** An order number, a one-time code, a card, an article: at least four digits; not a year, not a
 *  date, not the time. */
function isCode(s: string): boolean {
  const digits = s.replace(/\D/g, "").length;
  if (digits < 4 || s.length > 64) return false;
  if (/^(?:\d{1,2}-)?(?:19|20)\d{2}$/.test(s)) return false;
  return !/^\d{1,4}-\d{1,2}(?:-\d{1,4})?$/.test(s) && !/^(?:19|20)\d{2}-(?:19|20)\d{2}$/.test(s);
}

/** Everything useful inside `text`, in the order links · e-mails · phones · codes, no repeats.
 *  A text that is nothing but one such part gives none: the record itself is that part. */
export function extractParts(text: string): TextPart[] {
  let rest = text.slice(0, SCAN_CHARS);
  const whole = text.trim();
  const found: Record<PartKind, string[]> = { link: [], email: [], phone: [], code: [] };

  /** `pick` = the part at the start of a match, or null when it is something else. */
  const take = (kind: PartKind, re: RegExp, pick: (m: string) => string | null) => {
    const list = found[kind];
    rest = rest.replace(re, (m: string) => {
      const part = pick(m);
      if (part === null) return m;
      if (part !== whole && list.length < PER_KIND && !list.includes(part)) list.push(part);
      // What is taken is not looked at again (digits of a link are not a code).
      return "\n" + m.slice(part.length);
    });
  };

  take("link", URL_RE, (m) => (trimUrl(m).length > 8 ? trimUrl(m) : null));
  take("link", BARE_RE, trimUrl);
  take("email", EMAIL_RE, (m) => m);
  take("code", CARD_RE, (m) => m);
  take("phone", PHONE_RE, (m) => (isPhone(m) ? m : null));
  // Dates and amounts with dots, colons and slashes never read as codes.
  rest = rest.replace(/\d+(?:[.,:/]\d+)+/g, "\n");
  take("code", CODE_RE, (m) => (isCode(m) ? m : null));

  return (["link", "email", "phone", "code"] as const).flatMap((kind) => found[kind].map((part) => ({ kind, text: part })));
}

// ── tracking tails ───────────────────────────────────────────────────────────

/** Parameters that only tell a site where you came from; the page opens the same without them. */
const TRACKERS =
  /^(?:utm_\w+|fbclid|gclid|gclsrc|dclid|gbraid|wbraid|msclkid|yclid|ysclid|ymclid|twclid|ttclid|li_fat_id|igshid|igsh|mc_cid|mc_eid|mkt_tok|_hsenc|_hsmi|hsctatracking|vero_id|oly_anon_id|oly_enc_id|_openstat|srsltid|ref_src|ref_url|rb_clickid|_ga|_gl|epik|wickedid)$/i;

/** Share marks of particular sites: the names are too common to drop everywhere. */
const SITE_TRACKERS: readonly [RegExp, RegExp][] = [
  [/^(?:[\w-]+\.)?(?:youtube\.com|youtu\.be)$/i, /^(?:si|feature|pp)$/i],
  [/^(?:[\w-]+\.)?spotify\.com$/i, /^(?:si|context)$/i],
  [/^(?:[\w-]+\.)?(?:x|twitter)\.com$/i, /^(?:s|t)$/i],
];

/** Drops the trackers of one link; everything else stays exactly as written. */
function cleanUrl(url: string): string {
  const q = url.indexOf("?");
  if (q < 0) return url;
  const hash = url.indexOf("#");
  if (hash >= 0 && hash < q) return url;
  const end = hash < 0 ? url.length : hash;
  const host = url.replace(/^https?:\/\//i, "").split(/[/?#:]/, 1)[0];
  const site = SITE_TRACKERS.find(([h]) => h.test(host))?.[1];
  const params = url.slice(q + 1, end).split("&");
  const kept = params.filter((p) => {
    const name = p.split("=", 1)[0];
    return !TRACKERS.test(name) && !site?.test(name);
  });
  if (kept.length === params.length) return url;
  const query = kept.join("&");
  return url.slice(0, q) + (query ? `?${query}` : "") + url.slice(end);
}

/** `text` with every link in it cleaned. */
export function cleanLinks(text: string): string {
  return text.replace(URL_RE, (m) => {
    const url = trimUrl(m);
    return cleanUrl(url) + m.slice(url.length);
  });
}
