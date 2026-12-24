//! Text recognition with the Vision framework (the counterpart of `Windows.Media.Ocr`). It is part
//! of macOS and works on the device, without downloads.

use crate::ocr::engine::{join_lines, owns, prepare_gray, tile_pixels, Axis};
use objc2::rc::autoreleasepool;
use objc2::AnyThread;
use objc2_core_foundation::CFData;
use objc2_core_graphics::{kCGColorSpaceGenericGray, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage};
use objc2_foundation::{NSArray, NSDictionary, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

/// Longer pictures are cut into tiles: Vision scales what it gets, and a page of 30 000 px would
/// become unreadable.
const MAX_SIDE: u32 = 8192;

/// Windows needs its COM apartment here; macOS does not.
pub(crate) struct Apartment;
impl Apartment {
    pub(crate) fn enter() -> Apartment {
        Apartment
    }
}

/// Run heavy work as a utility job, then go back.
pub(crate) fn low_priority<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: changes the calling thread only.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
    let out = f();
    // SAFETY: as above.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_DEFAULT, 0) };
    out
}

#[derive(Debug)]
pub(crate) enum Unavailable {
    NoLanguages,
    Failed(String),
}

fn request() -> objc2::rc::Retained<VNRecognizeTextRequest> {
    let r = VNRecognizeTextRequest::new();
    r.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    r.setUsesLanguageCorrection(true);
    r
}

/// BCP-47 tags Vision reads.
pub(crate) fn languages() -> Result<Vec<String>, String> {
    autoreleasepool(|_| {
        // SAFETY: no preconditions.
        unsafe { request().supportedRecognitionLanguagesAndReturnError() }
            .map(|l| l.iter().map(|t| t.to_string()).collect())
            .map_err(|e| format!("failed: Vision languages: {}", e.code()))
    })
}

pub(crate) struct Engine {
    pub(crate) setting: String,
    pub(crate) tag: String,
    /// In the order Vision should try them; empty = it finds out by itself.
    languages: Vec<String>,
    max: u32,
}

impl Engine {
    /// `"auto"`: the language is detected, with the user's own first. A tag Vision does not have
    /// counts as `"auto"`.
    pub(crate) fn create(setting: &str) -> Result<Engine, Unavailable> {
        let available = languages().map_err(Unavailable::Failed)?;
        if available.is_empty() {
            return Err(Unavailable::NoLanguages);
        }
        let wanted = available.iter().find(|t| t.eq_ignore_ascii_case(setting)).cloned();
        let short = |t: &str| t.split('-').next().unwrap_or(t).to_ascii_lowercase();
        let user = super::locale::preferred_language();
        let own = available.iter().find(|t| short(t) == short(&user)).cloned();
        let (tag, languages) = match (wanted, own) {
            (Some(t), _) => (t.clone(), vec![t]),
            (None, Some(own)) => (own.clone(), [Some(own.clone()), available.iter().find(|t| short(t) == "en" && **t != own).cloned()].into_iter().flatten().collect()),
            (None, None) => ("auto".to_string(), Vec::new()),
        };
        Ok(Engine { setting: setting.to_string(), tag, languages, max: MAX_SIDE })
    }

    #[cfg(test)]
    pub(crate) fn with_max(mut self, max: u32) -> Engine {
        self.max = max;
        self
    }

    /// The text of a PNG. Nothing found = `Ok("")`.
    pub(crate) fn recognize_png(&self, png: &[u8]) -> Result<String, String> {
        let (img, plan) = prepare_gray(png, self.max)?;
        let mut lines = Vec::new();
        if plan.spans.is_empty() {
            let (w, h, px) = tile_pixels(&img, None, None);
            drop(img);
            lines.extend(self.lines(w, h, &px)?.into_iter().map(|l| l.0));
        } else {
            for span in &plan.spans {
                let (w, h, px) = tile_pixels(&img, plan.axis, Some(span));
                for (text, x, y) in self.lines(w, h, &px)? {
                    let (pos, size) = if plan.axis == Some(Axis::X) { x } else { y };
                    if owns(span, pos, size) {
                        lines.push(text);
                    }
                }
            }
        }
        Ok(join_lines(lines))
    }

    /// Lines of a grey picture with their place: `(start, length)` along x and y, in pixels.
    #[allow(clippy::type_complexity)]
    fn lines(&self, w: u32, h: u32, px: &[u8]) -> Result<Vec<(String, (f32, f32), (f32, f32))>, String> {
        autoreleasepool(|_| {
            let image = gray_image(w, h, px).ok_or("failed: picture for Vision")?;
            let request = request();
            if self.languages.is_empty() || !self.setting.eq_ignore_ascii_case(&self.tag) {
                request.setAutomaticallyDetectsLanguage(true);
            }
            if !self.languages.is_empty() {
                let tags: Vec<_> = self.languages.iter().map(|t| NSString::from_str(t)).collect();
                request.setRecognitionLanguages(&NSArray::from_retained_slice(&tags));
            }
            // SAFETY: a valid picture and no options.
            let handler = unsafe {
                VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new())
            };
            let one: &VNRequest = &request;
            handler.performRequests_error(&NSArray::from_slice(&[one])).map_err(|e| format!("failed: Vision: {}", e.code()))?;
            let (fw, fh) = (f64::from(w), f64::from(h));
            Ok(request
                .results()
                .iter()
                .flat_map(|r| r.iter())
                .filter_map(|line| {
                    let text = line.topCandidates(1).firstObject()?.string().to_string();
                    // SAFETY: a plain getter. Parts of the picture, from the bottom left.
                    let b = unsafe { line.boundingBox() };
                    let x = ((b.origin.x * fw) as f32, (b.size.width * fw) as f32);
                    let y = (((1.0 - b.origin.y - b.size.height) * fh) as f32, (b.size.height * fh) as f32);
                    Some((text, x, y))
                })
                .collect())
        })
    }
}

fn gray_image(w: u32, h: u32, px: &[u8]) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    let (w, h) = (w as usize, h as usize);
    if px.len() != w * h {
        return None;
    }
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(px)))?;
    // SAFETY: a constant of CoreGraphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceGenericGray }))?;
    // SAFETY: one byte a pixel, `w` bytes a row, `h` rows: checked above; no decode array.
    unsafe {
        CGImage::new(w, h, 8, 8, w, Some(&space), CGBitmapInfo(0), Some(&provider), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault)
    }
}
