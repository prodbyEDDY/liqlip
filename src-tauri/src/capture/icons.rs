//! Source-app icons: one 64×64 PNG per exe, extracted once and cached in memory (the store
//! keeps a copy per app via `Store::set_app_icon`). Port of Liquid Tools
//! `screenshot/mod.rs::app_icon_from_exe` (HICON → `GetIconInfo` → `GetDIBits` → RGBA, the
//! AND mask as alpha when the colour bitmap has none), with a sized extraction first:
//! - https://learn.microsoft.com/windows/win32/api/shlobj_core/nf-shlobj_core-shdefextracticonw
//!   (`nIconSize` LOWORD = 64; the caller destroys the icon);
//! - fallback https://learn.microsoft.com/windows/win32/api/shellapi/nf-shellapi-shgetfileinfow
//!   (`SHGFI_ICON | SHGFI_LARGEICON`; COM must be initialized on the calling thread);
//! - https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-geticoninfo (the caller
//!   deletes both bitmaps), https://learn.microsoft.com/windows/win32/api/wingdi/nf-wingdi-getdibits.
//! Every GDI object / icon / COM init is released on every path.

#[cfg(windows)]
use super::icons_win::extract_png;
#[cfg(target_os = "macos")]
use crate::mac::icons::extract_png;
use base64::Engine;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Side of the stored icon PNG (crisp at 200 % for the 20–32 px glyphs of the UI).
pub const ICON_SIZE: u32 = 64;
const CACHE_MAX: usize = 512;

/// One extracted icon: the PNG (for `Store::set_app_icon`) and its data URL, encoded once.
pub struct IconData {
    pub png: Vec<u8>,
    pub data_url: String,
}

#[derive(Clone)]
enum Entry {
    /// Extraction queued on the background icon thread.
    Pending,
    /// Done; `None` = the exe has no usable icon (remembered: never extracted again).
    Ready(Option<Arc<IconData>>),
}

type Cache = Mutex<HashMap<String, Entry>>;

/// A path on Windows is the same in any case.
fn key_of(exe: &str) -> String {
    if cfg!(windows) { exe.to_lowercase() } else { exe.to_string() }
}

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Extract `key` (lower-cased path) and store the result; returns it.
fn extract_and_store(key: &str) -> Option<Arc<IconData>> {
    let data = extract_png(key).map(|png| {
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        Arc::new(IconData { png, data_url })
    });
    let mut c = cache().lock();
    if c.len() >= CACHE_MAX && !c.contains_key(key) {
        c.retain(|_, e| matches!(e, Entry::Pending)); // keep in-flight markers consistent
    }
    c.insert(key.to_string(), Entry::Ready(data.clone()));
    data
}

/// Background extraction for the non-blocking path: one long-lived thread, requests
/// de-duplicated by the `Pending` marker.
fn queue(key: String) {
    static TX: OnceLock<Option<Mutex<std::sync::mpsc::Sender<String>>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("liqlip-clip-icons".into())
            .spawn(move || {
                for key in rx {
                    let still_pending = matches!(cache().lock().get(&key), Some(Entry::Pending));
                    if still_pending && std::panic::catch_unwind(|| extract_and_store(&key)).is_err() {
                        cache().lock().insert(key, Entry::Ready(None));
                    }
                }
            })
            .ok()
            .map(|_| Mutex::new(tx))
    });
    let sent = tx.as_ref().is_some_and(|tx| tx.lock().send(key.clone()).is_ok());
    if !sent {
        // No background thread: drop the marker so a blocking caller can still extract.
        cache().lock().remove(&key);
    }
}

/// Icon of `exe` (full path), extracted on first use — **blocking** on a miss (capture worker,
/// `apps_running`). Never extracts the same exe twice once a result is cached.
pub fn icon_for(exe: &str) -> Option<Arc<IconData>> {
    let key = key_of(exe);
    if let Some(Entry::Ready(hit)) = cache().lock().get(&key) {
        return hit.clone();
    }
    extract_and_store(&key)
}

/// PNG icon of `exe` (blocking on a miss, see [`icon_for`]).
pub fn png_for(exe: &str) -> Option<Arc<IconData>> {
    icon_for(exe)
}

/// `data:image/png;base64,…` (blocking on a miss) — `RunningApp.iconUrl`.
pub fn data_url(exe: &str) -> Option<String> {
    icon_for(exe).map(|d| d.data_url.clone())
}

/// `data:image/png;base64,…` **without blocking**: a cache hit (a map lookup + a copy of the
/// pre-encoded URL), or `None` on a miss while the icon is extracted in the background — the
/// next call returns it. Used on the shelf summon path (`TargetInfo.iconUrl`).
pub fn data_url_cached(exe: &str) -> Option<String> {
    let key = key_of(exe);
    {
        let mut c = cache().lock();
        match c.get(&key) {
            Some(Entry::Ready(hit)) => return hit.as_ref().map(|d| d.data_url.clone()),
            Some(Entry::Pending) => return None,
            None => {
                c.insert(key.clone(), Entry::Pending);
            }
        }
    }
    queue(key);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_icon_is_a_64px_png_and_cached() {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let explorer = format!("{windir}\\explorer.exe");
        if !std::path::Path::new(&explorer).exists() {
            return;
        }
        let icon = png_for(&explorer).expect("explorer.exe has an icon");
        let d = super::super::imaging::decode(super::super::imaging::ImageSource::Png, &icon.png).unwrap();
        assert_eq!((d.width, d.height), (ICON_SIZE, ICON_SIZE));
        assert!(d.rgba.chunks(4).any(|p| p[3] > 0), "not fully transparent");
        let again = png_for(&explorer.to_uppercase()).unwrap();
        assert!(Arc::ptr_eq(&icon, &again), "served from the cache");
        assert!(data_url(&explorer).unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(data_url_cached(&explorer.to_lowercase()), Some(icon.data_url.clone()));
    }

    #[test]
    fn missing_exe_has_no_icon_and_is_remembered() {
        // SHGetFileInfoW may still return a generic icon for a non-existent .exe path; either
        // way the call must not fail hard and the result is cached.
        let missing = "c:\\definitely\\not\\here\\nothing.exe";
        let first = png_for(missing);
        // Remembered — the next call is served from the cache, not extracted again (checked by
        // the cache state, not by a stopwatch: FIX-04).
        assert!(matches!(cache().lock().get(missing), Some(Entry::Ready(_))));
        let second = png_for(&if cfg!(windows) { missing.to_uppercase() } else { missing.to_string() });
        match (&first, &second) {
            (Some(a), Some(b)) => assert!(Arc::ptr_eq(a, b), "served from the cache"),
            (None, None) => {}
            _ => panic!("the cached result changed"),
        }
    }

    /// The shelf summon path: never blocks on extraction; a miss queues it in the background
    /// and a later call returns the cached data URL. Proven without a stopwatch (FIX-04): a
    /// blocking call would have returned the icon of an exe that has one, the non-blocking
    /// call returns `None` and leaves a `Pending` marker (or, if the background thread was
    /// already done, a ready entry) behind.
    #[test]
    fn cached_data_url_never_blocks() {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        // charmap.exe: no other test touches it (`apps_running` may cache the icons of
        // running apps such as cmd.exe), so the first call here is a real miss.
        let exe = format!("{windir}\\System32\\charmap.exe").to_lowercase();
        if !std::path::Path::new(&exe).exists() {
            return;
        }
        let first = data_url_cached(&exe);
        assert!(first.is_none(), "first call is a miss, answered at once");
        assert!(cache().lock().get(&exe).is_some(), "queued for the background thread");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut got = None;
        while got.is_none() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(10));
            got = data_url_cached(&exe);
        }
        let url = got.expect("extracted in the background");
        assert!(url.starts_with("data:image/png;base64,"));
        assert!(matches!(cache().lock().get(&exe), Some(Entry::Ready(Some(_)))), "a cache hit from now on");
        assert_eq!(data_url_cached(&exe), Some(url));

        // A file without an icon: the failure is cached too, no re-extraction.
        let missing = "c:\\definitely\\not\\here\\summon-target.exe";
        assert_eq!(data_url_cached(missing), None);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while matches!(cache().lock().get(missing), Some(Entry::Pending)) && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(matches!(cache().lock().get(missing), Some(Entry::Ready(_))));
    }
}
