//! The API keys, one per service, so that changing the service loses none. Each is a DPAPI blob in the data folder, readable only by this Windows
//! account on this computer; on a Mac an item of the login Keychain. The key itself never leaves this module except into the request
//! header; the UI gets `present` + the last four characters. Backups (`import/backup.rs`) write
//! a fixed list of files, and these are not on it.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::model::{ApiKeyStatus, PolishProvider};
#[cfg(windows)]
use crate::fsx;
use crate::logx;

/// Also the account of the Keychain item. Do not rename: people have keys saved under these names.
fn file(provider: PolishProvider) -> &'static str {
    match provider {
        PolishProvider::Anthropic => "anthropic.key",
        PolishProvider::Openai => "openai.key",
        PolishProvider::Gemini => "gemini.key",
        PolishProvider::Deepseek => "deepseek.key",
        PolishProvider::Openrouter => "openrouter.key",
    }
}

fn path(app: &AppHandle, provider: PolishProvider) -> Result<PathBuf, String> {
    app.path().app_data_dir().map(|d| d.join(file(provider))).map_err(|e| format!("failed: {e}"))
}

pub fn get(app: &AppHandle, provider: PolishProvider) -> Option<String> {
    read(&path(app, provider).ok()?)
}

pub fn status(app: &AppHandle, provider: PolishProvider) -> ApiKeyStatus {
    status_of(get(app, provider).as_deref())
}

pub fn set(app: &AppHandle, provider: PolishProvider, key: &str) -> Result<ApiKeyStatus, String> {
    let key = normalize(key)?;
    write(&path(app, provider)?, key)?;
    Ok(status_of(Some(key)))
}

pub fn clear(app: &AppHandle, provider: PolishProvider) -> Result<(), String> {
    remove(&path(app, provider)?)
}

/// Soft check: the prefix is the service's business. Only what cannot be a header value or is
/// clearly not a key is refused. The error never quotes the input.
fn normalize(key: &str) -> Result<&str, String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 4096 || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err("invalid: key".into());
    }
    Ok(key)
}

fn status_of(key: Option<&str>) -> ApiKeyStatus {
    let hint = match key {
        Some(k) if k.len() > 8 => k[k.len() - 4..].to_string(), // ASCII by `normalize`
        _ => String::new(),
    };
    ApiKeyStatus { present: key.is_some(), hint }
}

#[cfg(windows)]
fn read(path: &Path) -> Option<String> {
    let blob = std::fs::read(path).ok()?;
    let plain = match unprotect(&blob) {
        Ok(p) => p,
        Err(e) => {
            // Another account or computer, or a damaged file: the same as no key.
            logx::warn("dictation", &format!("the saved API key cannot be read: {e}"));
            return None;
        }
    };
    let key = String::from_utf8(plain).ok()?;
    normalize(&key).ok().map(str::to_string)
}

#[cfg(windows)]
fn write(path: &Path, key: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("failed: {e}"))?;
    }
    let blob = protect(key.as_bytes())?;
    fsx::write_atomic(path, &blob).map_err(|e| format!("failed: {e}"))
}

#[cfg(windows)]
fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("failed: {e}")),
        _ => Ok(()),
    }
}

// ── Keychain (macOS) ────────────────────────────────────────────────────────

/// The account of the item; the file path is only the name of the slot here.
#[cfg(target_os = "macos")]
const SERVICE: &str = "com.liqlip.app";

/// errSecItemNotFound (SecBase.h).
#[cfg(target_os = "macos")]
const NOT_FOUND: i32 = -25300;

#[cfg(target_os = "macos")]
fn account(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(target_os = "macos")]
fn read(path: &Path) -> Option<String> {
    let plain = match security_framework::passwords::get_generic_password(SERVICE, &account(path)) {
        Ok(p) => p,
        Err(e) if e.code() == NOT_FOUND => return None,
        Err(e) => {
            logx::warn("dictation", &format!("the saved API key cannot be read: {}", e.code()));
            return None;
        }
    };
    let key = String::from_utf8(plain).ok()?;
    normalize(&key).ok().map(str::to_string)
}

#[cfg(target_os = "macos")]
fn write(path: &Path, key: &str) -> Result<(), String> {
    security_framework::passwords::set_generic_password(SERVICE, &account(path), key.as_bytes()).map_err(|e| format!("failed: Keychain {}", e.code()))
}

#[cfg(target_os = "macos")]
fn remove(path: &Path) -> Result<(), String> {
    match security_framework::passwords::delete_generic_password(SERVICE, &account(path)) {
        Err(e) if e.code() != NOT_FOUND => Err(format!("failed: Keychain {}", e.code())),
        _ => Ok(()),
    }
}

// ── DPAPI ───────────────────────────────────────────────────────────────────

#[cfg(windows)]
fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` outlives the call, which only reads it; `out` is freed by `take`.
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            .map_err(|e| format!("failed: DPAPI {:#x}", e.code().0))?;
        Ok(take(out))
    }
}

#[cfg(windows)]
fn unprotect(blob: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: blob.len() as u32, pbData: blob.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            .map_err(|e| format!("failed: DPAPI {:#x}", e.code().0))?;
        Ok(take(out))
    }
}

/// Copy a DPAPI result and free it (the caller owns `pbData`, LocalFree).
#[cfg(windows)]
unsafe fn take(out: windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> Vec<u8> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    if out.pbData.is_null() {
        return Vec::new();
    }
    let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "test-key-not-real-0123456789-wxyz";

    #[cfg(windows)]
    #[test]
    fn saved_encrypted_and_read_back() {
        let dir = std::env::temp_dir().join(format!("liqlip-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join(file(PolishProvider::Anthropic));
        assert_eq!(read(&file), None);
        write(&file, KEY).unwrap();
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.windows(8).any(|w| KEY.as_bytes().windows(8).any(|k| k == w)), "plaintext on disk");
        assert_eq!(read(&file).as_deref(), Some(KEY));
        write(&file, "another-key-0000").unwrap();
        assert_eq!(read(&file).as_deref(), Some("another-key-0000"));
        std::fs::write(&file, b"garbage").unwrap();
        assert_eq!(read(&file), None);
        remove(&file).unwrap();
        remove(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn soft_format_check() {
        assert_eq!(normalize("  abc-123\n"), Ok("abc-123"));
        for bad in ["", "   ", "two words", "line\nbreak", "ключ"] {
            assert_eq!(normalize(bad), Err("invalid: key".into()), "{bad:?}");
        }
    }

    #[test]
    fn only_a_hint_leaves() {
        assert_eq!(status_of(None), ApiKeyStatus { present: false, hint: String::new() });
        assert_eq!(status_of(Some(KEY)), ApiKeyStatus { present: true, hint: "wxyz".into() });
        assert_eq!(status_of(Some("short")).hint, "");
    }
}
