//! Reads: the feed (filters §9.3, order §4.3, opaque keyset cursor, search), pill
//! counters, Quick Look detail, source apps, storage stats.
//!
//! Search: free text is split into terms (whitespace; `"…"` keeps a phrase); every term
//! must match (AND). Terms of ≥ 3 characters go to the trigram FTS index (`clips_fts MATCH`,
//! each term a quoted FTS5 string with `"` doubled — fts5.html §3.1); shorter terms can't
//! use a trigram index (fts5.html §4.3.5) and fall back to a Unicode case-insensitive
//! substring test on `preview`/`title` (`liq_icontains`). Exclusions work the same way.
//! The order is the feed's, with one exception: records whose own name (F2) has every word
//! come first — they were named to be found (§4.3).

use super::write::{parse_meta, FilesBlob};
use super::{db_err, placeholders, Store};
use crate::content::{content_hash, FILES_MAX};
use crate::model::{
    AppInfo, Clip, ClipDetail, ClipFile, Counts, FeedQuery, Filter, Format, Kind, OcrState, Page, PerKind, StorageStats,
};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, OptionalExtension};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub(crate) const PAGE_DEFAULT: i64 = 40;
pub(crate) const PAGE_MAX: i64 = 200;
/// At most this many search / exclusion terms are used.
const TERMS_MAX: usize = 32;
/// A term is cut to this many characters: a whole document pasted into the search box would
/// otherwise become an FTS phrase of millions of trigrams, holding the store lock (and
/// with it capture and paste) for seconds. The cut term still matches every record that
/// contains the full one.
const TERM_MAX_CHARS: usize = 256;
/// Trigram tokenizer: shorter substrings never match (fts5.html §4.3.5).
const TRIGRAM_MIN_CHARS: usize = 3;
/// Total time `clip_detail` spends checking file paths.
const STAT_BUDGET: Duration = Duration::from_secs(2);

/// Columns of a feed row (no full text — it can be 2 MB). Indexes used by [`row_to_clip`].
/// The last one (W6-A) is `shot_docs.updated_at` — the picture version of an edited record,
/// so its `?v=` changes with every edit (a primary-key lookup per row).
pub(crate) const CLIP_COLS: &str = "c.id, c.kind, c.title, c.preview, c.app_id, c.created_at, c.copied_at, \
     c.copy_count, c.used_at, c.use_count, c.favorite, c.folder_id, c.size, c.width, c.height, \
     c.char_count, c.file_count, c.meta, c.ocr_state, \
     c.fav_order, c.folder_order, \
     (SELECT group_concat(f.format) FROM clip_formats f WHERE f.clip_id = c.id), \
     (SELECT s.updated_at FROM shot_docs s WHERE s.clip_id = c.id)";
const CLIP_COLS_N: usize = 23;

/// `filter.frequent`: a record copied and pasted at least this many times altogether … The number
/// is repeated in `idx_clips_frequent` (schema.rs): the planner matches the literal.
const FREQUENT: &str = "c.copy_count + c.use_count >= 3";
/// … and touched (copied or pasted) in the last 30 days: what one used a lot in the spring is
/// not what one uses now.
const FREQUENT_WINDOW_MS: i64 = 30 * 86_400_000;
/// When a record was last copied or pasted (also retention's age, lifecycle.rs).
const LAST_TOUCH: &str = "max(c.copied_at, coalesce(c.used_at, 0))";

/// Places in the manual orders: Favorites and the record's folder.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Places {
    fav: Option<f64>,
    folder: Option<f64>,
}

/// `Clip.formats` in canonical order from the stored `clip_formats` rows.
pub(crate) fn formats_for<'a>(kind: Kind, present: impl IntoIterator<Item = &'a str>) -> Vec<Format> {
    let present: Vec<&str> = present.into_iter().collect();
    let has = |f: &str| present.contains(&f);
    match kind {
        Kind::Image | Kind::Screenshot => if has("png") { vec![Format::Png] } else { Vec::new() },
        Kind::File => vec![Format::Files, Format::Text],
        _ => {
            let mut v = vec![Format::Text];
            for (name, f) in [("html", Format::Html), ("rtf", Format::Rtf), ("png", Format::Png)] {
                if has(name) {
                    v.push(f);
                }
            }
            v
        }
    }
}

pub(crate) fn thumb_url(id: i64, created_at: i64) -> String {
    format!("http://liq.localhost/thumb/{id}?v={created_at}")
}

pub(crate) fn media_url(id: i64, created_at: i64) -> String {
    format!("http://liq.localhost/media/{id}?v={created_at}")
}

/// `?v=` from the exe path: a recreated database restarts app ids, and the webview must
/// not show a cached icon of another app.
pub(crate) fn icon_url(app_id: i64, exe: &str) -> String {
    let v = &content_hash(Kind::Text, exe.as_bytes())[..8];
    format!("http://liq.localhost/icon/{app_id}?v={v}")
}

/// Map a [`CLIP_COLS`] row (starting at column 0) → the record and its manual places.
pub(crate) fn row_to_clip(r: &rusqlite::Row<'_>) -> rusqlite::Result<(Clip, Places)> {
    let id: i64 = r.get(0)?;
    let kind = Kind::parse(&r.get::<_, String>(1)?).unwrap_or(Kind::Text);
    let created_at: i64 = r.get(5)?;
    let formats: Option<String> = r.get(21)?;
    // `?v=` of the picture URLs: the last edit when there is one (W6-A), else the creation.
    let version: i64 = r.get::<_, Option<i64>>(22)?.unwrap_or(created_at);
    let clip = Clip {
        id,
        kind,
        title: r.get(2)?,
        preview: r.get(3)?,
        app_id: r.get(4)?,
        created_at,
        copied_at: r.get(6)?,
        copy_count: r.get(7)?,
        used_at: r.get(8)?,
        use_count: r.get(9)?,
        favorite: r.get::<_, i64>(10)? != 0,
        folder_id: r.get(11)?,
        size: r.get(12)?,
        width: r.get(13)?,
        height: r.get(14)?,
        char_count: r.get(15)?,
        file_count: r.get(16)?,
        thumb_url: kind.is_image().then(|| thumb_url(id, version)),
        formats: formats_for(kind, formats.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty())),
        meta: parse_meta(r.get::<_, Option<String>>(17)?.as_deref()),
        ocr: match r.get::<_, i64>(18)? {
            1 => OcrState::Pending,
            2 => OcrState::Done,
            3 => OcrState::Error,
            _ => OcrState::None,
        },
    };
    Ok((clip, Places { fav: r.get(19)?, folder: r.get(20)? }))
}

/// One live record (`not_found` for missing / soft-deleted ids).
pub(crate) fn clip_by_id(conn: &Connection, id: i64) -> Result<Clip, String> {
    conn.query_row(&format!("SELECT {CLIP_COLS} FROM clips c WHERE c.id = ?1 AND c.deleted_at IS NULL"), [id], row_to_clip)
        .optional()
        .map_err(db_err)?
        .map(|(c, _)| c)
        .ok_or_else(|| format!("not_found: clip {id}"))
}

/// Feed order (§4.3) — decided by the filter, not by the caller: the history is by time, what the
/// user arranged keeps the user's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    /// `copied_at DESC, id DESC`
    Recent,
    /// `favorite DESC, copied_at DESC, id DESC` (`settings.picker.favoritesFirst`)
    FavFirst,
    /// Favorites: `fav_order ASC, id ASC`
    Manual,
    /// A folder: `folder_order ASC, id ASC`
    Folder,
    /// `filter.frequent`: `copy_count + use_count DESC, copied_at DESC, id DESC`
    Frequent,
}

impl Order {
    fn of(f: &Filter, favorites_first: bool) -> Order {
        if f.frequent == Some(true) {
            Order::Frequent
        } else if f.favorites == Some(true) {
            Order::Manual
        } else if f.folder_id.is_some() {
            Order::Folder
        } else if favorites_first {
            Order::FavFirst
        } else {
            Order::Recent
        }
    }
}

/// Keyset position after the last row of a page; opaque (base64url) on the wire. `named`: still
/// among the records found by their own name (the first part of a search, [`Part`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cursor {
    Recent { named: bool, copied_at: i64, id: i64 },
    FavFirst { named: bool, favorite: i64, copied_at: i64, id: i64 },
    Manual { fav_order: f64, id: i64 },
    Folder { folder_order: f64, id: i64 },
    Frequent { uses: i64, copied_at: i64, id: i64 },
}

/// A search by time answers in two parts: records whose own name has every word, then the rest.
/// Separate statements, so that each keeps its index and stops at a full page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Whole,
    Named,
    Rest,
}

impl Cursor {
    fn after(order: Order, part: Part, c: &Clip, at: Places) -> Cursor {
        let named = part == Part::Named;
        match order {
            Order::Recent => Cursor::Recent { named, copied_at: c.copied_at, id: c.id },
            Order::FavFirst => {
                Cursor::FavFirst { named, favorite: i64::from(c.favorite), copied_at: c.copied_at, id: c.id }
            }
            Order::Manual => Cursor::Manual { fav_order: at.fav.unwrap_or(0.0), id: c.id },
            Order::Folder => Cursor::Folder { folder_order: at.folder.unwrap_or(0.0), id: c.id },
            Order::Frequent => Cursor::Frequent { uses: c.copy_count + c.use_count, copied_at: c.copied_at, id: c.id },
        }
    }

    fn named(&self) -> bool {
        matches!(self, Cursor::Recent { named: true, .. } | Cursor::FavFirst { named: true, .. })
    }

    pub(crate) fn encode(&self) -> String {
        let raw = match self {
            Cursor::Recent { named: false, copied_at, id } => format!("r1:{copied_at}:{id}"),
            Cursor::Recent { named: true, copied_at, id } => format!("rn1:{copied_at}:{id}"),
            Cursor::FavFirst { named: false, favorite, copied_at, id } => format!("f1:{favorite}:{copied_at}:{id}"),
            Cursor::FavFirst { named: true, favorite, copied_at, id } => format!("fn1:{favorite}:{copied_at}:{id}"),
            Cursor::Manual { fav_order, id } => format!("m1:{}:{id}", fav_order.to_bits()),
            Cursor::Folder { folder_order, id } => format!("d1:{}:{id}", folder_order.to_bits()),
            Cursor::Frequent { uses, copied_at, id } => format!("u1:{uses}:{copied_at}:{id}"),
        };
        URL_SAFE_NO_PAD.encode(raw)
    }

    /// `invalid: cursor` for garbage or for a cursor of another order (e.g. the
    /// favorites-first setting changed between pages — the feed must restart).
    pub(crate) fn decode(s: &str, order: Order) -> Result<Cursor, String> {
        let bad = || "invalid: cursor".to_string();
        let raw = URL_SAFE_NO_PAD.decode(s.trim()).map_err(|_| bad())?;
        let raw = String::from_utf8(raw).map_err(|_| bad())?;
        let parts: Vec<&str> = raw.split(':').collect();
        let int = |s: &str| s.parse::<i64>().map_err(|_| bad());
        let place = |s: &str| {
            let at = f64::from_bits(s.parse::<u64>().map_err(|_| bad())?);
            if at.is_finite() { Ok(at) } else { Err(bad()) }
        };
        let cursor = match parts.as_slice() {
            [tag @ ("r1" | "rn1"), c, i] => Cursor::Recent { named: *tag == "rn1", copied_at: int(c)?, id: int(i)? },
            [tag @ ("f1" | "fn1"), f, c, i] => {
                Cursor::FavFirst { named: *tag == "fn1", favorite: int(f)?, copied_at: int(c)?, id: int(i)? }
            }
            ["m1", b, i] => Cursor::Manual { fav_order: place(b)?, id: int(i)? },
            ["d1", b, i] => Cursor::Folder { folder_order: place(b)?, id: int(i)? },
            ["u1", n, c, i] => Cursor::Frequent { uses: int(n)?, copied_at: int(c)?, id: int(i)? },
            _ => return Err(bad()),
        };
        let matches = matches!(
            (order, cursor),
            (Order::Recent, Cursor::Recent { .. })
                | (Order::FavFirst, Cursor::FavFirst { .. })
                | (Order::Manual, Cursor::Manual { .. })
                | (Order::Folder, Cursor::Folder { .. })
                | (Order::Frequent, Cursor::Frequent { .. })
        );
        if matches { Ok(cursor) } else { Err(bad()) }
    }
}

/// Split free text into search terms: whitespace separates, `"…"` keeps a phrase (an
/// unclosed quote runs to the end). Control characters count as spaces (a NUL would end an
/// FTS5 string early — "unterminated string"). Blank terms dropped, duplicates
/// (case-insensitive) dropped, at most [`TERMS_MAX`], each cut to [`TERM_MAX_CHARS`].
pub(crate) fn parse_terms(s: &str) -> Vec<String> {
    let mut raw: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in s.chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        if ch == '"' {
            raw.push(std::mem::take(&mut cur));
            quoted = !quoted;
        } else if ch.is_whitespace() && !quoted {
            raw.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    raw.push(cur);
    finish_terms(raw)
}

/// Exclusions (`FeedQuery.exclude`): each entry is ONE word or phrase — the shelf sends
/// `-"two words"` as the entry `two words` — so it is kept whole (surrounding quotes and
/// control characters dropped), never re-split into words that would each exclude.
pub(crate) fn exclude_terms(entries: &[String]) -> Vec<String> {
    let raw = entries.iter().map(|e| {
        let e: String = e.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        e.trim().trim_matches('"').to_string()
    });
    finish_terms(raw)
}

fn finish_terms(raw: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    raw.into_iter()
        .map(|t| {
            let t = t.trim();
            match t.char_indices().nth(TERM_MAX_CHARS) {
                Some((cut, _)) => t[..cut].trim_end().to_string(),
                None => t.to_string(),
            }
        })
        .filter(|t| !t.is_empty() && seen.insert(t.to_lowercase()))
        .take(TERMS_MAX)
        .collect()
}

/// One FTS5 string token (fts5.html §3.1: `"` inside a string is doubled).
pub(crate) fn fts_quote(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

/// Most spellings of one term tried for е / ё (2⁴: four such letters, every combination).
const YO_VARIANTS_MAX: usize = 16;

/// An FTS5 expression matching `term` with е and ё interchangeable (Russian text writes ё or е
/// at will; the trigram index keeps them apart): the term itself when it has neither letter,
/// else `("ещё" OR "еще" …)`. A long term with more such letters than [`YO_VARIANTS_MAX`] allows
/// is matched as typed, without any ё, and with one ё at each place.
pub(crate) fn fts_term(term: &str) -> String {
    let base: Vec<char> = super::schema::fold_yo(&term.to_lowercase()).chars().collect();
    let spots: Vec<usize> = (0..base.len()).filter(|&i| base[i] == 'е').collect();
    if spots.is_empty() {
        return fts_quote(term);
    }
    let with = |on: &dyn Fn(usize) -> bool| -> String {
        let mut v = base.clone();
        for (n, &i) in spots.iter().enumerate() {
            if on(n) {
                v[i] = 'ё';
            }
        }
        v.into_iter().collect()
    };
    let mut variants = vec![term.to_lowercase()];
    if 1usize.checked_shl(spots.len() as u32).is_some_and(|n| n <= YO_VARIANTS_MAX) {
        variants.extend((0..1usize << spots.len()).map(|mask| with(&|n| mask >> n & 1 == 1)));
    } else {
        variants.push(with(&|_| false));
        variants.extend((0..spots.len()).map(|k| with(&|n| n == k)));
    }
    let mut seen = std::collections::HashSet::new();
    variants.retain(|v| seen.insert(v.clone()));
    variants.truncate(YO_VARIANTS_MAX);
    format!("({})", variants.iter().map(|v| fts_quote(v)).collect::<Vec<_>>().join(" OR "))
}

/// Terms an FTS trigram MATCH can serve (≥ 3 characters) vs the rest.
pub(crate) fn split_terms(terms: Vec<String>) -> (Vec<String>, Vec<String>) {
    terms.into_iter().partition(|t| t.chars().count() >= TRIGRAM_MIN_CHARS)
}

pub(crate) fn normalize_limit(limit: i64) -> i64 {
    if limit <= 0 { PAGE_DEFAULT } else { limit.min(PAGE_MAX) }
}

/// SQL + parameters of a feed page (`fetch` rows).
pub(crate) struct Built {
    pub sql: String,
    pub params: Vec<Value>,
}

/// `now` — for the window of `filter.frequent`.
pub(crate) fn build_feed(q: &FeedQuery, order: Order, part: Part, cursor: Option<&Cursor>, now: i64, fetch: i64) -> Built {
    let mut w: Vec<String> = vec!["c.deleted_at IS NULL".into()];
    let mut p: Vec<Value> = Vec::new();
    let f = &q.filter;
    if let Some(kinds) = f.kinds.as_ref().filter(|k| !k.is_empty()) {
        let mut kinds = kinds.clone();
        kinds.sort();
        kinds.dedup();
        w.push(format!("c.kind IN ({})", placeholders(kinds.len())));
        p.extend(kinds.iter().map(|k| Value::Text(k.as_str().into())));
    }
    if f.favorites == Some(true) {
        w.push("c.favorite = 1".into());
    }
    if let Some(fid) = f.folder_id {
        w.push("c.folder_id = ?".into());
        p.push(Value::Integer(fid));
    }
    if let Some(apps) = f.app_ids.as_ref().filter(|a| !a.is_empty()) {
        let apps = super::dedup_ids(apps);
        w.push(format!("c.app_id IN ({})", placeholders(apps.len())));
        p.extend(apps.into_iter().map(Value::Integer));
    }
    if let Some(since) = f.since {
        w.push("c.copied_at >= ?".into());
        p.push(Value::Integer(since));
    }
    if let Some(until) = f.until {
        w.push("c.copied_at <= ?".into());
        p.push(Value::Integer(until));
    }
    if f.frequent == Some(true) {
        w.push(FREQUENT.into());
        w.push(format!("{LAST_TOUCH} >= ?"));
        p.push(Value::Integer(now - FREQUENT_WINDOW_MS));
    }
    let terms = parse_terms(&q.text);
    if part != Part::Whole {
        let named = vec!["liq_icontains(c.title, ?)"; terms.len()].join(" AND ");
        w.push(match part {
            Part::Named => format!("c.title IS NOT NULL AND {named}"),
            _ => format!("(c.title IS NULL OR NOT ({named}))"),
        });
        p.extend(terms.iter().cloned().map(Value::Text));
    }
    let (long, short) = split_terms(terms);
    if !long.is_empty() {
        w.push("c.id IN (SELECT rowid FROM clips_fts WHERE clips_fts MATCH ?)".into());
        p.push(Value::Text(long.iter().map(|t| fts_term(t)).collect::<Vec<_>>().join(" AND ")));
    }
    for t in short {
        w.push("(liq_icontains(c.preview, ?) OR liq_icontains(c.title, ?))".into());
        p.push(Value::Text(t.clone()));
        p.push(Value::Text(t));
    }
    let (ex_long, ex_short) = split_terms(exclude_terms(&q.exclude));
    if !ex_long.is_empty() {
        w.push("c.id NOT IN (SELECT rowid FROM clips_fts WHERE clips_fts MATCH ?)".into());
        p.push(Value::Text(ex_long.iter().map(|t| fts_term(t)).collect::<Vec<_>>().join(" OR ")));
    }
    for t in ex_short {
        w.push("NOT liq_icontains(c.preview, ?) AND NOT liq_icontains(c.title, ?)".into());
        p.push(Value::Text(t.clone()));
        p.push(Value::Text(t));
    }
    match cursor {
        Some(Cursor::Recent { copied_at, id, .. }) => {
            w.push("(c.copied_at, c.id) < (?, ?)".into());
            p.extend([Value::Integer(*copied_at), Value::Integer(*id)]);
        }
        Some(Cursor::FavFirst { favorite, copied_at, id, .. }) => {
            w.push("(c.favorite, c.copied_at, c.id) < (?, ?, ?)".into());
            p.extend([Value::Integer(*favorite), Value::Integer(*copied_at), Value::Integer(*id)]);
        }
        Some(Cursor::Manual { fav_order, id }) => {
            w.push("(c.fav_order, c.id) > (?, ?)".into());
            p.extend([Value::Real(*fav_order), Value::Integer(*id)]);
        }
        Some(Cursor::Folder { folder_order, id }) => {
            w.push("(c.folder_order, c.id) > (?, ?)".into());
            p.extend([Value::Real(*folder_order), Value::Integer(*id)]);
        }
        Some(Cursor::Frequent { uses, copied_at, id }) => {
            w.push("(c.copy_count + c.use_count, c.copied_at, c.id) < (?, ?, ?)".into());
            p.extend([Value::Integer(*uses), Value::Integer(*copied_at), Value::Integer(*id)]);
        }
        None => {}
    }
    let order_by = match order {
        Order::Recent => "c.copied_at DESC, c.id DESC",
        Order::FavFirst => "c.favorite DESC, c.copied_at DESC, c.id DESC",
        Order::Manual => "c.fav_order ASC, c.id ASC",
        Order::Folder => "c.folder_order ASC, c.id ASC",
        Order::Frequent => "c.copy_count + c.use_count DESC, c.copied_at DESC, c.id DESC",
    };
    p.push(Value::Integer(fetch));
    Built {
        sql: format!("SELECT {CLIP_COLS} FROM clips c WHERE {} ORDER BY {order_by} LIMIT ?", w.join(" AND ")),
        params: p,
    }
}

/// The two counter statements (kept here so the plan test checks exactly these). `?1` = now minus
/// [`FREQUENT_WINDOW_MS`].
pub(crate) const COUNTS_SQL: &str = "SELECT kind, count(*) FROM clips WHERE deleted_at IS NULL GROUP BY kind
     UNION ALL SELECT '#fav', count(*) FROM clips WHERE favorite = 1 AND deleted_at IS NULL
     UNION ALL SELECT '#frequent', count(*) FROM clips
       WHERE deleted_at IS NULL AND copy_count + use_count >= 3 AND max(copied_at, coalesce(used_at, 0)) >= ?1
     UNION ALL SELECT '#snippets', count(*) FROM snippets";
pub(crate) const FOLDER_COUNTS_SQL: &str =
    "SELECT f.id, (SELECT count(*) FROM clips c WHERE c.folder_id = f.id AND c.deleted_at IS NULL) FROM folders f";
/// Single-pass GROUP BY over `idx_clips_app` (the earlier `SELECT … FROM (SELECT … (SELECT count(*))) WHERE n > 0`
/// was flattened by SQLite and ran the correlated subquery twice per app).
pub(crate) const APPS_LIST_SQL: &str = "SELECT a.id, a.exe, a.name, a.icon_path, g.n
     FROM (
       SELECT app_id, count(*) AS n
       FROM clips
       WHERE deleted_at IS NULL AND app_id IS NOT NULL
       GROUP BY app_id
     ) g
     JOIN apps a ON a.id = g.app_id
     ORDER BY g.n DESC, a.name COLLATE NOCASE, a.id";

impl Store {
    /// One page of the feed. `favorites_first` = `settings.picker.favoritesFirst`.
    pub(crate) fn clips_list(&self, q: &FeedQuery, favorites_first: bool) -> Result<Page, String> {
        let limit = normalize_limit(q.limit);
        let order = Order::of(&q.filter, favorites_first);
        let mut cursor = q.cursor.as_deref().filter(|s| !s.is_empty()).map(|s| Cursor::decode(s, order)).transpose()?;
        let by_time = matches!(order, Order::Recent | Order::FavFirst);
        let parts: &[Part] = match (by_time && !parse_terms(&q.text).is_empty(), &cursor) {
            (true, Some(c)) if !c.named() => &[Part::Rest],
            (true, _) => &[Part::Named, Part::Rest],
            (false, Some(c)) if c.named() => return Err("invalid: cursor".into()),
            (false, _) => &[Part::Whole],
        };
        let now = self.now();
        let conn = self.lock();
        let mut items: Vec<(Part, Clip, Places)> = Vec::new();
        for &part in parts {
            let built = build_feed(q, order, part, cursor.take().as_ref(), now, limit + 1 - items.len() as i64);
            let mut st = conn.prepare_cached(&built.sql).map_err(db_err)?;
            let rows = st.query_map(params_from_iter(built.params.iter()), row_to_clip).map_err(db_err)?;
            for row in rows {
                let (clip, at) = row.map_err(db_err)?;
                items.push((part, clip, at));
            }
            if items.len() as i64 > limit {
                break;
            }
        }
        let more = items.len() as i64 > limit;
        items.truncate(limit as usize);
        let next_cursor = match items.last() {
            Some((part, c, at)) if more => Some(Cursor::after(order, *part, c, *at).encode()),
            _ => None,
        };
        Ok(Page { items: items.into_iter().map(|(_, c, _)| c).collect(), next_cursor })
    }

    /// Pill counters in two aggregate statements.
    pub(crate) fn counts(&self) -> Result<Counts, String> {
        let since = self.now() - FREQUENT_WINDOW_MS;
        let conn = self.lock();
        let mut counts =
            Counts { all: 0, kinds: PerKind::default(), favorites: 0, frequent: 0, snippets: 0, folders: BTreeMap::new() };
        let mut st = conn.prepare_cached(COUNTS_SQL).map_err(db_err)?;
        let rows = st.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(db_err)?;
        for row in rows {
            let (tag, n) = row.map_err(db_err)?;
            match tag.as_str() {
                "#fav" => counts.favorites = n,
                "#frequent" => counts.frequent = n,
                "#snippets" => counts.snippets = n,
                kind => {
                    counts.all += n;
                    if let Some(k) = Kind::parse(kind) {
                        *counts.kinds.get_mut(k) += n;
                    }
                }
            }
        }
        let mut st = conn.prepare_cached(FOLDER_COUNTS_SQL).map_err(db_err)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(db_err)?;
        for row in rows {
            let (id, n) = row.map_err(db_err)?;
            counts.folders.insert(id, n);
        }
        Ok(counts)
    }

    /// Quick Look record: full text, metrics, files with `exists`/`size` (stat outside the
    /// DB lock, at most `FILES_MAX` paths), image URL, OCR text.
    pub(crate) fn clip_detail(&self, id: i64) -> Result<ClipDetail, String> {
        type DetailRow =
            ((Clip, Places), Option<String>, Option<i64>, Option<i64>, Option<String>, Option<Vec<u8>>, Option<i64>);
        let row: DetailRow = {
            let conn = self.lock();
            conn.query_row(
                &format!(
                    "SELECT {CLIP_COLS}, c.text, c.word_count, c.line_count, c.ocr_text,
                       (SELECT data FROM clip_formats WHERE clip_id = c.id AND format = 'files')
                     FROM clips c WHERE c.id = ?1 AND c.deleted_at IS NULL"
                ),
                [id],
                |r| {
                    let n = CLIP_COLS_N;
                    Ok((row_to_clip(r)?, r.get(n)?, r.get(n + 1)?, r.get(n + 2)?, r.get(n + 3)?, r.get(n + 4)?, r.get(n - 1)?))
                },
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| format!("not_found: clip {id}"))?
        };
        let ((clip, _), text, word_count, line_count, ocr_text, files_blob, version) = row;
        let files = (clip.kind == Kind::File).then(|| {
            let paths: Vec<String> = files_blob
                .as_deref()
                .and_then(FilesBlob::parse)
                .map(|f| f.paths)
                .unwrap_or_else(|| text.as_deref().unwrap_or("").lines().filter(|l| !l.is_empty()).map(str::to_string).collect());
            // An offline network share can make each stat slow: past the budget the rest is
            // reported as "exists, size unknown" rather than as a false "file not found".
            let deadline = Instant::now() + STAT_BUDGET;
            paths
                .into_iter()
                .take(FILES_MAX)
                .map(|path| {
                    if Instant::now() > deadline {
                        return ClipFile { path, exists: true, size: None };
                    }
                    match std::fs::metadata(&path) {
                        Ok(m) => ClipFile { size: m.is_file().then(|| m.len() as i64), exists: true, path },
                        Err(_) => ClipFile { path, exists: false, size: None },
                    }
                })
                .collect()
        });
        let image_url = clip.kind.is_image().then(|| media_url(clip.id, version.unwrap_or(clip.created_at)));
        Ok(ClipDetail { clip, text, word_count, line_count, files, image_url, ocr_text })
    }

    /// Source apps that have live records, most used first.
    pub(crate) fn apps_list(&self) -> Result<Vec<AppInfo>, String> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(APPS_LIST_SQL).map_err(db_err)?;
        let rows = st
            .query_map([], |r| {
                let id: i64 = r.get(0)?;
                let exe: String = r.get(1)?;
                let icon: Option<String> = r.get(3)?;
                Ok(AppInfo {
                    id,
                    icon_url: icon.map(|_| icon_url(id, &exe)),
                    exe,
                    name: r.get(2)?,
                    clip_count: Some(r.get(4)?),
                })
            })
            .map_err(db_err)?;
        rows.collect::<Result<_, _>>().map_err(db_err)
    }

    /// Live record count, `liqlip.db` + WAL size, `media\` size (thumbnails included).
    pub(crate) fn storage_stats(&self) -> Result<StorageStats, String> {
        let clips: i64 = self
            .lock()
            .query_row("SELECT count(*) FROM clips WHERE deleted_at IS NULL", [], |r| r.get(0))
            .map_err(db_err)?;
        let len = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len() as i64).unwrap_or(0);
        Ok(StorageStats {
            clips,
            db_bytes: len(&self.paths().db) + len(&self.paths().wal()),
            media_bytes: super::media::dir_size(&self.paths().media),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::{text_clip, TestStore};
    use super::*;
    use crate::model::SnippetInput;

    fn q(text: &str) -> FeedQuery {
        FeedQuery { text: text.into(), exclude: Vec::new(), filter: Filter::default(), cursor: None, limit: 40 }
    }

    fn ids(page: &Page) -> Vec<i64> {
        page.items.iter().map(|c| c.id).collect()
    }

    /// Every page via the cursor.
    fn all_pages(t: &TestStore, mut query: FeedQuery, fav_first: bool) -> Vec<i64> {
        let mut out = Vec::new();
        for _ in 0..1_000 {
            let page = t.clips_list(&query, fav_first).unwrap();
            out.extend(ids(&page));
            match page.next_cursor {
                Some(c) => query.cursor = Some(c),
                None => return out,
            }
        }
        panic!("cursor never ended");
    }

    #[test]
    fn yo_and_ye_find_each_other() {
        let t = TestStore::new();
        let yo = t.add_text("Ещё один отчёт", 1);
        let ye = t.add_text("еще вчерашний ОТЧЕТ", 2);
        let other = t.add_text("совсем другое", 3);
        for text in ["еще", "ещё", "ЕЩЁ", "отчет", "Отчёт", "\"еще один\"", "щё", "ще"] {
            let got = ids(&t.clips_list(&q(text), false).unwrap());
            let want = if text.contains("один") { vec![yo] } else { vec![ye, yo] };
            assert_eq!(got, want, "{text}");
        }
        let mut without = q("");
        without.exclude = vec!["отчет".into()];
        assert_eq!(ids(&t.clips_list(&without, false).unwrap()), vec![other]);
        // No е / ё: the plain phrase; many of them: a bounded expression that still parses.
        assert_eq!(fts_term("Report"), "\"Report\"");
        let long = "перечеркнёте ".repeat(12);
        assert!(fts_term(long.trim()).matches(" OR ").count() < YO_VARIANTS_MAX);
        let id = t.add_text(long.trim(), 4);
        assert_eq!(ids(&t.clips_list(&q(&format!("\"{}\"", long.trim())), false).unwrap()), vec![id]);
    }

    /// Shelf queries on 5 000 records (numbers: `cargo test shelf_queries -- --nocapture`). The
    /// bound only catches a lost index or a scan of full texts, not a slow machine.
    #[test]
    fn shelf_queries_stay_fast_on_5000_records() {
        let t = TestStore::new();
        let body = "Встреча переносится на четверг, отчёт приложен. Lorem ipsum dolor sit amet. ".repeat(12);
        for i in 0..5_000 {
            t.add_text(&format!("запись {i} {body}"), i);
        }
        let folder = t.folder_create("Всё").unwrap().id;
        t.set_folder(&(1..=5_000).collect::<Vec<i64>>(), Some(folder)).unwrap();
        for _ in 0..3 {
            t.mark_used(&(1..=5_000).collect::<Vec<i64>>(), false).unwrap();
        }
        let filtered = |filter: Filter| FeedQuery { filter, ..q("") };
        for (name, query) in [
            ("first page", q("")),
            ("two letters", q("zq")),
            ("word", q("отчет")),
            ("miss", q("нетакого")),
            ("folder", filtered(Filter { folder_id: Some(folder), ..Default::default() })),
            ("frequent", filtered(Filter { frequent: Some(true), ..Default::default() })),
        ] {
            let start = Instant::now();
            t.clips_list(&query, false).unwrap();
            let took = start.elapsed();
            eprintln!("5000 records, {name}: {took:?}");
            assert!(took < Duration::from_secs(2), "{name}: {took:?}");
        }
    }

    #[test]
    fn cursor_walks_every_row_once_across_page_borders() {
        let t = TestStore::new();
        // 95 rows, with equal copied_at values straddling page borders (tie → id DESC).
        let mut expect = Vec::new();
        for i in 0..95 {
            expect.push(t.add_text(&format!("row {i}"), 1_000 + (i / 3)));
        }
        expect.reverse(); // newest first; equal times → higher id first
        let mut query = q("");
        query.limit = 10;
        assert_eq!(all_pages(&t, query.clone(), false), expect);
        query.limit = 95;
        let page = t.clips_list(&query, false).unwrap();
        assert_eq!(page.items.len(), 95);
        assert!(page.next_cursor.is_none(), "an exactly full last page has no cursor");
        query.limit = 94;
        assert!(t.clips_list(&query, false).unwrap().next_cursor.is_some());
        // limit normalisation
        query.limit = 0;
        assert_eq!(t.clips_list(&query, false).unwrap().items.len(), 40);
        query.limit = 10_000;
        assert_eq!(t.clips_list(&query, false).unwrap().items.len(), 95);
    }

    #[test]
    fn cursor_is_opaque_and_checked() {
        let t = TestStore::new();
        for i in 0..5 {
            t.add_text(&format!("c{i}"), 1_000 + i);
        }
        let mut query = q("");
        query.limit = 2;
        let page = t.clips_list(&query, false).unwrap();
        let cur = page.next_cursor.unwrap();
        assert!(!cur.contains(':'), "opaque");
        query.cursor = Some("garbage!!".into());
        assert_eq!(t.clips_list(&query, false).unwrap_err(), "invalid: cursor");
        query.cursor = Some(cur.clone());
        assert_eq!(t.clips_list(&query, true).unwrap_err(), "invalid: cursor", "order changed");
        let m = Cursor::Manual { fav_order: 1.5, id: 3 };
        assert_eq!(Cursor::decode(&m.encode(), Order::Manual).unwrap(), m);
        query.cursor = Some(String::new());
        assert_eq!(t.clips_list(&query, false).unwrap().items.len(), 2, "empty cursor = first page");
    }

    #[test]
    fn filters_combine() {
        let t = TestStore::new();
        let a = t.add_text_from("alpha text", 1_000, "c:\\a.exe");
        let b = t.add_text_from("bravo text", 2_000, "c:\\b.exe");
        let img = t.add_image(8, 8, 3_000, false);
        let f = t.add_files(&["c:\\x\\report.pdf"], 4_000);
        let folder = t.folder_create("Box").unwrap();
        t.set_folder(&[b.id, img], Some(folder.id)).unwrap();
        t.set_favorite(&[a.id], true).unwrap();
        let run = |filter: Filter| ids(&t.clips_list(&FeedQuery { filter, ..q("") }, false).unwrap());
        assert_eq!(run(Filter::default()), vec![f, img, b.id, a.id]);
        assert_eq!(run(Filter { kinds: Some(vec![Kind::Image, Kind::File]), ..Default::default() }), vec![f, img]);
        assert_eq!(run(Filter { kinds: Some(vec![]), ..Default::default() }).len(), 4, "empty kinds = all");
        assert_eq!(run(Filter { favorites: Some(true), ..Default::default() }), vec![a.id]);
        assert_eq!(run(Filter { favorites: Some(false), ..Default::default() }).len(), 4);
        assert_eq!(run(Filter { folder_id: Some(folder.id), ..Default::default() }), vec![b.id, img], "as put there");
        assert_eq!(run(Filter { app_ids: Some(vec![a.app_id.unwrap()]), ..Default::default() }), vec![a.id]);
        assert_eq!(run(Filter { since: Some(2_000), until: Some(3_000), ..Default::default() }), vec![img, b.id]);
        assert_eq!(
            run(Filter { folder_id: Some(folder.id), kinds: Some(vec![Kind::Text]), ..Default::default() }),
            vec![b.id]
        );
        // Soft-deleted rows never show.
        t.delete(&[f]).unwrap();
        assert_eq!(run(Filter::default()), vec![img, b.id, a.id]);
        // Clip fields.
        let page = t.clips_list(&q(""), false).unwrap();
        let im = page.items.iter().find(|c| c.id == img).unwrap();
        assert_eq!(im.thumb_url.as_deref(), Some(thumb_url(img, 3_000).as_str()));
        assert_eq!((im.width, im.height, im.folder_id), (Some(8), Some(8), Some(folder.id)));
        assert_eq!(im.formats, vec![Format::Png]);
        let fa = page.items.iter().find(|c| c.id == a.id).unwrap();
        assert!(fa.favorite && fa.thumb_url.is_none());
        assert_eq!(fa.formats, vec![Format::Text]);
    }

    #[test]
    fn favorites_first_and_manual_order() {
        let t = TestStore::new();
        let ids_: Vec<i64> = (0..6).map(|i| t.add_text(&format!("item {i}"), 1_000 + i)).collect();
        t.set_favorite(&[ids_[1], ids_[4]], true).unwrap();
        let mut query = q("");
        query.limit = 2;
        assert_eq!(
            all_pages(&t, query.clone(), true),
            vec![ids_[4], ids_[1], ids_[5], ids_[3], ids_[2], ids_[0]]
        );
        t.move_favorite(ids_[4], None).unwrap();
        query.filter.favorites = Some(true);
        query.limit = 1;
        assert_eq!(all_pages(&t, query, false), vec![ids_[1], ids_[4]]);
    }

    /// A folder is what the user arranged: new members on top in the order given, a re-copy moves
    /// nothing, a drag puts a card where it was dropped — on every page.
    #[test]
    fn a_folder_keeps_the_order_the_user_gave_it() {
        let t = TestStore::new();
        let c: Vec<i64> = (0..7).map(|i| t.add_text(&format!("card {i}"), 1_000 + i)).collect();
        let f = t.folder_create("Box").unwrap().id;
        let mut query = q("");
        query.filter.folder_id = Some(f);
        let shown = |limit: i64| all_pages(&t, FeedQuery { limit, ..query.clone() }, true);
        t.set_folder(&[c[5], c[6]], Some(f)).unwrap();
        t.set_folder(&[c[0], c[1], c[5]], Some(f)).unwrap(); // an old record put away today; 5 is there already
        assert_eq!(shown(40), vec![c[0], c[1], c[5], c[6]]);
        t.add_text("card 6", 9_000); // copied again: the first in the history, still the last here
        assert_eq!(ids(&t.clips_list(&q(""), false).unwrap())[0], c[6]);
        assert_eq!(shown(40), vec![c[0], c[1], c[5], c[6]]);
        t.move_in_folder(c[6], Some(c[1])).unwrap();
        t.move_in_folder(c[0], None).unwrap();
        for limit in [1, 2, 3, 40] {
            assert_eq!(shown(limit), vec![c[6], c[1], c[5], c[0]], "pages of {limit}");
        }
        for _ in 0..60 {
            t.move_in_folder(c[5], Some(c[1])).unwrap();
            t.move_in_folder(c[1], Some(c[5])).unwrap();
        }
        assert_eq!(shown(2), vec![c[6], c[1], c[5], c[0]], "renumbered when the gaps run out");
        // A search inside keeps the user's order too; an edited text stays in place.
        assert_eq!(ids(&t.clips_list(&FeedQuery { text: "card".into(), ..query.clone() }, false).unwrap()), vec![c[6], c[1], c[5], c[0]]);
        assert!(t.move_in_folder(c[2], None).unwrap_err().starts_with("invalid:"), "not in a folder");
        assert!(t.move_in_folder(c[6], Some(c[2])).unwrap_err().starts_with("not_found:"));
        assert!(t.move_in_folder(999, None).unwrap_err().starts_with("not_found:"));
        t.move_in_folder(c[6], Some(c[6])).unwrap();
        // Text created right into the folder: on top.
        let (made, _) = t.create_text("made here", Some(f)).unwrap();
        assert_eq!(shown(40)[0], made.id);
        t.create_text("card 5", None).unwrap(); // a re-copy without a folder leaves the place alone
        assert_eq!(shown(40), vec![made.id, c[6], c[1], c[5], c[0]]);
    }

    /// "Frequent": used (copied + pasted) three times or more and touched within a month, the most
    /// used first; ties — the last copied first. The pill's counter says the same.
    #[test]
    fn frequent_is_what_is_used_again_and_again() {
        const DAY: i64 = 86_400_000;
        let t = TestStore::new();
        let now = 400 * DAY;
        t.set_now(now);
        let uses = |text: &str, copied_at: i64, copies: i64, pastes: i64| {
            let id = (0..copies).map(|_| t.add_text(text, copied_at)).last().unwrap();
            (0..pastes).for_each(|_| t.mark_used(&[id], false).unwrap());
            id
        };
        let twice = uses("twice", now - 1, 1, 1);
        let pasted = uses("pasted a lot", now - 80 * DAY, 1, 9); // copied long ago, pasted today
        let copied = uses("copied a lot", now - 2 * DAY, 4, 0);
        let tie_old = uses("tie, older", now - 5 * DAY, 2, 1);
        let tie_new = uses("tie, newer", now - 4 * DAY, 3, 0);
        let stale = uses("last spring", now - 31 * DAY, 50, 0);
        let mut query = q("");
        query.filter.frequent = Some(true);
        let want = vec![pasted, copied, tie_new, tie_old];
        for limit in [1, 2, 3, 40] {
            for favorites_first in [false, true] {
                query.limit = limit;
                assert_eq!(all_pages(&t, query.clone(), favorites_first), want, "pages of {limit}");
            }
        }
        assert_eq!(t.counts().unwrap().frequent, 4);
        // With other filters and words; among Favorites and in a folder it is still by use.
        t.set_favorite(&[tie_old, pasted, twice], true).unwrap();
        query.filter.favorites = Some(true);
        assert_eq!(all_pages(&t, query.clone(), false), vec![pasted, tie_old]);
        query.filter.favorites = None;
        query.text = "lot".into();
        assert_eq!(all_pages(&t, query.clone(), false), vec![pasted, copied]);
        // Pasted once more after a long pause: it is in use again.
        t.mark_used(&[stale], false).unwrap();
        query.text = String::new();
        assert_eq!(all_pages(&t, query.clone(), false)[0], stale);
        // Its cursor is no cursor of the plain feed.
        query.limit = 1;
        let cur = t.clips_list(&query, false).unwrap().next_cursor;
        assert_eq!(t.clips_list(&FeedQuery { cursor: cur, ..q("") }, false).unwrap_err(), "invalid: cursor");
    }

    /// A record named by the user (F2) comes first when the words are in its name — it was named
    /// to be found; everything else stays by time. Every page size walks each record once.
    #[test]
    fn a_name_of_its_own_comes_first_in_a_search() {
        let t = TestStore::new();
        let office = t.add_text("Moscow, Tverskaya 1, the address of the office", 1_000);
        let home = t.add_text("home address", 1_500);
        let plain: Vec<i64> = (0..5).map(|i| t.add_text(&format!("address book page {i}"), 2_000 + i)).collect();
        t.rename(office, Some("Адрес office")).unwrap();
        t.rename(home, Some("Home address")).unwrap();
        t.rename(plain[1], Some("Unrelated name")).unwrap();
        let newest_first = |v: &[i64]| v.iter().rev().copied().collect::<Vec<_>>();
        for limit in [1, 2, 3, 40] {
            let find = |text: &str, fav_first| all_pages(&t, FeedQuery { limit, ..q(text) }, fav_first);
            assert_eq!(find("address", false), [vec![home], newest_first(&plain), vec![office]].concat(), "pages of {limit}");
            assert_eq!(find("адрес", false), vec![office]);
            assert_eq!(find("office address", false), vec![office], "one word in the name, one in the text: no name match");
            assert_eq!(find("ho", false)[..1], [home], "short words too");
        }
        // Without words the feed is by time, names or not; favorites-first holds inside each part.
        assert_eq!(ids(&t.clips_list(&q(""), false).unwrap()), [newest_first(&plain), vec![home, office]].concat());
        t.set_favorite(&[plain[0]], true).unwrap();
        for limit in [1, 3, 40] {
            let got = all_pages(&t, FeedQuery { limit, ..q("address") }, true);
            assert_eq!(got[..2], [home, plain[0]], "pages of {limit}");
            assert_eq!(got.len(), 7);
        }
        // A cursor from inside the named part belongs to a search only.
        let cur = t.clips_list(&FeedQuery { limit: 1, ..q("address") }, false).unwrap().next_cursor;
        assert_eq!(t.clips_list(&FeedQuery { cursor: cur, ..q("") }, false).unwrap_err(), "invalid: cursor");
    }

    #[test]
    fn search_fts_cyrillic_short_terms_and_exclusions() {
        let t = TestStore::new();
        let ru = t.add_text("Встреча переносится на Четверг", 1_000);
        let en = t.add_text("Meeting moved to Thursday", 2_000);
        let quote = t.add_text("He said \"hello\" (twice) AND left; col:val * NEAR", 3_000);
        let ok = t.add_text("ok", 4_000);
        let long_tail = t.add_text(&format!("{} needle-at-the-end", "x ".repeat(600)), 5_000);
        let find = |text: &str| ids(&t.clips_list(&q(text), false).unwrap());
        assert_eq!(find("четверг"), vec![ru], "Cyrillic, case-insensitive");
        assert_eq!(find("ЧЕТВ"), vec![ru], "substring");
        assert_eq!(find("thursday meeting"), vec![en], "AND of terms, any order");
        assert_eq!(find("\"moved to\""), vec![en], "quoted phrase");
        assert!(find("\"to moved\"").is_empty());
        assert_eq!(find("needle-at-the-end"), vec![long_tail], "full text, beyond the preview");
        // FTS syntax characters are literal.
        assert_eq!(find("\"hello\""), vec![quote]);
        assert_eq!(find("(twice)"), vec![quote]);
        assert_eq!(find("AND left;"), vec![quote]);
        assert_eq!(find("col:val"), vec![quote]);
        assert_eq!(find("* NEAR"), vec![quote]);
        assert_eq!(find("\"unclosed phrase AND"), Vec::<i64>::new());
        // < 3 characters: preview/title substring, Unicode case-insensitive.
        assert_eq!(find("OK"), vec![ok]);
        assert_eq!(find("Вс"), vec![ru]);
        t.rename(en, Some("Ёж")).unwrap();
        assert_eq!(find("ёж"), vec![en], "title is searched");
        assert_eq!(find("ёж thursday"), vec![en], "mixed short + long terms");
        // Exclusions.
        let mut query = q("");
        query.exclude = vec!["thursday".into(), "ok".into()];
        let got = ids(&t.clips_list(&query, false).unwrap());
        assert!(!got.contains(&en) && !got.contains(&ok) && got.contains(&ru));
        query.text = "e".into();
        query.exclude = vec!["\"said \"".into()];
        let got = ids(&t.clips_list(&query, false).unwrap());
        assert!(got.contains(&en) && !got.contains(&quote));
        // Titles are indexed by FTS too.
        t.rename(ok, Some("Groceries list")).unwrap();
        assert_eq!(find("grocer"), vec![ok]);
        // Search + filter + cursor.
        for i in 0..30 {
            t.add_text(&format!("common token {i}"), 10_000 + i);
        }
        let mut query = q("common token");
        query.limit = 7;
        let all = all_pages(&t, query, false);
        assert_eq!(all.len(), 30);
        let mut sorted = all.clone();
        sorted.sort_by(|a, b| b.cmp(a));
        assert_eq!(all, sorted, "search keeps the feed order");
    }

    /// W3: the shelf sends `-"two words"` as ONE exclude entry; it excludes the phrase, not
    /// every record that has either word (the mock always worked this way).
    #[test]
    fn an_excluded_phrase_is_one_term() {
        let t = TestStore::new();
        let phrase = t.add_text("draft report for Monday", 1_000);
        let draft = t.add_text("draft only", 2_000);
        let report = t.add_text("report only", 3_000);
        let mut query = q("");
        query.exclude = vec!["draft report".into()];
        let mut got = ids(&t.clips_list(&query, false).unwrap());
        got.sort();
        assert_eq!(got, vec![draft, report]);
        // Quoted entries and short phrases too.
        query.exclude = vec!["\"only\"".into()];
        assert_eq!(ids(&t.clips_list(&query, false).unwrap()), vec![phrase]);
        query.exclude = vec!["y q".into()];
        assert_eq!(ids(&t.clips_list(&query, false).unwrap()).len(), 3, "\"y q\" is in none of them (\"y\" alone is)");
    }

    /// W3: no character a user can type or paste makes the search fail — FTS5 syntax, quotes,
    /// SQL wildcards, control characters (a NUL used to end the FTS string: "unterminated
    /// string"), lone surrogates are impossible in Rust strings, emoji, combining marks.
    #[test]
    fn search_never_fails_on_special_characters() {
        let t = TestStore::new();
        let hit = t.add_text("price: 100% * 2 = \"ok\" (NEAR) AND [x]{y} ^z -w 'q' \\path\\ ё́ 🙂 a\u{0}b", 1_000);
        t.add_text("plain", 2_000);
        t.snippet_save(&SnippetInput { id: None, name: "s".into(), body: "100% AND".into(), keyword: None }).unwrap();
        let hostile = [
            "\"", "\"\"", "\"\"\"", "\" OR \"", "*", "**", "^", "-", "--", ":", "col:", "NEAR(", "NEAR(a b, 2)", "AND",
            "OR NOT", "(", ")", "()", "{", "}", "[", "]", "%", "_", "%_%", "'", "''", "\\", "\\\\", ";", "--;", "\u{0}",
            "a\u{0}b", "abc\u{0}def", "\u{1}\u{2}\u{1f}", "\t\r\n", "\u{7f}", "\u{200b}\u{200b}\u{200b}", "🙂🙂🙂", "ё́",
            "\u{feff}abc", "x\"y\"z", "\"unclosed", "a\"", "0x00", "%00", "NULL", "' OR 1=1 --",
        ];
        for h in hostile {
            let mut query = q(h);
            assert!(t.clips_list(&query, false).is_ok(), "text {h:?}");
            query.text = String::new();
            query.exclude = vec![h.to_string()];
            assert!(t.clips_list(&query, false).is_ok(), "exclude {h:?}");
            assert!(t.snippets_list(h).is_ok(), "snippets {h:?}");
        }
        // The special characters are searched literally.
        for needle in ["100%", "* 2", "\"ok\"", "(NEAR)", "[x]{y}", "\\path\\", "🙂", "a\u{0}b"] {
            assert_eq!(ids(&t.clips_list(&q(needle), false).unwrap()), vec![hit], "{needle:?}");
        }
    }

    /// W3: a pasted wall of text is cut to the first 256 characters per term — it still finds
    /// the record and does not hold the store lock for seconds.
    #[test]
    fn a_huge_search_term_is_cut() {
        let t = TestStore::new();
        let body: String = (0..20_000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        let id = t.add_text(&body, 1_000);
        t.add_text("other", 2_000);
        let started = std::time::Instant::now();
        assert_eq!(ids(&t.clips_list(&q(&body), false).unwrap()), vec![id]);
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        let terms = parse_terms(&body);
        assert_eq!(terms[0].chars().count(), TERM_MAX_CHARS);
        assert_eq!(exclude_terms(&[body.clone()])[0].chars().count(), TERM_MAX_CHARS);
    }

    #[test]
    fn parse_terms_rules() {
        assert_eq!(parse_terms("a\u{0}b c"), vec!["a", "b", "c"], "control characters separate");
        assert_eq!(parse_terms("\"x\u{0}y\""), vec!["x y"]);
        assert_eq!(exclude_terms(&["  \"two words\" ".into(), "Two Words".into(), "".into()]), vec!["two words"]);
        assert_eq!(parse_terms("  a  b\tc "), vec!["a", "b", "c"]);
        assert_eq!(parse_terms("\"one two\" three"), vec!["one two", "three"]);
        assert_eq!(parse_terms("x \"open quote"), vec!["x", "open quote"]);
        assert_eq!(parse_terms("Dup dup DUP"), vec!["Dup"]);
        assert_eq!(parse_terms(""), Vec::<String>::new());
        assert_eq!(fts_quote("a\"b"), "\"a\"\"b\"");
        assert_eq!(parse_terms(&"w ".repeat(100)).len(), 1);
        let many: String = (0..100).map(|i| format!("t{i} ")).collect();
        assert_eq!(parse_terms(&many).len(), TERMS_MAX);
    }

    #[test]
    fn counts_are_aggregated() {
        let t = TestStore::new();
        let a = t.add_text("a1", 1);
        t.add_text("a2", 2);
        let img = t.add_image(4, 4, 3, false);
        t.add_files(&["c:\\f"], 4);
        let gone = t.add_text("gone", 5);
        t.delete(&[gone]).unwrap();
        let f1 = t.folder_create("One").unwrap();
        let f2 = t.folder_create("Two").unwrap();
        t.set_folder(&[a, img], Some(f1.id)).unwrap();
        t.set_favorite(&[a], true).unwrap();
        t.snippet_save(&SnippetInput { id: None, name: "S".into(), body: "b".into(), keyword: None }).unwrap();
        let c = t.counts().unwrap();
        assert_eq!(c.all, 4);
        assert_eq!((c.kinds.text, c.kinds.image, c.kinds.file, c.kinds.link), (2, 1, 1, 0));
        assert_eq!(c.favorites, 1);
        assert_eq!(c.snippets, 1);
        assert_eq!(c.folders.get(&f1.id), Some(&2));
        assert_eq!(c.folders.get(&f2.id), Some(&0), "empty folders are listed with 0");
    }

    #[test]
    fn detail_files_and_image() {
        let t = TestStore::new();
        let real = t.dir().join("real.txt");
        std::fs::write(&real, b"12345").unwrap();
        let real_s = real.to_string_lossy().into_owned();
        let missing = t.dir().join("missing.txt").to_string_lossy().into_owned();
        let dir_s = t.dir().to_string_lossy().into_owned();
        let f = t.add_files(&[&real_s, &missing, &dir_s], 1_000);
        let d = t.clip_detail(f).unwrap();
        let files = d.files.unwrap();
        assert_eq!(files.len(), 3);
        assert!(files[0].exists && files[0].size == Some(5));
        assert!(!files[1].exists && files[1].size.is_none());
        assert!(files[2].exists && files[2].size.is_none(), "folders have no size");
        let txt = t.insert_clip(text_clip("line one\nline two", 2_000)).unwrap().id;
        let d = t.clip_detail(txt).unwrap();
        assert_eq!(d.text.as_deref(), Some("line one\nline two"));
        assert_eq!((d.word_count, d.line_count), (Some(4), Some(2)));
        assert!(d.files.is_none() && d.image_url.is_none());
        let img = t.add_image(4, 4, 3_000, false);
        assert_eq!(t.clip_detail(img).unwrap().image_url, Some(media_url(img, 3_000)));
        assert!(t.clip_detail(9_999).unwrap_err().starts_with("not_found:"));
    }

    #[test]
    fn apps_list_and_storage_stats() {
        let t = TestStore::new();
        let a = t.add_text_from("one", 1, "c:\\apps\\one.exe");
        t.add_text_from("two", 2, "c:\\apps\\one.exe");
        let b = t.add_text_from("three", 3, "c:\\apps\\two.exe");
        t.delete(&[b.id]).unwrap();
        let apps = t.apps_list().unwrap();
        assert_eq!(apps.len(), 1, "apps without live records are hidden");
        assert_eq!((apps[0].id, apps[0].clip_count, apps[0].name.as_str()), (a.app_id.unwrap(), Some(2), "App"));
        assert!(apps[0].icon_url.is_none());
        t.set_app_icon(a.app_id.unwrap(), &super::super::testutil::png_bytes(8, 8)).unwrap();
        let url = t.apps_list().unwrap()[0].icon_url.clone().unwrap();
        assert!(url.starts_with(&format!("http://liq.localhost/icon/{}?v=", a.app_id.unwrap())));
        t.add_image(16, 16, 4, true);
        let s = t.storage_stats().unwrap();
        assert_eq!(s.clips, 3);
        assert!(s.db_bytes > 0 && s.media_bytes > 0);
    }
}

/// `EXPLAIN QUERY PLAN` of every hot statement: the feed (each order, each filter, search,
/// exclusions, cursor), the counters and the retention / purge / delete-recent scans must
/// use an index — never a plain `SCAN` of `clips` (§2: performance by construction, no
/// 50k-row bench). Indexes are checked by name where the choice matters.
#[cfg(test)]
mod plans {
    use super::super::lifecycle::{PURGE_SQL, RECENT_SQL, RETENTION_AGE_SQL, RETENTION_OLDEST_SQL, RETENTION_TOTALS_SQL};
    use super::super::testutil::TestStore;
    use super::*;

    fn plan(t: &TestStore, sql: &str, params: &[Value]) -> Vec<String> {
        let c = t.lock();
        let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = st.query_map(params_from_iter(params.iter()), |r| r.get::<_, String>(3)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    /// A plain `SCAN clips` / `SCAN c` (no index) anywhere in the plan.
    fn full_scan(plan: &[String]) -> bool {
        plan.iter().any(|d| {
            let d = d.trim();
            (d == "SCAN c" || d == "SCAN clips" || d.starts_with("SCAN c ") || d.starts_with("SCAN clips "))
                && !d.contains("USING")
        })
    }

    fn uses(plan: &[String], needle: &str) -> bool {
        plan.iter().any(|d| d.contains(needle))
    }

    fn feed_part(
        t: &TestStore,
        filter: Filter,
        text: &str,
        exclude: &[&str],
        order: Order,
        part: Part,
        cursor: bool,
    ) -> Vec<String> {
        let q = FeedQuery {
            text: text.into(),
            exclude: exclude.iter().map(|s| s.to_string()).collect(),
            filter,
            cursor: None,
            limit: 40,
        };
        let cur = cursor.then_some(match order {
            Order::Recent => Cursor::Recent { named: part == Part::Named, copied_at: 5, id: 5 },
            Order::FavFirst => Cursor::FavFirst { named: part == Part::Named, favorite: 1, copied_at: 5, id: 5 },
            Order::Manual => Cursor::Manual { fav_order: 2.0, id: 5 },
            Order::Folder => Cursor::Folder { folder_order: 2.0, id: 5 },
            Order::Frequent => Cursor::Frequent { uses: 9, copied_at: 5, id: 5 },
        });
        let b = build_feed(&q, order, part, cur.as_ref(), 1_000, 41);
        plan(t, &b.sql, &b.params)
    }

    fn feed(t: &TestStore, filter: Filter, text: &str, exclude: &[&str], order: Order, cursor: bool) -> Vec<String> {
        feed_part(t, filter, text, exclude, order, Part::Whole, cursor)
    }

    #[test]
    fn hot_statements_use_indexes() {
        let t = TestStore::new();
        for i in 0..300 {
            t.add_text(&format!("seed row {i}"), 1_000 + i);
        }
        let kind = |k: Vec<Kind>| Filter { kinds: Some(k), ..Default::default() };
        let cases: Vec<(&str, Vec<String>, &str)> = vec![
            ("recent", feed(&t, Filter::default(), "", &[], Order::Recent, false), "idx_clips_feed"),
            ("recent+cursor", feed(&t, Filter::default(), "", &[], Order::Recent, true), "idx_clips_feed (copied_at<?)"),
            ("favfirst+cursor", feed(&t, Filter::default(), "", &[], Order::FavFirst, true), "idx_clips_favfirst"),
            (
                "favorites pill+cursor",
                feed(&t, Filter { favorites: Some(true), ..Default::default() }, "", &[], Order::Manual, true),
                "idx_clips_favfirst (favorite=?)",
            ),
            ("kind+cursor", feed(&t, kind(vec![Kind::Link]), "", &[], Order::Recent, true), "idx_clips_kind (kind=? AND copied_at<?)"),
            ("kinds", feed(&t, kind(vec![Kind::Text, Kind::Contact]), "", &[], Order::Recent, true), "idx_clips_kind"),
            (
                "folder+cursor",
                feed(&t, Filter { folder_id: Some(1), ..Default::default() }, "", &[], Order::Folder, true),
                "idx_clips_folder_order (folder_id=? AND folder_order>?)",
            ),
            (
                "frequent+cursor",
                feed(&t, Filter { frequent: Some(true), ..Default::default() }, "", &[], Order::Frequent, true),
                "idx_clips_frequent",
            ),
            (
                "frequent links",
                feed(&t, Filter { frequent: Some(true), ..kind(vec![Kind::Link]) }, "", &[], Order::Frequent, false),
                "USING INDEX idx_clips_",
            ),
            (
                "search: named+cursor",
                feed_part(&t, Filter::default(), "ok", &[], Order::Recent, Part::Named, true),
                "idx_clips_named (copied_at<?)",
            ),
            (
                "search: the rest",
                feed_part(&t, Filter::default(), "ok", &[], Order::Recent, Part::Rest, false),
                "idx_clips_feed",
            ),
            ("apps", feed(&t, Filter { app_ids: Some(vec![1, 2]), ..Default::default() }, "", &[], Order::Recent, true), "idx_clips_app"),
            (
                "since/until",
                feed(&t, Filter { since: Some(1), until: Some(9), ..Default::default() }, "", &[], Order::Recent, false),
                "idx_clips_feed (copied_at>? AND copied_at<?)",
            ),
            ("fts+cursor", feed(&t, Filter::default(), "seed row", &[], Order::Recent, true), "VIRTUAL TABLE"),
            ("fts+kind", feed(&t, kind(vec![Kind::Text]), "seed", &[], Order::Recent, false), "VIRTUAL TABLE"),
            ("short term", feed(&t, Filter::default(), "ok", &[], Order::Recent, false), "idx_clips_feed"),
            ("exclusions", feed(&t, Filter::default(), "", &["seed", "x"], Order::Recent, false), "VIRTUAL TABLE"),
            ("counts", plan(&t, COUNTS_SQL, &[Value::Integer(5)]), "COVERING INDEX idx_clips_kind"),
            ("counts: frequent", plan(&t, COUNTS_SQL, &[Value::Integer(5)]), "COVERING INDEX idx_clips_frequent"),
            ("folder counts", plan(&t, FOLDER_COUNTS_SQL, &[]), "COVERING INDEX idx_clips_folder_order (folder_id=?)"),
            ("apps list", plan(&t, APPS_LIST_SQL, &[]), "COVERING INDEX idx_clips_app_live"),
            (
                "retention age",
                plan(&t, RETENTION_AGE_SQL, &[Value::Integer(5), Value::Integer(500)]),
                "COVERING INDEX idx_clips_idle (<expr><?)",
            ),
            ("retention oldest", plan(&t, RETENTION_OLDEST_SQL, &[Value::Integer(500)]), "COVERING INDEX idx_clips_idle"),
            ("retention totals", plan(&t, RETENTION_TOTALS_SQL, &[]), "COVERING INDEX idx_clips_idle"),
            ("purge", plan(&t, PURGE_SQL, &[Value::Integer(5), Value::Integer(500)]), "idx_clips_deleted (deleted_at<?)"),
            ("delete recent", plan(&t, RECENT_SQL, &[Value::Integer(5), Value::Integer(500)]), "idx_clips_deleted"),
            ("hash lookup", plan(&t, "SELECT id FROM clips WHERE hash = ?1", &[Value::Text("x".into())]), "sqlite_autoindex_clips"),
        ];
        for (name, p, needle) in &cases {
            eprintln!("plan {name}: {p:?}");
            assert!(!full_scan(p), "{name}: full scan of clips: {p:?}");
            assert!(uses(p, needle), "{name}: expected {needle:?} in {p:?}");
        }
        // Keyset pages need no sort in the default feed, the single-kind / folder / frequent pills and
        // both parts of a search by short words.
        let sorted = ["recent+cursor", "kind+cursor", "folder+cursor", "frequent+cursor", "search: named+cursor", "search: the rest"];
        for (name, p, _) in cases.iter().filter(|c| sorted.contains(&c.0)) {
            assert!(!uses(p, "TEMP B-TREE"), "{name}: unexpected sort: {p:?}");
        }
    }
}
