//! The macOS half of `capture/`: the pasteboard as a [`ClipboardApi`], the listener, app names.
//!
//! The pipeline above speaks in Windows formats, so what is read here is handed over in their
//! layout: UTF-16 text, `HTML Format` with its header, PNG.

use super::{app, pasteboard as board};
use crate::capture::pipeline::{default_app_name, LoopMsg};
use crate::capture::snapshot::{ClipboardApi, FormatIds, OwnerInfo, CF_HDROP, CF_UNICODETEXT};
use objc2::rc::autoreleasepool;
use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_foundation::{NSBundle, NSData, NSDictionary, NSString};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const IDS: FormatIds = FormatIds {
    html: 0xC001,
    rtf: 0xC002,
    png: 0xC003,
    drop_effect: 0,
    exclude_monitor: 0xC004,
    can_include_history: 0,
    can_upload_cloud: 0,
    viewer_ignore: 0,
};

pub use board::sequence as sequence_number;

/// The name of the type in `capture/mod.rs`.
pub struct Win32Clipboard;

impl Win32Clipboard {
    pub fn new() -> Self {
        Win32Clipboard
    }
}

/// An app clears the pasteboard first and fills it a moment later, and the change count moves only
/// once: the types are read until they are there and stay the same, for this long at most.
const FILL: (u32, Duration) = (8, Duration::from_millis(40));

fn formats_of(types: &[String]) -> Vec<u32> {
    let has = |uti: &str| types.iter().any(|t| t == uti);
    let mut out = Vec::new();
    if board::PRIVATE.iter().any(|t| has(t)) {
        out.push(IDS.exclude_monitor);
    }
    if has(board::FILE_URL) {
        out.push(CF_HDROP);
    }
    if has(board::TEXT) {
        out.push(CF_UNICODETEXT);
    }
    if has(board::HTML) {
        out.push(IDS.html);
    }
    if has(board::RTF) {
        out.push(IDS.rtf);
    }
    if has(board::PNG) || board::PICTURES.iter().any(|t| has(t)) {
        out.push(IDS.png);
    }
    out
}

fn picture() -> Option<Vec<u8>> {
    board::data(board::PNG).or_else(|| {
        let raw = board::PICTURES.iter().find_map(|t| board::data(t))?;
        autoreleasepool(|_| {
            let rep = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &NSData::with_bytes(&raw))?;
            // SAFETY: an empty dictionary has no values of a wrong type.
            unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.map(|d| d.to_vec())
        })
    })
}

impl ClipboardApi for Win32Clipboard {
    fn ids(&self) -> FormatIds {
        IDS
    }

    fn sequence(&self) -> u32 {
        sequence_number()
    }

    fn own_pid(&self) -> u32 {
        app::me() as u32
    }

    /// The pasteboard does not say who wrote it: the app in front at that moment did.
    fn owner(&self) -> Option<OwnerInfo> {
        let pid = app::front_pid();
        (pid != 0).then(|| OwnerInfo { pid: pid as u32, exe: app::path(pid), from_foreground: true })
    }

    fn owner_responsive(&self, _: Duration) -> bool {
        true
    }

    fn try_open(&self) -> bool {
        board::try_open()
    }

    fn close(&self) {
        board::close();
    }

    fn formats(&self) -> Vec<u32> {
        let mut last = board::types();
        for _ in 0..FILL.0 {
            std::thread::sleep(FILL.1);
            let types = board::types();
            if types == last && !formats_of(&types).is_empty() {
                break;
            }
            last = types;
        }
        formats_of(&last)
    }

    fn available(&self, _: u32) -> bool {
        false // nothing is synthesized: `formats` has everything
    }

    fn read_with(&self, fmt: u32, visit: &mut dyn FnMut(&[u8])) -> bool {
        let bytes = if fmt == CF_UNICODETEXT {
            board::string(board::TEXT).map(|s| s.encode_utf16().flat_map(u16::to_le_bytes).collect())
        } else if fmt == IDS.html {
            board::string(board::HTML).map(|h| {
                let source = board::string(board::SOURCE_URL).filter(|u| u.starts_with("http"));
                crate::paste::writer::cf_html_from(&h, source.as_deref())
            })
        } else if fmt == IDS.rtf {
            board::data(board::RTF)
        } else if fmt == IDS.png {
            picture()
        } else {
            None
        };
        bytes.map(|b: Vec<u8>| visit(&b)).is_some()
    }

    fn read_files(&self, max: usize) -> Option<(Vec<String>, usize)> {
        board::files(max)
    }
}

/// The name of an app by its bundle, else its file name.
pub fn app_name(exe: &str) -> String {
    static NAMES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let names = NAMES.get_or_init(Default::default);
    if let Some(n) = names.lock().get(exe) {
        return n.clone();
    }
    let name = autoreleasepool(|_| {
        let bundle = NSBundle::bundleWithPath(&NSString::from_str(exe))?;
        ["CFBundleDisplayName", "CFBundleName"].into_iter().find_map(|key| {
            let value = bundle.objectForInfoDictionaryKey(&NSString::from_str(key))?;
            value.downcast_ref::<NSString>().map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
        })
    })
    .unwrap_or_else(|| default_app_name(exe));
    let mut map = names.lock();
    if map.len() > 512 {
        map.clear();
    }
    map.insert(exe.to_string(), name.clone());
    name
}

/// How often the change count is looked at: macOS has no notification for it.
const POLL: Duration = Duration::from_millis(200);

#[derive(Clone)]
pub struct Listener(Arc<AtomicBool>);

impl Listener {
    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Watch the pasteboard on the current thread until [`Listener::stop`].
pub fn run(tx: Sender<LoopMsg>, ready: impl FnOnce(Listener)) -> Result<(), String> {
    let stop = Arc::new(AtomicBool::new(false));
    ready(Listener(stop.clone()));
    let mut last = sequence_number();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(POLL);
        let now = sequence_number();
        if now != last {
            last = now;
            if tx.send(LoopMsg::Notify).is_err() {
                break;
            }
        }
    }
    Ok(())
}
