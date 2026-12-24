//! Screens and coordinates.
//!
//! Liqlip counts in physical pixels with the origin at the top left of the primary screen, as
//! Windows does. macOS counts in points, and every screen has its own scale, so pixels alone have
//! no common plane: here a screen starts at its position in points times the LARGEST scale of all
//! screens and is as large as its own pixels. Screens never overlap that way, a window on a screen
//! has exact pixels, and with equal scales (one screen, or two alike) this is simply points × scale.

use crate::screenshot::windows::PxRect;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFRetained, CFString, CFUUID, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGEvent, CGGetActiveDisplayList, CGMainDisplayID,
};
use objc2_foundation::{ns_string, NSNumber};
use parking_lot::Mutex;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

/// One screen: `pt` in points (top-left origin, `CGDisplayBounds`), `px` in our pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    pub id: CGDirectDisplayID,
    /// Survives a reboot and a replug, unlike the number.
    pub uuid: String,
    pub primary: bool,
    pub pt: CGRect,
    pub px: PxRect,
    pub scale: f64,
}

#[link(name = "ColorSync", kind = "framework")]
extern "C" {
    /// https://developer.apple.com/documentation/colorsync/cgdisplaycreateuuidfromdisplayid(_:)
    fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<NonNull<CFUUID>>;
}

fn uuid(id: CGDirectDisplayID) -> String {
    // SAFETY: a "Create" function: the reference is ours to release.
    let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(id).map(|p| CFRetained::from_raw(p)) };
    uuid.and_then(|u| CFUUID::new_string(None, Some(&u))).map(|s: CFRetained<CFString>| s.to_string()).unwrap_or_else(|| format!("display-{id}"))
}

fn scale(id: CGDirectDisplayID) -> f64 {
    let mode = CGDisplayCopyDisplayMode(id);
    let (points, pixels) = (CGDisplayMode::width(mode.as_deref()), CGDisplayMode::pixel_width(mode.as_deref()));
    if points == 0 || pixels == 0 { 1.0 } else { pixels as f64 / points as f64 }
}

/// Points → our pixels for every screen (pure).
fn lay_out(screens: &[(CGRect, f64)]) -> Vec<PxRect> {
    let max = screens.iter().map(|s| s.1).fold(1.0, f64::max);
    let px = |v: f64| v.round() as i32;
    screens
        .iter()
        .map(|(r, scale)| PxRect {
            x: px(r.origin.x * max),
            y: px(r.origin.y * max),
            w: px(r.size.width * scale),
            h: px(r.size.height * scale),
        })
        .collect()
}

fn query() -> Vec<Display> {
    let mut ids: [CGDirectDisplayID; 16] = [0; 16];
    let mut n = 0u32;
    // SAFETY: an array of the length passed and an out-count.
    let _ = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
    let ids = &ids[..(n as usize).min(ids.len())];
    let facts: Vec<(CGRect, f64)> = ids.iter().map(|&id| (CGDisplayBounds(id), scale(id))).collect();
    let main = CGMainDisplayID();
    ids.iter()
        .zip(&facts)
        .zip(lay_out(&facts))
        .map(|((&id, &(pt, scale)), px)| Display { id, uuid: uuid(id), primary: id == main, pt, px, scale })
        .collect()
}

/// Every active screen. Asked many times a second (the cursor), so kept for a moment.
pub fn displays() -> Vec<Display> {
    static CACHE: Mutex<Option<(Instant, Vec<Display>)>> = Mutex::new(None);
    const TTL: Duration = Duration::from_millis(400);
    let mut cache = CACHE.lock();
    if let Some((at, d)) = &*cache {
        if at.elapsed() < TTL && !d.is_empty() {
            return d.clone();
        }
    }
    let d = query();
    *cache = Some((Instant::now(), d.clone()));
    d
}

fn inside(r: &CGRect, p: CGPoint) -> bool {
    p.x >= r.origin.x && p.y >= r.origin.y && p.x < r.origin.x + r.size.width && p.y < r.origin.y + r.size.height
}

fn distance(x: f64, lo: f64, len: f64) -> f64 {
    (lo - x).max(x - (lo + len)).max(0.0)
}

/// The screen under a point, else the nearest one.
fn at_point(all: &[Display], p: CGPoint) -> Option<&Display> {
    all.iter().find(|d| inside(&d.pt, p)).or_else(|| {
        let far = |d: &Display| distance(p.x, d.pt.origin.x, d.pt.size.width).hypot(distance(p.y, d.pt.origin.y, d.pt.size.height));
        all.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    })
}

fn at_pixel(all: &[Display], (x, y): (i32, i32)) -> Option<&Display> {
    all.iter().find(|d| d.px.contains((x, y))).or_else(|| {
        let far = |d: &Display| {
            distance(x as f64, d.px.x as f64, d.px.w as f64).hypot(distance(y as f64, d.px.y as f64, d.px.h as f64))
        };
        all.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    })
}

fn point_on(d: &Display, p: CGPoint) -> (i32, i32) {
    let x = d.px.x + ((p.x - d.pt.origin.x) * d.scale).floor() as i32;
    let y = d.px.y + ((p.y - d.pt.origin.y) * d.scale).floor() as i32;
    (x, y)
}

fn rect_on(d: &Display, r: CGRect) -> PxRect {
    let px = |v: f64| (v * d.scale).round() as i32;
    PxRect {
        x: d.px.x + px(r.origin.x - d.pt.origin.x),
        y: d.px.y + px(r.origin.y - d.pt.origin.y),
        w: px(r.size.width),
        h: px(r.size.height),
    }
}

/// A rectangle in points (top-left origin) → our pixels, on the screen its middle is on.
pub fn to_px(r: CGRect) -> Option<PxRect> {
    let all = displays();
    let mid = CGPoint { x: r.origin.x + r.size.width / 2.0, y: r.origin.y + r.size.height / 2.0 };
    at_point(&all, mid).map(|d| rect_on(d, r))
}

fn points_on(d: &Display, r: PxRect) -> CGRect {
    CGRect {
        origin: CGPoint {
            x: d.pt.origin.x + f64::from(r.x - d.px.x) / d.scale,
            y: d.pt.origin.y + f64::from(r.y - d.px.y) / d.scale,
        },
        size: CGSize { width: f64::from(r.w) / d.scale, height: f64::from(r.h) / d.scale },
    }
}

/// Our pixels → points (top-left origin).
pub fn to_points(r: PxRect) -> Option<CGRect> {
    let all = displays();
    at_pixel(&all, (r.x + r.w / 2, r.y + r.h / 2)).map(|d| points_on(d, r))
}

/// AppKit's rectangles start at the bottom left of the primary screen and go up. Its own inverse.
pub fn flip(r: CGRect) -> CGRect {
    let height = CGDisplayBounds(CGMainDisplayID()).size.height;
    CGRect { origin: CGPoint { x: r.origin.x, y: height - r.origin.y - r.size.height }, size: r.size }
}

/// The cursor in our pixels.
pub fn cursor() -> Option<(i32, i32)> {
    let p = cursor_points()?;
    at_point(&displays(), p).map(|d| point_on(d, p))
}

/// `CGEventCreate(NULL)` carries the current cursor position.
pub fn cursor_points() -> Option<CGPoint> {
    let e = CGEvent::new(None)?;
    Some(CGEvent::location(Some(&e)))
}

/// A screen with what only AppKit knows: the area free of the menu bar and the Dock, and the name.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub display: Display,
    pub work: PxRect,
    pub name: String,
}

/// Every screen, the primary one first. The last known list while the main thread is busy.
pub fn screens() -> Vec<Screen> {
    static LAST: Mutex<Vec<Screen>> = Mutex::new(Vec::new());
    let now = super::main(|mtm| {
        let all = displays();
        let mut out: Vec<Screen> = NSScreen::screens(mtm)
            .iter()
            .filter_map(|s| {
                let number = s.deviceDescription().objectForKey(ns_string!("NSScreenNumber"))?;
                let id = number.downcast::<NSNumber>().ok()?.unsignedIntValue();
                let d = all.iter().find(|d| d.id == id)?.clone();
                let work = rect_on(&d, flip(s.visibleFrame()));
                Some(Screen { work, name: s.localizedName().to_string(), display: d })
            })
            .collect();
        out.sort_by_key(|s| !s.display.primary);
        out
    });
    match now {
        Some(s) if !s.is_empty() => {
            *LAST.lock() = s.clone();
            s
        }
        _ => LAST.lock().clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect { origin: CGPoint { x, y }, size: CGSize { width: w, height: h } }
    }

    fn displays_of(screens: &[(CGRect, f64)]) -> Vec<Display> {
        lay_out(screens)
            .into_iter()
            .zip(screens)
            .enumerate()
            .map(|(i, (px, &(pt, scale)))| Display { id: i as u32, uuid: i.to_string(), primary: i == 0, pt, px, scale })
            .collect()
    }

    #[test]
    fn one_retina_screen_is_points_times_scale() {
        let d = displays_of(&[(rect(0.0, 0.0, 1512.0, 982.0), 2.0)]);
        assert_eq!(d[0].px, PxRect { x: 0, y: 0, w: 3024, h: 1964 });
        assert_eq!(point_on(&d[0], CGPoint { x: 10.5, y: 20.0 }), (21, 40));
    }

    #[test]
    fn mixed_scales_never_overlap_and_convert_back() {
        // A retina laptop with a plain monitor on the left and another on the right.
        let d = displays_of(&[
            (rect(0.0, 0.0, 1512.0, 982.0), 2.0),
            (rect(-1920.0, -98.0, 1920.0, 1080.0), 1.0),
            (rect(1512.0, 0.0, 2560.0, 1440.0), 1.0),
        ]);
        for a in &d {
            for b in d.iter().filter(|b| b.id != a.id) {
                let apart = a.px.x + a.px.w <= b.px.x || b.px.x + b.px.w <= a.px.x || a.px.y + a.px.h <= b.px.y || b.px.y + b.px.h <= a.px.y;
                assert!(apart, "{:?} {:?}", a.px, b.px);
            }
            let r = rect(a.pt.origin.x + 100.0, a.pt.origin.y + 50.0, 300.0, 200.0);
            assert_eq!(points_on(a, rect_on(a, r)), r);
        }
        // A pixel in the gap between two screens belongs to the nearest one.
        assert_eq!(at_pixel(&d, (-100, 10)).unwrap().id, 0);
    }
}
