//! App icons, and drawing a `CGImage` into a buffer of ours.

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
use objc2_foundation::NSString;

/// The side of the PNG (`capture::icons::ICON_SIZE`).
const SIZE: usize = 64;
/// `kCGBitmapByteOrder32Little`: B, G, R, A in memory.
const LITTLE: u32 = 2 << 12;

/// The layout of a buffer, four bytes a pixel, top row first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pixels {
    /// Premultiplied.
    Rgba,
    Bgrx,
}

/// Draw `image` over the whole `w × h` buffer in sRGB.
pub fn draw(image: &CGImage, buf: &mut [u8], w: usize, h: usize, pixels: Pixels) -> Option<()> {
    if buf.len() != w * h * 4 {
        return None;
    }
    // SAFETY: a constant of CoreGraphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = match pixels {
        Pixels::Rgba => CGImageAlphaInfo::PremultipliedLast.0,
        Pixels::Bgrx => CGImageAlphaInfo::NoneSkipFirst.0 | LITTLE,
    };
    // SAFETY: the buffer has `h` rows of `w * 4` bytes and outlives the context.
    let ctx = unsafe { CGBitmapContextCreate(buf.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), info) }?;
    let all = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } };
    CGContext::draw_image(Some(&ctx), all, Some(image));
    Some(())
}

/// The icon of a file or an app as a PNG.
pub fn extract_png(path: &str) -> Option<Vec<u8>> {
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    autoreleasepool(|_| {
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
        let mut want = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: SIZE as f64, height: SIZE as f64 } };
        // SAFETY: `want` outlives the call; no context and no hints are allowed.
        let image = unsafe { icon.CGImageForProposedRect_context_hints(&mut want, None, None) }?;
        draw(&image, &mut rgba, SIZE, SIZE, Pixels::Rgba)
    })?;
    for p in rgba.chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        if a != 0 && a != 255 {
            p[..3].iter_mut().for_each(|c| *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8);
        }
    }
    crate::capture::encode_png(SIZE as u32, SIZE as u32, &rgba)
}
