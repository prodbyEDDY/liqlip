//! The macOS half of `paste/dragout.rs`: an `NSDraggingSession` out of the shelf.

use super::pasteboard as board;
use crate::model::DragOutcome;
use crate::paste::dragout::DragContent;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent, NSEventModifierFlags,
    NSEventType, NSImage, NSPasteboardItem, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSData, NSObject, NSObjectProtocol, NSProcessInfo, NSString};
use std::cell::RefCell;

type Done = Box<dyn FnOnce(Result<DragOutcome, String>) + Send>;

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LiqlipDragSource"]
    #[ivars = RefCell<Option<Done>>]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn mask(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &NSDraggingSession, _: CGPoint, operation: NSDragOperation) {
            if let Some(done) = self.ivars().take() {
                done(Ok(if operation.is_empty() { DragOutcome::Cancelled } else { DragOutcome::Dropped }));
            }
        }
    }
);

thread_local! {
    /// The source of the last drag: the session does not promise to keep it.
    static LAST: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
}

/// The longest side of the picture under the pointer, points.
const PREVIEW: f64 = 128.0;
const ICON: f64 = 32.0;

fn scaled(size: CGSize, max: f64) -> CGSize {
    let long = size.width.max(size.height).max(1.0);
    let k = (max / long).min(1.0);
    CGSize { width: (size.width * k).max(1.0), height: (size.height * k).max(1.0) }
}

/// The items to drag, with their pictures.
fn items(content: &DragContent) -> Vec<(Retained<NSPasteboardItem>, Option<Retained<NSImage>>, CGSize)> {
    match content {
        DragContent::Text(text) => {
            let item = NSPasteboardItem::new();
            item.setString_forType(&NSString::from_str(text), &NSString::from_str(board::TEXT));
            let icon = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str("text.alignleft"), None);
            let size = icon.as_ref().map_or(CGSize { width: ICON, height: ICON }, |i| i.size());
            vec![(item, icon, size)]
        }
        DragContent::Paths { paths, image } => paths
            .iter()
            .filter_map(|p| {
                let (item, path) = (board::file_item(p)?, NSString::from_str(p));
                let picture = image.then(|| NSImage::initWithContentsOfFile(NSImage::alloc(), &path)).flatten();
                if picture.is_some() {
                    // Pages that take a picture but no file.
                    if let Ok(png) = std::fs::read(p) {
                        item.setData_forType(&NSData::with_bytes(&png), &NSString::from_str(board::PNG));
                    }
                }
                let size = picture.as_ref().map_or(CGSize { width: ICON, height: ICON }, |i| scaled(i.size(), PREVIEW));
                let picture = picture.unwrap_or_else(|| NSWorkspace::sharedWorkspace().iconForFile(&path));
                Some((item, Some(picture), size))
            })
            .collect(),
    }
}

/// Disk checks before the drag.
pub fn prepare(content: DragContent) -> Result<DragContent, String> {
    match content {
        DragContent::Paths { paths, image } => {
            let paths: Vec<String> = paths.into_iter().filter(|p| std::path::Path::new(p).exists()).collect();
            if paths.is_empty() {
                return Err("not_found: the files no longer exist".into());
            }
            Ok(DragContent::Paths { paths, image })
        }
        text => Ok(text),
    }
}

/// Start the drag from the window under the pointer; `done` is called when it ends.
pub fn start(content: DragContent, done: Done) {
    super::post(move |mtm| {
        let source = Source::alloc(mtm).set_ivars(RefCell::new(Some(done)));
        // SAFETY: NSObject's `init`.
        let source: Retained<Source> = unsafe { msg_send![super(source), init] };
        if let Err(outcome) = begin(&source, &content, mtm) {
            if let Some(done) = source.ivars().take() {
                done(outcome);
            }
            return;
        }
        LAST.with(|l| *l.borrow_mut() = Some(source));
    });
}

fn begin(source: &Source, content: &DragContent, mtm: MainThreadMarker) -> Result<(), Result<DragOutcome, String>> {
    // Released while we were getting ready: a drag started now would stick to the pointer.
    if NSEvent::pressedMouseButtons() & 1 == 0 {
        return Err(Ok(DragOutcome::Cancelled));
    }
    let failed = |what: &str| Err(format!("failed: drag: {what}"));
    let mouse = NSEvent::mouseLocation();
    let windows = NSApplication::sharedApplication(mtm).windows();
    let inside = |f: CGRect| {
        mouse.x >= f.origin.x && mouse.y >= f.origin.y && mouse.x < f.origin.x + f.size.width && mouse.y < f.origin.y + f.size.height
    };
    let Some(window) = windows.iter().find(|w| w.isVisible() && w.isKeyWindow()).or_else(|| windows.iter().find(|w| w.isVisible() && inside(w.frame())))
    else {
        return Err(failed("no window"));
    };
    let Some(view) = window.contentView() else { return Err(failed("no view")) };
    let at = window.convertPointFromScreen(mouse);
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDragged,
        at,
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    );
    let Some(event) = event else { return Err(failed("no event")) };
    let local = view.convertPoint_fromView(at, None);
    let dragged: Vec<Retained<NSDraggingItem>> = items(content)
        .into_iter()
        .map(|(writer, picture, size)| {
            let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*writer));
            let origin = CGPoint { x: local.x - size.width / 2.0, y: local.y - size.height / 2.0 };
            // SAFETY: the contents are an NSImage, one of the documented kinds.
            unsafe { item.setDraggingFrame_contents(CGRect { origin, size }, picture.as_deref().map(|p| p as &objc2::runtime::AnyObject)) };
            item
        })
        .collect();
    if dragged.is_empty() {
        return Err(failed("nothing to drag"));
    }
    view.beginDraggingSessionWithItems_event_source(&NSArray::from_retained_slice(&dragged), &event, ProtocolObject::from_ref(source));
    Ok(())
}
