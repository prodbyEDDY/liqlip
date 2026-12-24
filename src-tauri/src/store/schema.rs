//! Opening `liqlip.db`: pragmas, the `liq_icontains` SQL function, migrations by
//! `PRAGMA user_version`, and recovery from a corrupt file (ARCHITECTURE §4.2).
//!
//! References: https://sqlite.org/pragma.html (auto_vacuum, journal_mode, synchronous,
//! secure_delete, journal_size_limit, optimize, quick_check, user_version),
//! https://sqlite.org/fts5.html §4.4.3 (external content + triggers), §4.3.5 (trigram),
//! §6.11 ('secure-delete'), https://sqlite.org/lang_createtrigger.html (`UPDATE OF`),
//! https://sqlite.org/autoinc.html (AUTOINCREMENT never reuses rowids),
//! https://sqlite.org/partialindex.html (partial-index usability rules).

use super::media::Paths;
use crate::logx;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode};
use std::path::Path;
use std::time::Duration;

/// Current schema version (`PRAGMA user_version`).
pub(crate) const VERSION: i64 = 2;

/// FTS sync triggers for `clips` (fts5.html §4.4.3). `UPDATE OF` keeps feed bumps
/// (`copied_at`, counters, flags) from re-tokenising the text. Kept separate so
/// `clear('all')` can drop/re-create the delete trigger around a bulk `DELETE`.
pub(crate) const CLIPS_FTS_DELETE_TRIGGER: &str = "
CREATE TRIGGER clips_fts_ad AFTER DELETE ON clips BEGIN
  INSERT INTO clips_fts(clips_fts, rowid, title, text, ocr_text)
    VALUES ('delete', old.id, old.title, old.text, old.ocr_text);
END;";

/// Schema v1 — ARCHITECTURE §4.2 (authoritative copy; the doc mirrors it).
const V1: &str = "
CREATE TABLE apps (
  id        INTEGER PRIMARY KEY AUTOINCREMENT,
  exe       TEXT NOT NULL UNIQUE,
  name      TEXT NOT NULL,
  icon_path TEXT
);

CREATE TABLE folders (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
  position   REAL NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE clips (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  kind        TEXT NOT NULL,
  title       TEXT,
  preview     TEXT NOT NULL,
  text        TEXT,
  hash        TEXT NOT NULL UNIQUE,
  size        INTEGER NOT NULL DEFAULT 0,
  char_count  INTEGER, word_count INTEGER, line_count INTEGER,
  width       INTEGER, height INTEGER,
  file_count  INTEGER,
  app_id      INTEGER REFERENCES apps(id) ON DELETE SET NULL,
  created_at  INTEGER NOT NULL,
  copied_at   INTEGER NOT NULL,
  copy_count  INTEGER NOT NULL DEFAULT 1,
  used_at     INTEGER,
  use_count   INTEGER NOT NULL DEFAULT 0,
  favorite    INTEGER NOT NULL DEFAULT 0,
  fav_order   REAL,
  folder_id   INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  deleted_at  INTEGER,
  ocr_text    TEXT,
  ocr_state   INTEGER NOT NULL DEFAULT 0,
  meta        TEXT
);
-- Feed orders (§4.3) and filters (§9.3); every term of a partial index's WHERE is repeated
-- literally in the queries that use it. The planner does not treat a partial index's WHERE
-- as satisfied for covering purposes, so indexes that must cover a query carry the
-- filtered columns as trailing keys (always NULL / 0 there — a header byte each).
CREATE INDEX idx_clips_feed     ON clips(copied_at DESC, id DESC) WHERE deleted_at IS NULL;
-- favoritesFirst order; also the Favorites pill (favorite = 1 seek + small sort).
CREATE INDEX idx_clips_favfirst ON clips(favorite DESC, copied_at DESC, id DESC) WHERE deleted_at IS NULL;
-- Kind pills; covering for the per-kind counters.
CREATE INDEX idx_clips_kind     ON clips(kind, copied_at DESC, id DESC, deleted_at) WHERE deleted_at IS NULL;
-- Full (not partial): also serve the ON DELETE SET NULL foreign-key lookups.
CREATE INDEX idx_clips_folder   ON clips(folder_id, copied_at DESC, id DESC);
CREATE INDEX idx_clips_app      ON clips(app_id, copied_at DESC, id DESC);
-- Retention: exactly the deletable history, oldest first, covering (count, sum(size), ids);
-- the retention statements name it with INDEXED BY.
CREATE INDEX idx_clips_history  ON clips(copied_at, id, size, favorite, folder_id, deleted_at)
  WHERE deleted_at IS NULL AND favorite = 0 AND folder_id IS NULL;
-- Purge of soft-deleted rows; delete-recent over soft-deleted rows.
CREATE INDEX idx_clips_deleted  ON clips(deleted_at, copied_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE clip_formats (
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  format  TEXT NOT NULL,
  data    BLOB,
  path    TEXT,
  size    INTEGER NOT NULL,
  PRIMARY KEY (clip_id, format)
);

CREATE TABLE snippets (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT NOT NULL,
  body       TEXT NOT NULL,
  keyword    TEXT UNIQUE,
  position   REAL NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  use_count  INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_snippets_position ON snippets(position, id);

CREATE VIRTUAL TABLE clips_fts USING fts5(
  title, text, ocr_text, content='clips', content_rowid='id', tokenize='trigram'
);
INSERT INTO clips_fts(clips_fts, rank) VALUES ('secure-delete', 1);
CREATE TRIGGER clips_fts_ai AFTER INSERT ON clips BEGIN
  INSERT INTO clips_fts(rowid, title, text, ocr_text)
    VALUES (new.id, new.title, new.text, new.ocr_text);
END;
CREATE TRIGGER clips_fts_ad AFTER DELETE ON clips BEGIN
  INSERT INTO clips_fts(clips_fts, rowid, title, text, ocr_text)
    VALUES ('delete', old.id, old.title, old.text, old.ocr_text);
END;
CREATE TRIGGER clips_fts_au AFTER UPDATE OF title, text, ocr_text ON clips BEGIN
  INSERT INTO clips_fts(clips_fts, rowid, title, text, ocr_text)
    VALUES ('delete', old.id, old.title, old.text, old.ocr_text);
  INSERT INTO clips_fts(rowid, title, text, ocr_text)
    VALUES (new.id, new.title, new.text, new.ocr_text);
END;

CREATE VIRTUAL TABLE snippets_fts USING fts5(
  name, body, content='snippets', content_rowid='id', tokenize='trigram'
);
INSERT INTO snippets_fts(snippets_fts, rank) VALUES ('secure-delete', 1);
CREATE TRIGGER snippets_fts_ai AFTER INSERT ON snippets BEGIN
  INSERT INTO snippets_fts(rowid, name, body) VALUES (new.id, new.name, new.body);
END;
CREATE TRIGGER snippets_fts_ad AFTER DELETE ON snippets BEGIN
  INSERT INTO snippets_fts(snippets_fts, rowid, name, body)
    VALUES ('delete', old.id, old.name, old.body);
END;
CREATE TRIGGER snippets_fts_au AFTER UPDATE OF name, body ON snippets BEGIN
  INSERT INTO snippets_fts(snippets_fts, rowid, name, body)
    VALUES ('delete', old.id, old.name, old.body);
  INSERT INTO snippets_fts(rowid, name, body) VALUES (new.id, new.name, new.body);
END;

PRAGMA user_version = 1;
";

/// Schema v2 (W6-A, ARCHITECTURE §18.5): the annotation document of a screenshot / an edited
/// image. `clips.kind` is a TEXT column without a CHECK, so the new kind `screenshot` needs no
/// table rebuild. `IF NOT EXISTS`: running the step twice is harmless (idempotent migration).
const V2: &str = "
CREATE TABLE IF NOT EXISTS shot_docs (
  clip_id    INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  doc        TEXT NOT NULL,
  has_base   INTEGER NOT NULL,
  saved_path TEXT,
  updated_at INTEGER NOT NULL
);
PRAGMA user_version = 2;
";

#[derive(Debug)]
pub(crate) enum OpenError {
    /// The file is not a usable database (move aside + recreate).
    Corrupt(String),
    /// Anything else (I/O, newer schema): start-up must fail rather than destroy data.
    Fatal(String),
}

impl OpenError {
    fn message(self) -> String {
        match self {
            OpenError::Corrupt(m) => format!("failed: database unusable: {m}"),
            OpenError::Fatal(m) => m,
        }
    }
}

impl From<rusqlite::Error> for OpenError {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error().map(|s| s.code) {
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => OpenError::Corrupt(e.to_string()),
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => OpenError::Fatal(format!("busy: {e}")),
            _ => OpenError::Fatal(format!("failed: {e}")),
        }
    }
}

/// Open `paths.db`; on corruption move it (and its media) aside and start fresh.
pub(crate) fn open_or_recover(paths: &Paths, now: i64) -> Result<rusqlite::Connection, String> {
    let marker = paths.check_marker();
    let verify = marker.exists();
    match open_db(&paths.db, verify) {
        Ok(conn) => {
            if verify {
                let _ = std::fs::remove_file(&marker);
            }
            Ok(conn)
        }
        Err(OpenError::Corrupt(why)) => {
            // `why` is a SQLite message (no user content).
            logx::warn("store", &format!("database unusable ({why}); moving it aside and recreating"));
            paths.quarantine(now)?;
            let _ = std::fs::remove_file(&marker);
            open_db(&paths.db, false).map_err(OpenError::message)
        }
        Err(e) => Err(e.message()),
    }
}

fn open_db(path: &Path, verify: bool) -> Result<Connection, OpenError> {
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_millis(3000))?;
    // Must precede the first CREATE TABLE (pragma.html#pragma_auto_vacuum); this also
    // reads page 1, so a non-database file fails here with SQLITE_NOTADB.
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
    if tables == 0 {
        conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL;")?;
    }
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") && !mode.eq_ignore_ascii_case("memory") {
        logx::warn("store", &format!("journal_mode is {mode}, not wal"));
    }
    // synchronous=NORMAL is durable-enough in WAL mode (a power loss may roll back the last
    // commits, never corrupt). secure_delete=FAST zeroes deleted content on b-tree pages at
    // no extra I/O; privacy actions switch to ON for their duration (lifecycle.rs).
    // journal_size_limit keeps the WAL from staying huge after a large transaction.
    // temp_store=MEMORY avoids temp-file I/O on sorts/FTS; cache_size=-8000 (8 MiB) keeps
    // hot feed/FTS/kind indexes resident instead of thrashing the 2 MiB default.
    conn.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA secure_delete = FAST;
         PRAGMA journal_size_limit = 16777216;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -8000;",
    )?;
    register_functions(&conn)?;
    if verify {
        let res: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if res != "ok" {
            return Err(OpenError::Corrupt("quick_check failed".into()));
        }
    }
    migrate(&mut conn, tables)?;
    additions(&conn)?;
    // Invariants of the manual orders: every favorite has a fav_order, every folder member a
    // folder_order (rows of an older build, or from before the column, have none).
    conn.execute(
        "UPDATE clips SET fav_order = id WHERE favorite = 1 AND fav_order IS NULL",
        [],
    )?;
    conn.execute(PLACE_IN_FOLDER_SQL, [])?;
    // Long-lived connection: recommended once at open (pragma.html#pragma_optimize).
    conn.execute_batch("PRAGMA optimize = 0x10002;")?;
    Ok(conn)
}

/// v1.2: a column and indexes added to schema v2 without bumping `user_version` — the previous
/// release still opens this database (it never reads them). Idempotent: every open.
const ADDITIONS: &str = "
-- `apps_list()`: GROUP BY app_id over live rows without main-table lookups.
CREATE INDEX IF NOT EXISTS idx_clips_app_live
  ON clips(app_id, deleted_at) WHERE deleted_at IS NULL AND app_id IS NOT NULL;
-- Manual order inside a folder.
CREATE INDEX IF NOT EXISTS idx_clips_folder_order
  ON clips(folder_id, folder_order, id, deleted_at) WHERE deleted_at IS NULL AND folder_id IS NOT NULL;
-- `filter.frequent` (feed.rs FREQUENT): the few records used again and again, most used first.
CREATE INDEX IF NOT EXISTS idx_clips_frequent
  ON clips((copy_count + use_count) DESC, copied_at DESC, id DESC, used_at, deleted_at)
  WHERE deleted_at IS NULL AND copy_count + use_count >= 3;
-- Records with a name of their own come first in a search (feed.rs).
CREATE INDEX IF NOT EXISTS idx_clips_named
  ON clips(copied_at DESC, id DESC) WHERE deleted_at IS NULL AND title IS NOT NULL;
-- Retention by the last copy OR paste (lifecycle.rs); idx_clips_history (v1, by the last copy)
-- stays for the previous release, whose statements name it.
CREATE INDEX IF NOT EXISTS idx_clips_idle
  ON clips(max(copied_at, coalesce(used_at, 0)), id, size, favorite, folder_id, deleted_at)
  WHERE deleted_at IS NULL AND favorite = 0 AND folder_id IS NULL;
";

fn additions(conn: &Connection) -> Result<(), OpenError> {
    let has: bool =
        conn.query_row("SELECT count(*) FROM pragma_table_info('clips') WHERE name = 'folder_order'", [], |r| r.get(0))?;
    if !has {
        conn.execute_batch("ALTER TABLE clips ADD COLUMN folder_order REAL;")?;
    }
    conn.execute_batch(ADDITIONS)?;
    Ok(())
}

/// Folder members without a place get one at the top of their folder, the newest copy first.
pub(crate) const PLACE_IN_FOLDER_SQL: &str = "UPDATE clips SET folder_order = n.pos FROM (
       SELECT c.id AS id,
              coalesce((SELECT min(m.folder_order) FROM clips m WHERE m.folder_id = c.folder_id), 1)
                - row_number() OVER (PARTITION BY c.folder_id ORDER BY c.copied_at, c.id) AS pos
       FROM clips c WHERE c.folder_id IS NOT NULL AND c.folder_order IS NULL
     ) n WHERE clips.id = n.id";

fn migrate(conn: &mut Connection, tables: i64) -> Result<(), OpenError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > VERSION {
        return Err(OpenError::Fatal(format!(
            "failed: database schema v{version} is newer than this build (v{VERSION})"
        )));
    }
    if version == 0 && tables > 0 {
        // Some other SQLite file sits at our path: not ours, never overwrite it in place.
        return Err(OpenError::Corrupt("unknown schema".into()));
    }
    if version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(V1)?;
        tx.commit()?;
        logx::warn("store", "created schema v1");
    }
    // One step per version, each in its own transaction (a crash between steps resumes at the
    // next open from the version that was committed).
    if version < 2 {
        let tx = conn.transaction()?;
        tx.execute_batch(V2)?;
        tx.commit()?;
        logx::warn("store", "migrated schema to v2");
    }
    Ok(())
}

/// `liq_icontains(haystack, needle)` — Unicode case-insensitive substring test. SQLite's
/// own LIKE/lower() fold ASCII only (lang_expr.html), which would break 1–2 character
/// Cyrillic searches (the trigram index can't serve them, fts5.html §4.3.5).
fn register_functions(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_scalar_function(
        "liq_icontains",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let (ValueRef::Text(hay), ValueRef::Text(needle)) = (ctx.get_raw(0), ctx.get_raw(1)) else {
                return Ok(false);
            };
            match (std::str::from_utf8(hay), std::str::from_utf8(needle)) {
                (Ok(h), Ok(n)) => Ok(icontains(h, n)),
                _ => Ok(icontains(&String::from_utf8_lossy(hay), &String::from_utf8_lossy(needle))),
            }
        },
    )
}

/// ё → е in lower-cased text: the two are one letter for the search.
pub(crate) fn fold_yo(lower: &str) -> String {
    if lower.contains('ё') {
        lower.replace('ё', "е")
    } else {
        lower.to_string()
    }
}

/// Single-char search fold (lowercase + `ё` → `е`). Fast-paths ASCII and Cyrillic `А..Я`/`а..я`
/// without table lookup; returns `None` only for rare 1-to-many Unicode lowercase expansions
/// (e.g. Turkish `İ` → `i\u{307}`), which fall back to the allocating implementation.
#[inline]
fn fold_char(c: char) -> Option<char> {
    let u = c as u32;
    if u < 128 {
        let b = u as u8;
        return Some(if b >= b'A' && b <= b'Z' { (b + 32) as char } else { c });
    }
    if u >= 0x0430 && u <= 0x044F {
        return Some(c);
    }
    if u >= 0x0410 && u <= 0x042F {
        // SAFETY: U+0410..=U+042F + 32 = U+0430..=U+044F (valid Unicode scalars).
        return char::from_u32(u + 32);
    }
    if u == 0x0451 || u == 0x0401 {
        return Some('е');
    }
    let mut it = c.to_lowercase();
    let first = it.next()?;
    if it.next().is_none() {
        Some(if first == 'ё' { 'е' } else { first })
    } else {
        None
    }
}

fn icontains_slow(hay: &str, needle: &str) -> bool {
    fold_yo(&hay.to_lowercase()).contains(&fold_yo(&needle.to_lowercase()))
}

/// Pure ASCII case-insensitive byte scan. Valid on arbitrary UTF-8 because ASCII bytes (< 0x80)
/// never occur inside multi-byte UTF-8 sequences. Caller guarantees no non-ASCII char in `hay`
/// can lowercase to a char in `needle` (i.e. `hay.is_ascii()` or `needle` has no `i`/`k`).
#[inline]
fn ascii_icontains_bytes(hb: &[u8], nb: &[u8]) -> bool {
    let nlen = nb.len();
    if nlen > hb.len() {
        return false;
    }
    let b0 = nb[0];
    let lo = if b0 >= b'A' && b0 <= b'Z' { b0 + 32 } else { b0 };
    let hi = if b0 >= b'a' && b0 <= b'z' { b0 - 32 } else { b0 };
    let limit = hb.len() - nlen;
    if nlen == 1 {
        return hb.iter().any(|&b| b == lo || b == hi);
    }
    let rest = &nb[1..];
    let mut i = 0;
    while i <= limit {
        let b = hb[i];
        if (b == lo || b == hi) && hb[i + 1..i + nlen].eq_ignore_ascii_case(rest) {
            return true;
        }
        i += 1;
    }
    false
}

/// Unicode-aware case-insensitive `contains`, е ≡ ё. Allocation-free on the hot path
/// (ASCII and short/1-to-1 Unicode needles such as 1–2 char Latin or Cyrillic searches).
pub(crate) fn icontains(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if hay.is_empty() {
        return false;
    }
    // ASCII needle fast path: only U+0130 (`İ` → `i\u{307}`) and U+212A (`K` → `k`) in all of
    // Unicode lowercase to an ASCII byte, so any ASCII needle without `i`/`k` (or any ASCII
    // haystack) can scan UTF-8 bytes directly without decoding or allocating.
    if needle.is_ascii() {
        let nb = needle.as_bytes();
        let has_ik = nb.iter().any(|&b| matches!(b, b'i' | b'I' | b'k' | b'K'));
        if !has_ik || hay.is_ascii() {
            return ascii_icontains_bytes(hay.as_bytes(), nb);
        }
    }
    // Fold short 1-to-1 Unicode needles onto the stack (covers every 1–2 char search without
    // heap allocation). Rare multi-char expansions or > 32-char needles fall back cleanly.
    let mut folded = ['\0'; 32];
    let mut nlen = 0usize;
    for nc in needle.chars() {
        if nlen >= folded.len() {
            return icontains_slow(hay, needle);
        }
        let Some(fc) = fold_char(nc) else {
            return icontains_slow(hay, needle);
        };
        folded[nlen] = fc;
        nlen += 1;
    }
    let first = folded[0];
    let rest = &folded[1..nlen];
    // Fast byte-skip when the first folded char is Russian Cyrillic (`а..=я`): every uppercase/
    // lowercase Russian Cyrillic letter is a 2-byte UTF-8 sequence starting with 0xD0 or 0xD1.
    // Skip pure ASCII bytes (< 0x80) directly without UTF-8 decoding.
    let first_u = first as u32;
    if first_u >= 0x0430 && first_u <= 0x044F {
        let hb = hay.as_bytes();
        let mut i = 0;
        let len = hb.len();
        while i < len {
            let b = hb[i];
            if b < 0x80 {
                i += 1;
                continue;
            }
            // Fast 2-byte Cyrillic decode (0xD0 / 0xD1).
            if (b == 0xD0 || b == 0xD1) && i + 1 < len {
                let cp = (((b & 0x1F) as u32) << 6) | ((hb[i + 1] & 0x3F) as u32);
                let fc = if cp >= 0x0430 && cp <= 0x044F {
                    cp
                } else if cp >= 0x0410 && cp <= 0x042F {
                    cp + 32
                } else if cp == 0x0451 || cp == 0x0401 {
                    0x0435
                } else {
                    0
                };
                if fc != 0 {
                    if fc == first_u {
                        if rest.is_empty() {
                            return true;
                        }
                        if match_rest(&hay[i + 2..], rest).unwrap_or_else(|| icontains_slow(hay, needle)) {
                            return true;
                        }
                    }
                    i += 2;
                    continue;
                }
            }
            // Any other non-ASCII char: decode char and handle rare multi-char fallback.
            let ch = hay[i..].chars().next().unwrap();
            let Some(fc) = fold_char(ch) else {
                return icontains_slow(hay, needle);
            };
            let next_i = i + ch.len_utf8();
            if fc == first {
                if rest.is_empty() {
                    return true;
                }
                if match_rest(&hay[next_i..], rest).unwrap_or_else(|| icontains_slow(hay, needle)) {
                    return true;
                }
            }
            i = next_i;
        }
        return false;
    }
    for (idx, hc) in hay.char_indices() {
        let Some(fc) = fold_char(hc) else {
            return icontains_slow(hay, needle);
        };
        if fc != first {
            continue;
        }
        if rest.is_empty() {
            return true;
        }
        match match_rest(&hay[idx + hc.len_utf8()..], rest) {
            Some(true) => return true,
            Some(false) => {}
            None => return icontains_slow(hay, needle),
        }
    }
    false
}

/// Match `rest` (already folded) against the start of `tail`. `None` signals a rare 1-to-many
/// lowercase expansion in `tail` requiring fallback to `icontains_slow`.
#[inline]
fn match_rest(tail: &str, rest: &[char]) -> Option<bool> {
    let mut hit = tail.chars();
    for &want in rest {
        let Some(next_c) = hit.next() else {
            return Some(false);
        };
        let next_f = fold_char(next_c)?;
        if next_f != want {
            return Some(false);
        }
    }
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::super::testutil::TestStore;
    use super::*;

    #[test]
    fn fresh_database_has_schema_and_pragmas() {
        let t = TestStore::new();
        let c = t.lock();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, VERSION);
        let av: i64 = c.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
        assert_eq!(av, 2, "auto_vacuum must be INCREMENTAL");
        let jm: String = c.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(jm, "wal");
        let fk: i64 = c.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);
        let sd: i64 = c.query_row("PRAGMA secure_delete", [], |r| r.get(0)).unwrap();
        assert_eq!(sd, 2, "secure_delete must be FAST");
        let ts: i64 = c.query_row("PRAGMA temp_store", [], |r| r.get(0)).unwrap();
        assert_eq!(ts, 2, "temp_store must be MEMORY");
        let cs: i64 = c.query_row("PRAGMA cache_size", [], |r| r.get(0)).unwrap();
        assert_eq!(cs, -8000, "cache_size must be 8 MiB");
        let fts_sd: String = c
            .query_row("SELECT v FROM clips_fts_config WHERE k = 'secure-delete'", [], |r| r.get::<_, i64>(0).map(|v| v.to_string()))
            .unwrap();
        assert_eq!(fts_sd, "1");
    }

    #[test]
    fn reopen_keeps_data_and_version() {
        let t = TestStore::new();
        let id = t.add_text("persist me", 1_000);
        let dir = t.dir().to_path_buf();
        let t2 = t.reopen();
        assert_eq!(t2.dir(), dir.as_path());
        let c = t2.lock();
        let n: i64 = c.query_row("SELECT count(*) FROM clips WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn garbage_file_is_moved_aside_and_recreated() {
        let t = TestStore::empty_dir();
        std::fs::write(t.dir().join("liqlip.db"), vec![0x42u8; 8192]).unwrap();
        std::fs::create_dir_all(t.dir().join("media")).unwrap();
        std::fs::write(t.dir().join("media").join("7.png"), b"old").unwrap();
        let t = t.open();
        let names: Vec<String> = std::fs::read_dir(t.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().any(|n| n.starts_with("liqlip.db.corrupt-")), "{names:?}");
        assert!(names.iter().any(|n| n.starts_with("media.corrupt-")), "{names:?}");
        assert!(!t.dir().join("media").join("7.png").exists(), "stale media must not be reused");
        let c = t.lock();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, VERSION);
    }

    #[test]
    fn foreign_sqlite_file_is_not_overwritten_in_place() {
        let t = TestStore::empty_dir();
        {
            let c = Connection::open(t.dir().join("liqlip.db")).unwrap();
            c.execute_batch("CREATE TABLE other (x); INSERT INTO other VALUES (1);").unwrap();
        }
        let t = t.open();
        let names: Vec<String> = std::fs::read_dir(t.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().any(|n| n.starts_with("liqlip.db.corrupt-")), "{names:?}");
    }

    #[test]
    fn newer_schema_refuses_to_open() {
        let t = TestStore::empty_dir();
        {
            let c = Connection::open(t.dir().join("liqlip.db")).unwrap();
            c.execute_batch("CREATE TABLE x (y); PRAGMA user_version = 99;").unwrap();
        }
        let err = t.try_open().err().expect("must fail");
        assert!(err.starts_with("failed:") && err.contains("newer"), "{err}");
        assert!(t.dir().join("liqlip.db").exists(), "a newer database must stay in place");
    }

    #[test]
    fn check_marker_triggers_quick_check_and_is_removed() {
        let t = TestStore::new();
        let t = t.close();
        std::fs::write(t.dir().join("liqlip.db.check"), b"").unwrap();
        let t = t.open();
        assert!(!t.dir().join("liqlip.db.check").exists());
    }

    /// W6-A: a v1 database (Liqlip 1.0) is migrated to v2 at open, keeps its records, and the
    /// step is idempotent.
    #[test]
    fn v1_database_migrates_to_v2() {
        let t = TestStore::empty_dir();
        {
            let c = Connection::open(t.dir().join("liqlip.db")).unwrap();
            c.execute_batch(V1).unwrap();
            c.execute(
                "INSERT INTO clips (kind, preview, text, hash, created_at, copied_at) VALUES ('text', 'old', 'old', 'h1', 1, 1)",
                [],
            )
            .unwrap();
        }
        let t = t.open();
        {
            let c = t.lock();
            let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            assert_eq!(v, 2);
            let docs: i64 = c.query_row("SELECT count(*) FROM shot_docs", [], |r| r.get(0)).unwrap();
            assert_eq!(docs, 0);
            let clips: i64 = c.query_row("SELECT count(*) FROM clips", [], |r| r.get(0)).unwrap();
            assert_eq!(clips, 1, "records survive the migration");
            c.execute_batch(V2).unwrap(); // a second run changes nothing
        }
        let t = t.reopen();
        let v: i64 = t.lock().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 2);
    }

    /// v1.2: a database of the previous release gets the manual folder order — the one its folders
    /// were shown in (newest copy first) — and stays readable for that release.
    #[test]
    fn folders_of_an_older_build_keep_their_visible_order() {
        let t = TestStore::empty_dir();
        {
            let c = Connection::open(t.dir().join("liqlip.db")).unwrap();
            c.execute_batch(V1).unwrap();
            c.execute_batch(V2).unwrap();
            c.execute_batch(
                "INSERT INTO folders (id, name, position, created_at) VALUES (1, 'A', 1, 1), (2, 'B', 2, 1);
                 INSERT INTO clips (id, kind, preview, text, hash, created_at, copied_at, folder_id) VALUES
                   (1, 'text', 'a', 'a', 'h1', 1, 10, 1), (2, 'text', 'b', 'b', 'h2', 1, 30, 1),
                   (3, 'text', 'c', 'c', 'h3', 1, 20, 1), (4, 'text', 'd', 'd', 'h4', 1, 99, 2),
                   (5, 'text', 'e', 'e', 'h5', 1, 50, NULL);",
            )
            .unwrap();
        }
        let order = |t: &TestStore| -> Vec<i64> {
            let c = t.lock();
            let mut st = c.prepare("SELECT id FROM clips WHERE folder_id = 1 ORDER BY folder_order, id").unwrap();
            st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        let t = t.open();
        assert_eq!(order(&t), vec![2, 3, 1]);
        let (v, stray): (i64, i64) = {
            let c = t.lock();
            let v = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            (v, c.query_row("SELECT count(*) FROM clips WHERE folder_id IS NULL AND folder_order IS NOT NULL", [], |r| r.get(0)).unwrap())
        };
        assert_eq!((v, stray), (2, 0), "no version bump, nothing outside folders");
        // The older build adds a record to the folder (it knows no order), then this one runs again.
        t.lock().execute("UPDATE clips SET folder_id = 1 WHERE id = 5", []).unwrap();
        assert_eq!(order(&t.reopen()), vec![5, 2, 3, 1], "on top; the others stay");
    }

    #[test]
    fn icontains_is_unicode_aware() {
        let cases = [
            ("Привет, Мир", "мир", true),
            ("ЁЖИК", "ёж", true),
            ("ЁЖИК", "еж", true),
            ("ежик", "ЁЖ", true),
            ("Отчёт за четверг", "от", true),
            ("Отчёт за четверг", "zq", false),
            ("Hello", "LL", true),
            ("aaab", "aab", true),
            ("abc", "abd", false),
            ("x", "", true),
            ("", "x", false),
            ("İstanbul", "i\u{307}s", true),
            ("straße", "STRASSE", false),
            ("Їжак", "їж", true),
            ("a🙂b", "🙂", true),
        ];
        for (hay, needle, want) in cases {
            assert_eq!(icontains(hay, needle), want, "icontains({hay:?}, {needle:?})");
            assert_eq!(icontains(hay, needle), icontains_slow(hay, needle), "parity({hay:?}, {needle:?})");
        }
        // Exhaustively verify our Unicode fast-path invariants across every Unicode scalar:
        // 1. Only U+0130 (`İ`) and U+212A (`K`) lowercase to an ASCII char outside ASCII.
        // 2. No non-Russian char lowercases to Russian `а..=я` (except `Ё`/`ё` → `е`).
        for u in 128u32..=0x10FFFF {
            let Some(c) = char::from_u32(u) else { continue };
            for lc in c.to_lowercase() {
                if lc.is_ascii() {
                    assert!(matches!(lc, 'i' | 'k'), "unexpected non-ASCII -> ASCII fold: U+{u:04X} -> {lc:?}");
                }
                if ('а'..='я').contains(&lc) {
                    assert!(
                        ('а'..='я').contains(&c) || ('А'..='Я').contains(&c),
                        "unexpected fold to Cyrillic: U+{u:04X} -> {lc:?}"
                    );
                }
            }
        }
    }
}
