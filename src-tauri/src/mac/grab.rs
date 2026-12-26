//! The macOS half of `screenshot/grab.rs`: a display through ScreenCaptureKit, the window list.

use super::{app, geo, icons};
use crate::model::WinRect;
use crate::screenshot::frame::Frame;
use crate::screenshot::grab::{sorted, Monitor};
use crate::screenshot::targets::local_region;
use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::AnyThread;
use objc2_app_kit::{NSApplication, NSWindowSharingType};
use objc2_core_graphics::{CGImage, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(4);

pub(crate) fn monitors() -> Vec<Monitor> {
    let of = |d: geo::Display| Monitor { id: d.uuid, x: d.px.x, y: d.px.y, width: d.px.w, height: d.px.h, scale: d.scale };
    sorted(geo::displays().into_iter().map(of).collect())
}

pub(crate) fn cursor_pos() -> Option<(i32, i32)> {
    geo::cursor()
}

/// ScreenCaptureKit takes the windows as they are now; there is no frame to wait for.
pub(crate) fn dwm_flush() {}

/// `(left, top, right, bottom)`.
pub(crate) fn window_bounds(h: isize) -> Option<(i32, i32, i32, i32)> {
    app::bounds(h).map(|r| (r.x, r.y, r.x + r.w, r.y + r.h))
}

/// May Liqlip see other apps' windows (System Settings → Privacy & Security → Screen Recording)?
pub(crate) fn allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// The windows of ours that asked to stay out of screenshots (`NSWindow.sharingType`). Newer
/// versions of macOS ignore that wish, so they are named in the filter.
fn hidden_from_capture() -> Vec<u32> {
    super::main(|mtm| {
        let windows = NSApplication::sharedApplication(mtm).windows();
        windows.iter().filter(|w| w.sharingType() == NSWindowSharingType::None).map(|w| w.windowNumber() as u32).collect()
    })
    .unwrap_or_default()
}

type Answer = SyncSender<Result<Frame, String>>;

fn reason(what: &str, e: *mut NSError) -> String {
    // SAFETY: an error object or nil, alive during the callback.
    let code = unsafe { e.as_ref() }.map_or(0, |e| e.code());
    format!("failed: {what}: {code}")
}

/// Freeze one display.
pub(crate) fn grab(m: &Monitor) -> Result<Frame, String> {
    if !allowed() {
        // Puts Liqlip on the list in System Settings and, the first time, asks the user.
        CGRequestScreenCaptureAccess();
        return Err("denied: screen recording".into());
    }
    let id = geo::displays().into_iter().find(|d| d.uuid == m.id).map(|d| d.id).ok_or("failed: the display is gone")?;
    let (w, h, hidden) = (m.width as u32, m.height as u32, hidden_from_capture());
    let (tx, rx) = sync_channel::<Result<Frame, String>>(1);
    autoreleasepool(|_| {
        let got = RcBlock::new(move |content: *mut SCShareableContent, e: *mut NSError| {
            // SAFETY: a content object or nil, alive during the callback.
            let r = match unsafe { content.as_ref() } {
                Some(c) => shoot(c, id, (w, h), &hidden, tx.clone()),
                None => Err(reason("screen content", e)),
            };
            if let Err(e) = r {
                let _ = tx.try_send(Err(e));
            }
        });
        // SAFETY: the block has the documented signature and owns what it uses.
        unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, true, &got) };
    });
    rx.recv_timeout(TIMEOUT).map_err(|_| "failed: the screen capture took too long".to_string())?
}

fn shoot(content: &SCShareableContent, id: u32, (w, h): (u32, u32), hidden: &[u32], tx: Answer) -> Result<(), String> {
    // SAFETY: plain getters and initializers of ScreenCaptureKit objects; the block has the
    // documented signature and owns what it uses.
    unsafe {
        let display = content.displays().iter().find(|d| d.displayID() == id).ok_or("failed: the display is gone")?;
        let skip: Vec<Retained<SCWindow>> = content.windows().iter().filter(|w| hidden.contains(&w.windowID())).collect();
        let filter = SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &NSArray::from_retained_slice(&skip));
        let config = SCStreamConfiguration::new();
        config.setWidth(w as usize);
        config.setHeight(h as usize);
        config.setShowsCursor(false);
        let done = RcBlock::new(move |image: *mut CGImage, e: *mut NSError| {
            let frame = match image.as_ref() {
                Some(image) => frame(image, w, h).ok_or_else(|| "failed: the picture of the screen".to_string()),
                None => Err(reason("screen capture", e)),
            };
            let _ = tx.try_send(frame);
        });
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &config, Some(&done));
    }
    Ok(())
}

fn frame(image: &CGImage, w: u32, h: u32) -> Option<Frame> {
    let mut f = Frame::new(w, h)?;
    icons::draw(image, f.pixels_mut(), w as usize, h as usize, icons::Pixels::Bgrx)?;
    f.make_opaque();
    Some(f)
}

/// Windows of a monitor, topmost first, in its own pixels. Other apps' windows have no children
/// to see from the outside.
pub(crate) fn enumerate(m: &Monitor, _: Option<(i32, i32)>) -> Vec<WinRect> {
    let clip = WinRect { x: 0, y: 0, w: m.width, h: m.height, children: Vec::new(), id: 0 };
    app::windows()
        .iter()
        .filter(|w| w.pid != app::me() && app::is_ordinary(w))
        .filter_map(|w| {
            let r = geo::to_px(w.bounds)?;
            local_region((r.x, r.y, r.x + r.w, r.y + r.h), &clip, m.x, m.y)
        })
        .collect()
}
