//! Model files on disk (docs/dictation.md §4), under `%APPDATA%\com.liqlip.app\models\`:
//!
//! - `<id>\` + `.complete` — ready. The folder appears in one rename, so a half-written model
//!   can never look ready;
//! - `<id>.partial\` — downloading or paused (`download.rs`);
//! - `<id>\` + `.delete` — was deleted while something still held a file; removed at the next
//!   start.
//!
//! A model already installed by Liquid Tools is hard-linked, not downloaded. Its files are
//! only ever read: ours are unlinked, never written to.

use super::catalog::{self, Entry, RemoteFile};
use super::download::{self, Control, Fail};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager};
#[cfg(windows)]
use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};

const READY: &str = ".complete";
const DELETED: &str = ".delete";
/// Content of `.complete` when the weights came from Liquid Tools.
const REUSED: &str = "liquid-tools";
/// Smaller files (vocabulary, mel filters) say nothing about where a model came from.
const WEIGHTS: u64 = 1 << 20;

/// The directory of a complete, verified model; `None` when it is not downloaded.
pub fn ready_dir(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let root = models_root(app)?;
    let entry = catalog::find(id)?;
    is_ready(&root, entry).then(|| root.join(id))
}

pub fn models_root(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("models"))
}

pub fn liquid_tools_models(app: &AppHandle) -> Option<PathBuf> {
    app.path().data_dir().ok().map(|d| d.join("com.liquidtools.app").join("models"))
}

pub fn partial_dir(root: &Path, id: &str) -> PathBuf {
    root.join(format!("{id}.partial"))
}

/// Marked complete and nobody has removed a file since.
pub fn is_ready(root: &Path, entry: &Entry) -> bool {
    let dir = root.join(entry.id);
    dir.join(READY).is_file() && entry.files.iter().all(|f| dir.join(f.name).is_file())
}

pub fn is_reused(root: &Path, id: &str) -> bool {
    std::fs::read_to_string(root.join(id).join(READY)).is_ok_and(|s| s == REUSED)
}

pub fn len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Bytes of an unfinished download already on disk.
pub fn received(partial: &Path, files: &[RemoteFile]) -> u64 {
    files.iter().map(|f| len(&partial.join(f.name)).min(f.size)).sum()
}

#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    let mut free = 0u64;
    // SAFETY: the path outlives the call and `free` is a valid out pointer.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man3/statvfs.3.html
#[cfg(not(windows))]
pub fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: a NUL-terminated path and an out-structure that is plain data.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut s) == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
}

/// An antivirus (or the search indexer) opens fresh files for a moment, and Windows refuses to
/// rename or delete them meanwhile: retry "access denied" and "in use" for about four seconds.
pub fn patiently<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = Duration::from_millis(20);
    loop {
        match f() {
            // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_DIR_NOT_EMPTY
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145)) && wait < Duration::from_secs(3) => {
                std::thread::sleep(wait);
                wait *= 2;
            }
            r => return r,
        }
    }
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    patiently(|| match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    })
}

/// Take the files Liquid Tools already has. `true`: all the weights came from there.
pub fn reuse(liquid_tools: &Path, entry: &Entry, partial: &Path, control: &Control, on: &mut dyn FnMut(u64, bool)) -> Result<bool, Fail> {
    let mut found = Vec::new();
    installed_files(liquid_tools, 3, &mut found);
    let mut done = 0;
    let mut weights = !found.is_empty();
    for f in entry.files {
        let path = partial.join(f.name);
        if download::is_verified(&path, f.size) {
            done += f.size;
            continue;
        }
        let mut linked = false;
        for (source, _) in found.iter().filter(|(_, size)| *size == f.size) {
            let mut hasher = Sha256::new();
            match download::hash_into(source, &mut hasher, control, &mut |n| on(done + n, true)) {
                Err(stop @ (Fail::Paused | Fail::Cancelled)) => return Err(stop),
                Err(_) => continue,
                Ok(()) if download::hex(hasher) != f.sha256 => continue,
                Ok(()) => {}
            }
            if link(source, &path).is_ok() {
                linked = true;
                break;
            }
        }
        if linked {
            done += f.size;
            on(done, false);
        } else if f.size >= WEIGHTS {
            weights = false;
        }
    }
    Ok(weights)
}

/// Files of the finished models (`.complete` next to them) with their sizes.
fn installed_files(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, u64)>) {
    let ready = dir.join(READY).is_file();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.metadata() {
            Ok(m) if m.is_dir() && depth > 0 => installed_files(&e.path(), depth - 1, out),
            Ok(m) if m.is_file() && ready => out.push((e.path(), m.len())),
            _ => {}
        }
    }
}

/// Hard link, or a copy when the folders are on different volumes.
fn link(source: &Path, path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        patiently(|| std::fs::remove_file(path))?;
    }
    if std::fs::hard_link(source, path).is_err() {
        std::fs::copy(source, path)?;
    }
    std::fs::write(download::mark_of(path), b"")
}

/// Every file is verified: turn the partial folder into the model.
pub fn finish(root: &Path, entry: &Entry, reused: bool) -> io::Result<()> {
    let partial = partial_dir(root, entry.id);
    for f in entry.files {
        let _ = std::fs::remove_file(download::mark_of(&partial.join(f.name)));
    }
    std::fs::write(partial.join(READY), if reused { REUSED } else { "" })?;
    let dir = root.join(entry.id);
    remove_dir(&dir)?;
    patiently(|| std::fs::rename(&partial, &dir))
}

pub fn remove_partial(root: &Path, id: &str) -> io::Result<()> {
    remove_dir(&partial_dir(root, id))
}

/// Delete a model. It stops being ready at once even if a file is still held by someone; the
/// rest then goes at the next start (`sweep`).
pub fn remove(root: &Path, id: &str) -> io::Result<()> {
    let dir = root.join(id);
    if !dir.exists() {
        return Ok(());
    }
    patiently(|| match std::fs::remove_file(dir.join(READY)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    })?;
    if let Err(e) = remove_dir(&dir) {
        crate::logx::warn("models", &format!("{id}: files are in use, deleting at the next start ({:?})", e.raw_os_error()));
        std::fs::write(dir.join(DELETED), b"")?;
    }
    Ok(())
}

/// Finish the deletions that had to wait. Run once, before any model is loaded.
pub fn sweep(root: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if e.path().join(DELETED).is_file() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
