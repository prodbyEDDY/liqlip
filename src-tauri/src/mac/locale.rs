//! Language, time and keyboard layouts.

use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFArray, CFData, CFRetained, CFString, CFType};
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle, NSLocale};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

/// The first preferred language of the user ("ru-RU").
pub fn preferred_language() -> String {
    autoreleasepool(|_| NSLocale::preferredLanguages().iter().next().map(|l| l.to_string()).unwrap_or_default())
}

/// Year, month, day, hour, minute, second of a Unix-ms instant in the user's time zone.
pub fn local(unix_ms: i64) -> Option<(u16, u16, u16, u16, u16, u16)> {
    let secs: libc::time_t = unix_ms.div_euclid(1000);
    // SAFETY: `tm` is plain data; `localtime_r` fills it or returns NULL.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return None;
        }
        tm
    };
    let part = |v: i32| u16::try_from(v).ok();
    Some((part(tm.tm_year + 1900)?, part(tm.tm_mon + 1)?, part(tm.tm_mday)?, part(tm.tm_hour)?, part(tm.tm_min)?, part(tm.tm_sec)?))
}

/// The user's short time ("14:30", "2:30 PM").
pub fn time_label(unix_ms: i64) -> String {
    autoreleasepool(|_| {
        let f = NSDateFormatter::new();
        f.setTimeStyle(NSDateFormatterStyle::ShortStyle);
        f.setDateStyle(NSDateFormatterStyle::NoStyle);
        f.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(unix_ms as f64 / 1000.0)).to_string()
    })
}

// ── Keyboard layouts (Text Input Sources, main thread only) ─────────────────

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn TISCopyCurrentKeyboardInputSource() -> *const c_void;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *const c_void;
    fn TISCreateInputSourceList(properties: *const c_void, all: u8) -> Option<NonNull<CFArray>>;
    fn TISGetInputSourceProperty(source: *const c_void, key: *const c_void) -> *const c_void;
    static kTISPropertyInputSourceLanguages: *const c_void;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        max: usize,
        len: *mut usize,
        out: *mut u16,
    ) -> i32;
}

/// An input source we own.
fn owned(p: *const c_void) -> Option<CFRetained<CFType>> {
    // SAFETY: a "Copy" function's result: one reference, ours.
    NonNull::new(p as *mut CFType).map(|p| unsafe { CFRetained::from_raw(p) })
}

/// The main language of an input source ("ru").
fn language(source: *const c_void) -> Option<String> {
    // SAFETY: a valid source; the property is borrowed from it and copied out.
    unsafe {
        let langs = (TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages) as *const CFType).as_ref()?.downcast_ref::<CFArray>()?;
        if langs.count() == 0 {
            return None;
        }
        let first = (langs.value_at_index(0) as *const CFType).as_ref()?.downcast_ref::<CFString>()?.to_string();
        first.split('-').next().map(str::to_string)
    }
}

/// Languages of the keyboard layouts, the one in use first.
pub fn keyboards() -> Vec<String> {
    super::main(|_| {
        let mut out = Vec::new();
        // SAFETY: main thread; results are owned and released.
        unsafe {
            if let Some(s) = owned(TISCopyCurrentKeyboardInputSource()) {
                out.extend(language(&*s as *const CFType as *const c_void));
            }
            if let Some(list) = TISCreateInputSourceList(std::ptr::null(), 0).map(|p| CFRetained::from_raw(p)) {
                out.extend((0..list.count()).filter_map(|i| language(list.value_at_index(i))));
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|l: &String| seen.insert(l.clone()));
        out
    })
    .unwrap_or_default()
}

fn find_key(c: char) -> Option<u16> {
    // SAFETY: main thread; the layout data is borrowed from the source, which outlives the loop.
    unsafe {
        let source = owned(TISCopyCurrentASCIICapableKeyboardLayoutInputSource())?;
        let data = TISGetInputSourceProperty(&*source as *const CFType as *const c_void, kTISPropertyUnicodeKeyLayoutData);
        let layout = (data as *const CFType).as_ref()?.downcast_ref::<CFData>()?.byte_ptr() as *const c_void;
        let keyboard = u32::from(LMGetKbdType());
        (0..0x32u16).find(|&code| {
            let (mut dead, mut len, mut out) = (0u32, 0usize, [0u16; 4]);
            // kUCKeyActionDisplay = 3, kUCKeyTranslateNoDeadKeysMask = 1.
            let r = UCKeyTranslate(layout, code, 3, 0, keyboard, 1, &mut dead, out.len(), &mut len, out.as_mut_ptr());
            r == 0 && len == 1 && char::from_u32(u32::from(out[0])) == Some(c)
        })
    }
}

/// The key that types `c` in the Latin layout macOS reads shortcuts with. Kept for a few seconds:
/// layouts change rarely, pastes come in series.
pub fn key_typing(c: char) -> Option<u16> {
    static LAST: Mutex<Option<(Instant, char, Option<u16>)>> = Mutex::new(None);
    if let Some((at, was, key)) = *LAST.lock() {
        if was == c && at.elapsed() < Duration::from_secs(5) {
            return key;
        }
    }
    let key = super::main(move |_| find_key(c)).flatten();
    *LAST.lock() = Some((Instant::now(), c, key));
    key
}

/// A keyboard layout to read keys in, usable off the main thread.
#[derive(Clone)]
pub struct Layout(CFRetained<CFData>);
// SAFETY: an immutable CFData.
unsafe impl Send for Layout {}

impl PartialEq for Layout {
    fn eq(&self, other: &Layout) -> bool {
        *self.0 == *other.0
    }
}

/// The layout data of an input source; an input method (Chinese, Japanese…) has none.
fn layout_of(source: *const c_void) -> Option<Layout> {
    // SAFETY: a valid source; its property is retained before the source goes.
    unsafe {
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) as *const CFType;
        data.as_ref()?.downcast_ref::<CFData>().map(|d| Layout(CFRetained::retain(NonNull::from(d))))
    }
}

/// The user's layouts, `max` at most, and whether the source in use composes its text (its keys are
/// not the text). Main thread.
pub fn layouts(_: objc2::MainThreadMarker, max: usize) -> (Vec<Layout>, bool) {
    // SAFETY: main thread; results are owned and released.
    unsafe {
        let composes = owned(TISCopyCurrentKeyboardInputSource()).is_some_and(|s| layout_of(&*s as *const CFType as *const c_void).is_none());
        let list = TISCreateInputSourceList(std::ptr::null(), 0).map(|p| CFRetained::from_raw(p));
        let all = list.map(|l| (0..l.count()).filter_map(|i| layout_of(l.value_at_index(i))).take(max).collect());
        (all.unwrap_or_default(), composes)
    }
}

impl Layout {
    /// The character of a key; `modifiers` in UCKeyTranslate's form (Shift 2, Caps Lock 4, Option 8).
    pub fn char_of(&self, code: u16, modifiers: u32) -> Option<char> {
        let (mut dead, mut len, mut out) = (0u32, 0usize, [0u16; 4]);
        // SAFETY: valid layout data and buffers. 0 = kUCKeyActionDown, 1 = kUCKeyTranslateNoDeadKeysMask.
        let r = unsafe {
            UCKeyTranslate(self.0.byte_ptr() as *const c_void, code, 0, modifiers, u32::from(LMGetKbdType()), 1, &mut dead, out.len(), &mut len, out.as_mut_ptr())
        };
        if r != 0 || len != 1 {
            return None;
        }
        char::from_u32(u32::from(out[0])).filter(|c| !c.is_control())
    }
}
