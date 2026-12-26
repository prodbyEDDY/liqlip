//! The user's clipboard around a dictated paste: saved with every format, put back after the
//! target has read the text — unless something new was copied in the meantime.
//!
//! - **Save**: one `OpenClipboard`, `EnumClipboardFormats`, a copy of every `HGLOBAL` format.
//!   Reading may make the owner render (delayed rendering) and hang with it, so it runs on its own
//!   thread with a deadline. No complete copy → the caller types the text and leaves the
//!   clipboard alone.
//! - **Ours**: the dictated text carries a private format ([`FMT_MARK`]); as long as it is there,
//!   nobody has copied anything.
//! - **Two dictations in a row**: the second paste finds our text on the clipboard, not the
//!   user's data; it takes over the first one's saved copy.

use super::writer::{self, Entry, Fmt};
use parking_lot::Mutex;
use std::time::Duration;

pub const FMT_MARK: &str = "Liqlip Dictation";
/// Everything together; more is not worth the memory and the time.
const MAX_BYTES: usize = 192 * 1024 * 1024;
const READ_LIMIT: Duration = Duration::from_millis(1200);
/// From the paste keystroke to the restore: the target reads the clipboard when it gets to the
/// message, and remote desktops and heavy editors take their time.
const RESTORE_AFTER: Duration = Duration::from_millis(900);

/// Formats whose handle is not a plain memory block, or that only mean something to the process
/// that placed them (learn.microsoft.com/windows/win32/dataxchg/standard-clipboard-formats).
/// Bitmaps are not lost: Windows offers the same picture as `CF_DIB`.
fn is_memory(id: u32) -> bool {
    !matches!(id,
        0 | 2 | 3 | 9 | 14            // CF_BITMAP, CF_METAFILEPICT, CF_PALETTE, CF_ENHMETAFILE
        | 0x80..=0x8E                 // CF_OWNERDISPLAY, CF_DSP*
        | 0x200..=0x2FF               // CF_PRIVATEFIRST…LAST
        | 0x300..=0x3FF               // CF_GDIOBJFIRST…LAST
    )
}

/// OLE's own bookkeeping points at the source's live data object: without it readers use the
/// plain formats, with a stale copy they would ask an object that is gone.
fn is_ole_link(name: &str) -> bool {
    matches!(
        name,
        "DataObject"
            | "Ole Private Data"
            | "Embed Source"
            | "Embedded Object"
            | "Link Source"
            | "Link Source Descriptor"
            | "Object Descriptor"
            | "ObjectLink"
            | "OwnerLink"
            | "Native"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepError {
    Busy,
    /// The owner does not render its data.
    Hung,
    TooLarge,
}

/// Every format of the clipboard; empty = the clipboard is empty.
pub fn save() -> Result<Vec<Entry>, KeepError> {
    #[cfg(native)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(win::read_all());
        });
        rx.recv_timeout(READ_LIMIT).unwrap_or(Err(KeepError::Hung))
    }
    #[cfg(not(native))]
    Err(KeepError::Busy)
}

/// The marker, and a request to the Windows clipboard history, the cloud clipboard and other
/// clipboard managers not to keep a text that is there for a second
/// (learn.microsoft.com/windows/win32/dataxchg/clipboard-formats#cloud-clipboard-and-clipboard-history-formats).
pub fn transient_marks() -> Vec<Entry> {
    let mark = |name, bytes| Entry { fmt: Fmt::Registered(name), bytes, required: false };
    vec![
        mark(FMT_MARK, vec![1]),
        mark("ExcludeClipboardContentFromMonitorProcessing", writer::dword(0)),
        mark("CanIncludeInClipboardHistory", writer::dword(0)),
        mark("CanUploadToCloudClipboard", writer::dword(0)),
    ]
}

/// Our dictated text is still what is on the clipboard.
pub fn ours() -> bool {
    #[cfg(native)]
    return win::has_mark();
    #[cfg(not(native))]
    false
}

struct Saved {
    entries: Vec<Entry>,
    /// The restore that owns it.
    ticket: u64,
}

struct Slot {
    saved: Option<Saved>,
    last: u64,
}

static SLOT: Mutex<Slot> = Mutex::new(Slot { saved: None, last: 0 });

impl Slot {
    /// The user's data for the coming paste: the copy still waiting to be restored while our text
    /// is on the clipboard, a fresh one otherwise. Cancels the waiting restore either way.
    fn take(&mut self, ours: bool, save: impl FnOnce() -> Result<Vec<Entry>, KeepError>) -> Result<Vec<Entry>, KeepError> {
        match self.saved.take() {
            Some(s) if ours => Ok(s.entries),
            _ => save(),
        }
    }

    fn put(&mut self, entries: Vec<Entry>) -> u64 {
        self.last += 1;
        self.saved = Some(Saved { entries, ticket: self.last });
        self.last
    }

    fn claim(&mut self, ticket: u64) -> Option<Vec<Entry>> {
        if self.saved.as_ref()?.ticket != ticket {
            return None;
        }
        self.saved.take().map(|s| s.entries)
    }
}

/// See [`Slot::take`].
pub fn take_previous() -> Result<Vec<Entry>, KeepError> {
    let ours = ours();
    SLOT.lock().take(ours, save)
}

/// Put `entries` back in a moment, when `target` has had its time with the text.
pub fn restore_later(entries: Vec<Entry>, target: isize) {
    let ticket = SLOT.lock().put(entries);
    std::thread::spawn(move || {
        std::thread::sleep(RESTORE_AFTER);
        wait_idle(target);
        // The slot stays locked during the write: a new dictation waits instead of saving a
        // half-restored clipboard.
        let mut slot = SLOT.lock();
        let Some(entries) = slot.claim(ticket) else { return };
        match writer::write_if(&entries, &ours) {
            Ok(true) => {}
            Ok(false) => crate::logx::warn("paste", "clipboard not restored: something new was copied"),
            Err(e) => crate::logx::warn("paste", &format!("clipboard not restored: {e:?}")),
        }
    });
}

/// Wait (≤ 2 s) until `target` has got through what it was sent.
pub fn wait_idle(target: isize) {
    #[cfg(native)]
    win::wait_idle(target);
    #[cfg(not(native))]
    let _ = target;
}

#[cfg(target_os = "macos")]
use crate::mac::pasteboard as win;

#[cfg(windows)]
mod win {
    use super::{is_memory, is_ole_link, Entry, Fmt, KeepError, FMT_MARK, MAX_BYTES};
    use std::time::Duration;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{HGLOBAL, HWND, LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_NULL};

    pub fn has_mark() -> bool {
        static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        // SAFETY: a NUL-terminated name; the query needs no open clipboard.
        unsafe {
            let id = *ID.get_or_init(|| RegisterClipboardFormatW(&HSTRING::from(FMT_MARK)));
            id != 0 && IsClipboardFormatAvailable(id).is_ok()
        }
    }

    /// Wait (≤ 2 s) until the target answers a message.
    pub fn wait_idle(hwnd: isize) {
        // SAFETY: WM_NULL has no parameters and no effect; a dead handle returns at once.
        unsafe {
            SendMessageTimeoutW(HWND(hwnd as *mut _), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, None);
        }
    }

    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: opened by this thread.
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn name(id: u32) -> String {
        if id < 0xC000 {
            return String::new(); // a standard format has no name
        }
        let mut buf = [0u16; 128];
        // SAFETY: the wrapper passes the buffer length.
        let n = unsafe { GetClipboardFormatNameW(id, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    pub fn read_all() -> Result<Vec<Entry>, KeepError> {
        // SAFETY: clipboard calls in their documented order on one thread; every block is copied
        // while the clipboard is open and locked, and never kept.
        unsafe {
            if GetClipboardOwner().is_ok_and(|o| IsHungAppWindow(o).as_bool()) {
                return Err(KeepError::Hung);
            }
            let mut tries = 0;
            while OpenClipboard(None).is_err() {
                tries += 1;
                if tries > 12 {
                    return Err(KeepError::Busy);
                }
                std::thread::sleep(Duration::from_millis(5 * tries));
            }
            let _open = Open;
            let (mut out, mut total, mut id) = (Vec::new(), 0usize, 0u32);
            loop {
                id = EnumClipboardFormats(id);
                if id == 0 {
                    return Ok(out);
                }
                if !is_memory(id) || is_ole_link(&name(id)) {
                    continue;
                }
                let Ok(h) = GetClipboardData(id) else { continue };
                let h = HGLOBAL(h.0);
                let size = GlobalSize(h);
                total += size;
                if total > MAX_BYTES {
                    return Err(KeepError::TooLarge);
                }
                let p = GlobalLock(h);
                // Zero-length data is legal and means something (marker formats).
                let bytes = if p.is_null() || size == 0 { Vec::new() } else { std::slice::from_raw_parts(p as *const u8, size).to_vec() };
                if !p.is_null() {
                    let _ = GlobalUnlock(h);
                }
                out.push(Entry { fmt: Fmt::Id(id), bytes, required: false });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Vec<Entry> {
        writer::encode_text(s, None, None)
    }

    #[test]
    fn handles_that_are_not_memory_are_skipped() {
        for id in [1, 7, 8, 13, 15, 16, 17, 0xC001, 0xFFFF] {
            assert!(is_memory(id), "{id}");
        }
        for id in [2, 3, 9, 14, 0x80, 0x82, 0x8E, 0x200, 0x2FF, 0x300, 0x3FF] {
            assert!(!is_memory(id), "{id}");
        }
        assert!(is_ole_link("Ole Private Data") && !is_ole_link("Rich Text Format"));
    }

    #[test]
    fn a_second_dictation_restores_the_users_data_not_the_first_text() {
        let mut slot = Slot { saved: None, last: 0 };
        let user = slot.take(false, || Ok(text("user"))).unwrap();
        let first = slot.put(user);
        // The second paste comes before the first restore: our text is still there.
        let again = slot.take(true, || panic!("must not save our own text")).unwrap();
        assert_eq!(again, text("user"));
        let second = slot.put(again);
        assert_eq!(slot.claim(first), None, "the first restore was superseded");
        assert_eq!(slot.claim(second), Some(text("user")));
        assert_eq!(slot.claim(second), None);
    }

    #[test]
    fn a_new_copy_between_two_dictations_is_saved_instead() {
        let mut slot = Slot { saved: None, last: 0 };
        let first = slot.put(text("old"));
        assert_eq!(slot.take(false, || Ok(text("new"))).unwrap(), text("new"));
        assert_eq!(slot.claim(first), None);
        assert_eq!(slot.take(false, || Err(KeepError::Hung)), Err(KeepError::Hung));
    }

    /// The real clipboard code in a window station of its own (a separate clipboard — the user's
    /// one is not touched), in a child process, because a process has only one window station.
    #[cfg(windows)]
    #[test]
    fn formats_survive_the_round_trip_in_a_private_window_station() {
        const CHILD: &str = "LIQLIP_TEST_PRIVATE_STATION";
        if std::env::var_os(CHILD).is_none() {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "paste::keep::tests::formats_survive_the_round_trip_in_a_private_window_station", "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            return;
        }
        type Handle = *mut core::ffi::c_void;
        windows_core::link!("user32.dll" "system" fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: Handle) -> Handle);
        windows_core::link!("user32.dll" "system" fn SetProcessWindowStation(station: Handle) -> i32);
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: *const u16, device: Handle, mode: Handle, flags: u32, access: u32, security: Handle) -> Handle);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desktop: Handle) -> i32);
        let null = std::ptr::null_mut();
        let name: Vec<u16> = "test\0".encode_utf16().collect();
        // Everything below runs on a new thread: the desktop of a thread can only be changed
        // before it uses USER. SAFETY: documented signatures; the handles live until exit.
        std::thread::spawn(move || unsafe {
            let null = std::ptr::null_mut();
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, null);
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0, "window station");
            let desktop = CreateDesktopW(name.as_ptr(), null, null, 0, 0x1FF, null);
            assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0, "desktop");
            round_trip();
        })
        .join()
        .unwrap();
        let _: Handle = null;
    }

    #[cfg(windows)]
    fn round_trip() {
        let wait = RESTORE_AFTER + Duration::from_millis(400);
        // The user's clipboard: text, HTML, RTF and a marker format without data worth reading.
        let mut user = writer::encode_text("исходный 👋", Some("<b>исходный</b>"), Some(b"{\\rtf1 x}"));
        user.push(Entry { fmt: Fmt::Registered("Liqlip Test Format"), bytes: vec![7; 5000], required: true });
        writer::write(&user).unwrap();
        let before = save().unwrap();
        assert!(before.len() >= 4, "{}", before.len());

        let dictate = |s: &str| {
            let kept = take_previous().unwrap();
            let mut e = text(s);
            e.extend(transient_marks());
            writer::write(&e).unwrap();
            assert!(ours());
            restore_later(kept, 0);
        };
        let same = |a: &[Entry], b: &[Entry]| {
            for x in a {
                let y = b.iter().find(|y| y.fmt == x.fmt).unwrap_or_else(|| panic!("{:?} is missing", x.fmt));
                assert!(y.bytes.starts_with(&x.bytes) || x.bytes.starts_with(&y.bytes), "{:?}", x.fmt);
            }
        };
        // Two dictations in a row, then the user's data is back.
        dictate("первая");
        dictate("вторая");
        std::thread::sleep(wait);
        assert!(!ours());
        same(&before, &save().unwrap());

        // The user copies something before the restore: it stays.
        dictate("третья");
        writer::write(&text("новая копия")).unwrap();
        std::thread::sleep(wait);
        let now = save().unwrap();
        assert!(now.iter().any(|e| e.fmt == Fmt::Id(13) && e.bytes.starts_with(&writer::utf16z("новая копия"))));

        // An empty clipboard is restored as empty.
        assert!(writer::write_if(&[], &|| true).unwrap());
        dictate("четвёртая");
        std::thread::sleep(wait);
        assert_eq!(save().unwrap(), Vec::new());
    }
}
