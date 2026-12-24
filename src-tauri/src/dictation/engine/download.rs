//! Resumable, verified download of one model into its `<id>.partial` folder.
//!
//! Every file is appended as it arrives, so whatever stops the download (pause, a dropped
//! connection, a crash) leaves a prefix that the next run hashes and continues with `Range`.
//! A finished file gets a `<name>.verified` mark; a file that has one is never opened again —
//! it may be a hard link to a file of Liquid Tools (see `files::reuse`).

use super::catalog::RemoteFile;
use super::files;
use reqwest::blocking::{Client, Response};
use reqwest::header::{CONTENT_RANGE, RANGE, RETRY_AFTER};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// Free space that must remain after the download.
const RESERVE: u64 = 256 * 1024 * 1024;
/// Failures in a row without a single new byte before giving up (about two minutes).
const MAX_ATTEMPTS: u32 = 8;
const BACKOFF: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 1000 });
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// How long a server may ask to wait (`Retry-After`).
const MAX_RETRY_AFTER: Duration = Duration::from_secs(120);

/// What the user wants from a running download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Want {
    Run,
    Pause,
    Cancel,
}

pub struct Control(AtomicU8);

impl Control {
    pub fn new() -> Self {
        Self(AtomicU8::new(Want::Run as u8))
    }

    pub fn set(&self, want: Want) {
        self.0.store(want as u8, Ordering::Release);
    }

    pub fn get(&self) -> Want {
        match self.0.load(Ordering::Acquire) {
            0 => Want::Run,
            1 => Want::Pause,
            _ => Want::Cancel,
        }
    }

    fn check(&self) -> Result<(), Fail> {
        match self.get() {
            Want::Run => Ok(()),
            Want::Pause => Err(Fail::Paused),
            Want::Cancel => Err(Fail::Cancelled),
        }
    }

    fn sleep(&self, time: Duration) -> Result<(), Fail> {
        let until = Instant::now() + time;
        loop {
            self.check()?;
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Paused,
    Cancelled,
    DiskFull,
    Network,
    Checksum,
    Http(u16),
    Io,
}

impl Fail {
    /// `SttModel::error`.
    pub fn code(self) -> String {
        match self {
            Fail::Paused => "paused".into(),
            Fail::Cancelled => "cancelled".into(),
            Fail::DiskFull => "disk_full".into(),
            Fail::Network => "network".into(),
            Fail::Checksum => "checksum".into(),
            Fail::Http(status) => format!("http_{status}"),
            Fail::Io => "io".into(),
        }
    }
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        crate::logx::warn("models", &format!("file: {:?} (os {:?})", e.kind(), e.raw_os_error()));
        // StorageFull covers ERROR_DISK_FULL; a full quota is the same thing for the user.
        match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Fail::DiskFull,
            _ => Fail::Io,
        }
    }
}

/// `timeout` in a blocking client limits the wait for headers and each read, not the transfer.
pub fn client() -> Result<Client, Fail> {
    Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(25))
        .user_agent(concat!("Liqlip/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| Fail::Network)
}

/// Download what is missing. `on(received, verifying)` gets the bytes of the whole model.
pub fn fetch(client: &Client, list: &[RemoteFile], dir: &Path, control: &Control, on: &mut dyn FnMut(u64, bool)) -> Result<(), Fail> {
    std::fs::create_dir_all(dir)?;
    let missing = list.iter().map(|f| f.size).sum::<u64>() - files::received(dir, list);
    if files::free_space(dir).is_some_and(|free| free < missing + RESERVE) {
        return Err(Fail::DiskFull);
    }
    let mut before = 0;
    for file in list {
        fetch_file(client, file, dir, control, &mut |n, verifying| on(before + n, verifying))?;
        before += file.size;
    }
    Ok(())
}

pub fn mark_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".verified");
    name.into()
}

/// The file is complete and its hash has been checked.
pub fn is_verified(path: &Path, size: u64) -> bool {
    mark_of(path).is_file() && files::len(path) == size
}

fn fetch_file(client: &Client, f: &RemoteFile, dir: &Path, control: &Control, on: &mut dyn FnMut(u64, bool)) -> Result<(), Fail> {
    let path = dir.join(f.name);
    if is_verified(&path, f.size) {
        on(f.size, false);
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    remove(&mark_of(&path))?;

    let mut hasher = Sha256::new();
    let mut offset = files::len(&path);
    if offset > f.size {
        remove(&path)?;
        offset = 0;
    } else if offset > 0 {
        hash_into(&path, &mut hasher, control, &mut |n| on(n, true))?;
    }
    let mut resumed = offset > 0;
    loop {
        if offset < f.size {
            append(client, f, &path, &mut offset, &mut hasher, control, on)?;
        }
        if hex(std::mem::take(&mut hasher)) == f.sha256 {
            break;
        }
        // Unlink, never truncate: see the module comment.
        remove(&path)?;
        offset = 0;
        on(0, false);
        crate::logx::warn("models", &format!("checksum mismatch, resumed: {resumed}"));
        if !resumed {
            return Err(Fail::Checksum);
        }
        // The prefix on disk was damaged: one clean try.
        resumed = false;
    }
    File::create(mark_of(&path))?;
    on(f.size, false);
    Ok(())
}

/// Request the rest of the file until it is all here, retrying what may pass by itself.
fn append(
    client: &Client,
    f: &RemoteFile,
    path: &Path,
    offset: &mut u64,
    hasher: &mut Sha256,
    control: &Control,
    on: &mut dyn FnMut(u64, bool),
) -> Result<(), Fail> {
    // Not `append(true)`: such a handle may not truncate the file.
    let mut out = files::patiently(|| OpenOptions::new().create(true).write(true).truncate(false).open(path))?;
    out.seek(SeekFrom::Start(*offset))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut failures = 0u32;
    while *offset < f.size {
        control.check()?;
        let before = *offset;
        let mut request = client.get(f.url);
        if before > 0 {
            request = request.header(RANGE, format!("bytes={before}-"));
        }
        let mut wait = None;
        let reason = match request.send() {
            Err(_) => Fail::Network,
            Ok(mut response) => {
                let status = response.status().as_u16();
                let continues = status == 206 && range_start(&response) == Some(before);
                if status == 200 || status == 416 || (status == 206 && !continues) {
                    // The server ignored the range (or refuses it): start this file over.
                    if before > 0 {
                        out.set_len(0)?;
                        out.rewind()?;
                        *hasher = Sha256::new();
                        *offset = 0;
                        on(0, false);
                    }
                }
                if status == 200 || continues {
                    copy(&mut response, f.size, &mut out, &mut buf, offset, hasher, control, on)?;
                    Fail::Network
                } else if status == 206 || status == 416 {
                    Fail::Http(status)
                } else if status == 408 || status == 429 || status >= 500 {
                    wait = retry_after(&response);
                    Fail::Http(status)
                } else {
                    return Err(Fail::Http(status));
                }
            }
        };
        if *offset >= f.size {
            break;
        }
        failures = if *offset > before { 1 } else { failures + 1 };
        if failures > MAX_ATTEMPTS {
            return Err(reason);
        }
        control.sleep(wait.unwrap_or_else(|| (BACKOFF * 2u32.pow(failures - 1)).min(MAX_BACKOFF)))?;
    }
    // The model is renamed into place right after: its bytes must be on the disk by then.
    out.sync_data()?;
    Ok(())
}

/// Append the body until it ends, breaks or the file is complete.
#[allow(clippy::too_many_arguments)]
fn copy(
    response: &mut Response,
    size: u64,
    out: &mut File,
    buf: &mut [u8],
    offset: &mut u64,
    hasher: &mut Sha256,
    control: &Control,
    on: &mut dyn FnMut(u64, bool),
) -> Result<(), Fail> {
    while *offset < size {
        control.check()?;
        let room = (size - *offset).min(buf.len() as u64) as usize;
        let n = match response.read(&mut buf[..room]) {
            Ok(0) | Err(_) => return Ok(()),
            Ok(n) => n,
        };
        out.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        *offset += n as u64;
        on(*offset, false);
    }
    Ok(())
}

/// `Content-Range: bytes 100-199/200` → 100.
fn range_start(response: &Response) -> Option<u64> {
    let value = response.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    value.strip_prefix("bytes ")?.split('-').next()?.trim().parse().ok()
}

fn retry_after(response: &Response) -> Option<Duration> {
    let seconds = response.headers().get(RETRY_AFTER)?.to_str().ok()?.trim().parse().ok()?;
    Some(Duration::from_secs(seconds).min(MAX_RETRY_AFTER))
}

/// Feed a file to the hasher; `on` gets the bytes read so far.
pub fn hash_into(path: &Path, hasher: &mut Sha256, control: &Control, on: &mut dyn FnMut(u64)) -> Result<(), Fail> {
    let mut file = files::patiently(|| File::open(path))?;
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0;
    loop {
        control.check()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        hasher.update(&buf[..n]);
        total += n as u64;
        on(total);
    }
}

pub fn hex(hasher: Sha256) -> String {
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn remove(path: &Path) -> io::Result<()> {
    files::patiently(|| match std::fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    })
}
