//! Apps and their windows: who is in front, bringing an app forward, the window list, the
//! Accessibility permission.
//!
//! `NSRunningApplication` and `NSWorkspace.frontmostApplication` may be used from any thread
//! (developer.apple.com/documentation/appkit/nsrunningapplication: "thread safe, in that its
//! properties are returned atomically").

use super::geo;
use crate::model::RunningApp;
use crate::screenshot::windows::PxRect;
use objc2::rc::{autoreleasepool, Retained};
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFNumberType, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CGWindowListOption,
};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub fn me() -> i32 {
    std::process::id() as i32
}

fn running(pid: i32) -> Option<Retained<NSRunningApplication>> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid).filter(|a| !a.isTerminated())
}

/// The bundle of an app (`/Applications/Safari.app`), else its executable. This is what Liqlip
/// stores and compares where Windows has the path of an exe.
fn path_of(app: &NSRunningApplication) -> Option<String> {
    let url = app.bundleURL().or_else(|| app.executableURL())?;
    url.path().map(|p| p.to_string())
}

pub fn path(pid: i32) -> Option<String> {
    autoreleasepool(|_| path_of(&*running(pid)?))
}

pub fn name(pid: i32) -> Option<String> {
    autoreleasepool(|_| running(pid)?.localizedName().map(|n| n.to_string()))
}

/// The process with the keyboard; 0 = nobody (a switch in flight).
pub fn front_pid() -> i32 {
    autoreleasepool(|_| NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier()))
}

/// The foreground handle: another app's pid, or our own window that takes the keys.
pub fn foreground() -> isize {
    match front_pid() {
        pid if pid == me() => super::window::key().unwrap_or(0),
        pid => pid as isize,
    }
}

/// An app that is there and not hidden (Cmd+H).
pub fn is_alive(pid: i32) -> bool {
    autoreleasepool(|_| running(pid).is_some_and(|a| !a.isHidden()))
}

pub fn exists(pid: i32) -> bool {
    autoreleasepool(|_| running(pid).is_some())
}

/// Ask the system to give the focus to a handle; the answer comes a moment later.
///
/// macOS 14 activates cooperatively: the active app hands its turn over with `yieldActivation`,
/// then the other one may take it (developer.apple.com/documentation/appkit/nsapplication/
/// passing-control-from-one-app-to-another-with-cooperative-activation).
pub fn activate(h: isize) {
    if super::is_window(h) {
        return super::window::focus(h);
    }
    let pid = super::pid_of(h);
    if pid == 0 {
        return;
    }
    super::post(move |mtm| {
        let Some(app) = running(pid) else { return };
        let ours = NSApplication::sharedApplication(mtm);
        if ours.isActive() {
            ours.yieldActivationToApplication(&app);
        }
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    });
}

/// [`activate`], then wait until it happened. Half way through, once more, this time through
/// Accessibility (`AXFrontmost`), which is not subject to the cooperation of the active app.
/// Not on the main thread: it is the one that has to do the work.
pub fn bring_to_front(h: isize, timeout: Duration) -> bool {
    let there = || foreground() == h;
    if there() {
        return true;
    }
    if !super::is_window(h) && !is_alive(super::pid_of(h)) {
        return false;
    }
    let wait = |until: Instant| loop {
        if there() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(8));
    };
    let start = Instant::now();
    activate(h);
    if wait(start + timeout / 2) {
        return true;
    }
    if !super::is_window(h) && trusted() {
        ax_front(super::pid_of(h));
    } else {
        activate(h);
    }
    wait(start + timeout)
}

// ── Accessibility ───────────────────────────────────────────────────────────

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
    fn AXUIElementSetAttributeValue(element: *const c_void, attribute: *const c_void, value: *const c_void) -> i32;
    fn AXUIElementCopyAttributeValue(element: *const c_void, attribute: *const c_void, value: *mut *const c_void) -> i32;
    fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> i32;
    fn AXUIElementIsAttributeSettable(element: *const c_void, attribute: *const c_void, settable: *mut u8) -> i32;
}

/// May Liqlip type into other apps and see the dictation key
/// (System Settings → Privacy & Security → Accessibility)?
pub fn trusted() -> bool {
    // SAFETY: no arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// [`trusted`]; without it macOS shows its own dialog with a button to the right page. The system
/// shows it once per version of the app, so this can be called whenever the permission is missed.
pub fn ask_for_trust() -> bool {
    // The value of `kAXTrustedCheckOptionPrompt`.
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::from_slices(&[&*key], &[CFBoolean::new(true)]);
    // SAFETY: a valid dictionary that outlives the call.
    unsafe { AXIsProcessTrustedWithOptions(CFRetained::as_ptr(&options).as_ptr() as *const c_void) != 0 }
}

/// A paste or a dictation was just refused: show the system's dialog, once per run.
pub fn ask_for_trust_once() {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !ASKED.swap(true, Ordering::AcqRel) {
        ask_for_trust();
    }
}

/// An `AXUIElement` of ours, or a value copied from one.
struct Ax(*const c_void);
impl Drop for Ax {
    fn drop(&mut self) {
        extern "C" {
            fn CFRelease(cf: *const c_void);
        }
        // SAFETY: a reference we own, released once.
        unsafe { CFRelease(self.0) };
    }
}

/// How long another app may take to answer an Accessibility question.
const AX_TIMEOUT: f32 = 0.25;

fn ax_app(pid: i32) -> Option<Ax> {
    // SAFETY: a "Create" function: the result is ours; NULL is refused.
    let e = unsafe { AXUIElementCreateApplication(pid) };
    if e.is_null() {
        return None;
    }
    // SAFETY: a valid element.
    unsafe { AXUIElementSetMessagingTimeout(e, AX_TIMEOUT) };
    Some(Ax(e))
}

fn ax_front(pid: i32) {
    let Some(app) = ax_app(pid) else { return };
    let (name, yes) = (CFString::from_static_str("AXFrontmost"), CFBoolean::new(true));
    // SAFETY: valid objects that outlive the call.
    unsafe { AXUIElementSetAttributeValue(app.0, &*name as *const CFString as _, yes as *const CFBoolean as _) };
}

fn ax_copy(e: &Ax, attribute: &'static str) -> Option<Ax> {
    let (name, mut value) = (CFString::from_static_str(attribute), std::ptr::null());
    // SAFETY: a valid element and name; on success `value` is a reference we own.
    let r = unsafe { AXUIElementCopyAttributeValue(e.0, &*name as *const CFString as _, &mut value) };
    (r == 0 && !value.is_null()).then(|| Ax(value))
}

/// What has the keyboard inside an app: its role, and whether its value can be set.
pub fn focused_role(pid: i32) -> Option<(String, bool)> {
    let e = ax_copy(&ax_app(pid)?, "AXFocusedUIElement")?;
    // SAFETY: a valid element.
    unsafe { AXUIElementSetMessagingTimeout(e.0, AX_TIMEOUT) };
    let role = ax_copy(&e, "AXRole")?;
    // SAFETY: a live CF object; the type is checked by the downcast.
    let role = unsafe { &*(role.0 as *const CFType) }.downcast_ref::<CFString>()?.to_string();
    let (name, mut settable) = (CFString::from_static_str("AXValue"), 0u8);
    // SAFETY: a valid element and name; `settable` outlives the call.
    let r = unsafe { AXUIElementIsAttributeSettable(e.0, &*name as *const CFString as _, &mut settable) };
    Some((role, r == 0 && settable != 0))
}

/// The title of the window an app works in; empty without the permission.
pub fn window_title(pid: i32) -> String {
    let title = || {
        let window = ax_copy(&ax_app(pid)?, "AXFocusedWindow")?;
        let title = ax_copy(&window, "AXTitle")?;
        // SAFETY: a live CF object; the type is checked by the downcast.
        let title = unsafe { &*(title.0 as *const CFType) }.downcast_ref::<CFString>()?.to_string();
        Some(title)
    };
    if trusted() { title().unwrap_or_default() } else { String::new() }
}

// ── Windows ─────────────────────────────────────────────────────────────────

/// A window on the screen (`CGWindowListCopyWindowInfo`; needs no permission without titles).
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub number: i64,
    pub pid: i32,
    /// 0 = ordinary windows; the menu bar, the Dock and floating panels are above.
    pub layer: i64,
    /// Points, top-left origin.
    pub bounds: CGRect,
    pub alpha: f64,
}

fn number(d: &CFDictionary, key: &CFString) -> Option<f64> {
    // SAFETY: the dictionary has CFString keys; `value` is borrowed from it.
    let value = unsafe { d.value(key as *const CFString as *const c_void) };
    // SAFETY: a CF object owned by the dictionary, alive during the borrow.
    let n = unsafe { (value as *const CFType).as_ref() }?.downcast_ref::<CFNumber>()?;
    let mut out = 0f64;
    // SAFETY: the out pointer matches the type asked for.
    unsafe { n.value(CFNumberType::Float64Type, &mut out as *mut f64 as *mut c_void) }.then_some(out)
}

fn info(d: &CFDictionary) -> Option<Info> {
    // SAFETY: constants of CoreGraphics.
    let (num, pid, layer, bounds, alpha) =
        unsafe { (kCGWindowNumber, kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds, kCGWindowAlpha) };
    let mut r = CGRect::default();
    // SAFETY: as in `number`; `r` outlives the call.
    let ok = unsafe {
        let b = (d.value(bounds as *const CFString as *const c_void) as *const CFType).as_ref()?.downcast_ref::<CFDictionary>()?;
        CGRectMakeWithDictionaryRepresentation(Some(b), &mut r)
    };
    ok.then_some(Info {
        number: number(d, num)? as i64,
        pid: number(d, pid)? as i32,
        layer: number(d, layer)? as i64,
        bounds: r,
        alpha: number(d, alpha).unwrap_or(1.0),
    })
}

/// Every window on the screen, front to back.
pub fn windows() -> Vec<Info> {
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else { return Vec::new() };
    (0..list.count())
        // SAFETY: an index below the count; the array holds dictionaries and outlives the use.
        .filter_map(|i| unsafe { (list.value_at_index(i) as *const CFType).as_ref() }?.downcast_ref::<CFDictionary>().and_then(info))
        .collect()
}

/// A window a person would call a window: ordinary layer, visible, not a one-pixel helper.
pub fn is_ordinary(w: &Info) -> bool {
    w.layer == 0 && w.alpha > 0.01 && w.bounds.size.width >= 40.0 && w.bounds.size.height >= 40.0
}

/// The bounds of a handle: our own window, or the front window of an app.
pub fn bounds(h: isize) -> Option<PxRect> {
    if super::is_window(h) {
        return super::window::rect(h);
    }
    let pid = super::pid_of(h);
    windows().iter().find(|w| w.pid == pid && is_ordinary(w)).and_then(|w| geo::to_px(w.bounds))
}

/// The topmost window at a point in our pixels, as a handle.
pub fn at(x: i32, y: i32) -> Option<isize> {
    let hit = windows().into_iter().find(|w| w.alpha > 0.01 && geo::to_px(w.bounds).is_some_and(|r| r.contains((x, y))))?;
    if hit.pid == me() {
        // A window of ours that is not a Tauri one (a menu, a dialog) is still ours.
        return Some(super::window::by_number(hit.number).unwrap_or(hit.pid as isize));
    }
    Some(hit.pid as isize)
}

/// Apps with a Dock icon, by name — the picker of ignored apps. Blocking (icons).
pub fn list() -> Vec<RunningApp> {
    let mut found: Vec<(String, String)> = autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular && a.processIdentifier() != me())
            .filter_map(|a| {
                let exe = path_of(&a)?;
                let name = a.localizedName().map(|n| n.to_string()).unwrap_or_else(|| super::capture::app_name(&exe));
                Some((exe, name))
            })
            .collect()
    });
    found.sort_by_key(|(_, name)| name.to_lowercase());
    found.dedup_by(|a, b| a.0 == b.0);
    found.into_iter().map(|(exe, name)| RunningApp { icon_url: crate::capture::app_icon_blocking(&exe), exe, name }).collect()
}

/// The screen is locked, or another user has it: `CGSSessionScreenIsLocked` of
/// `CGSessionCopyCurrentDictionary`. `false` when it cannot be told.
pub fn is_locked() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGSessionCopyCurrentDictionary() -> Option<std::ptr::NonNull<CFDictionary>>;
    }
    // SAFETY: a "Copy" function: the reference is ours.
    let Some(d) = (unsafe { CGSessionCopyCurrentDictionary().map(|p| CFRetained::from_raw(p)) }) else { return false };
    let key = CFString::from_static_str("CGSSessionScreenIsLocked");
    // SAFETY: CFString keys; the value is borrowed from the dictionary.
    let value = unsafe { (d.value(&*key as *const CFString as *const c_void) as *const CFType).as_ref() };
    value.and_then(|v| v.downcast_ref::<CFBoolean>()).is_some_and(|b| b.as_bool())
}
