//! Snippet keywords: a `CGEventTap` on a thread of its own (the macOS half of `expand/native.rs`).
//! It exists only while some snippet has a keyword and never swallows or changes a key. Like the
//! dictation keys it needs the Accessibility permission and starts as soon as it is there.

use super::{app, keys, locale};
use crate::expand::engine::{Engine, Hit, Stroke, Typed, LAYOUTS};
use crate::expand::{Found, STROKES};
use crate::logx;
use objc2_core_foundation::{kCFRunLoopDefaultMode, CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

const VK_BACK: u16 = 0x08;
/// How soon the thread sees new keywords, a new permission and another input source.
const NAP: Duration = Duration::from_millis(500);

type Keywords = Vec<(i64, String)>;

struct TapThread {
    tx: mpsc::Sender<Keywords>,
    join: std::thread::JoinHandle<()>,
}

static THREAD: Mutex<Option<TapThread>> = Mutex::new(None);

/// Watch for `keywords`; none = no thread and no tap. Not from the tap thread.
pub(crate) fn apply(keywords: Keywords, found: &mpsc::Sender<Found>) -> Result<(), String> {
    let mut slot = THREAD.lock();
    if slot.as_ref().is_some_and(|t| t.join.is_finished()) {
        *slot = None;
    }
    let done = keywords.is_empty();
    if slot.is_none() {
        if done {
            return Ok(());
        }
        let (tx, rx) = mpsc::channel();
        let found = found.clone();
        let join = std::thread::Builder::new()
            .name("liqlip-expand-tap".into())
            .spawn(move || run(rx, found))
            .map_err(|e| format!("spawn: {e}"))?;
        *slot = Some(TapThread { tx, join });
    }
    if let Some(t) = slot.as_ref() {
        t.tx.send(keywords).map_err(|_| "tap thread gone".to_string())?;
    }
    if done {
        // It leaves within a nap; nobody has to wait for it.
        *slot = None;
    }
    Ok(())
}

struct State {
    engine: Engine,
    found: mpsc::Sender<Found>,
    layouts: Vec<locale::Layout>,
    /// The input source composes its text: the keys are not what appears.
    composes: bool,
    /// The app of the last key.
    front: i32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// macOS switched the tap off.
    static LAPSED: Cell<bool> = const { Cell::new(false) };
}

fn with_state(f: impl FnOnce(&mut State)) {
    STATE.with(|c| {
        if let Ok(mut s) = c.try_borrow_mut() {
            if let Some(s) = s.as_mut() {
                f(s);
            }
        }
    });
}

impl State {
    fn key(&mut self, event: &CGEvent) {
        STROKES.fetch_add(1, Ordering::SeqCst);
        let t0 = std::time::Instant::now();
        let front = app::front_pid();
        crate::logx::warn("trace", &format!("key front {front} me {} was {} composes {} in {} us", app::me(), self.front, self.composes, t0.elapsed().as_micros()));
        if front != self.front {
            self.front = front;
            self.engine.reset();
        }
        // Our own windows: the keyword is being edited there, or looked for in the shelf.
        if front == 0 || front == app::me() || crate::hotkeys::recording() || self.composes {
            self.engine.reset();
            return;
        }
        let read = self.read(event);
        crate::logx::warn("trace", &format!("stroke {}", match &read { Stroke::Char(t) => format!("char {:?}", t.chars), Stroke::Break => "break".into(), Stroke::Backspace => "back".into() }));
        if let Some(Hit { snippet, erase }) = self.engine.stroke(read) {
            crate::logx::warn("trace", &format!("hit {snippet}"));
            let _ = self.found.send(Found { snippet, erase, window: front as isize, strokes: STROKES.load(Ordering::SeqCst) });
        }
    }

    fn read(&self, event: &CGEvent) -> Stroke {
        let flags = CGEvent::flags(Some(event));
        let has = |f| flags.contains(f);
        // Option types characters on a Mac; Control and Command make shortcuts.
        if has(CGEventFlags::MaskControl) || has(CGEventFlags::MaskCommand) {
            return Stroke::Break;
        }
        let code = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode) as u16;
        let option = has(CGEventFlags::MaskAlternate);
        if keys::to_vk(code) == Some(VK_BACK) {
            return if option { Stroke::Break } else { Stroke::Backspace };
        }
        let mut buf = [0u16; 4];
        let mut len = 0;
        // SAFETY: valid buffers.
        unsafe { CGEvent::keyboard_get_unicode_string(Some(event), buf.len() as _, &mut len, buf.as_mut_ptr()) };
        // Arrows and function keys are in the private use area; a dead key gives nothing.
        let shown = (len == 1).then(|| char::from_u32(u32::from(buf[0]))).flatten();
        let Some(c) = shown.filter(|c| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(c)) else { return Stroke::Break };
        let mut chars = [None; LAYOUTS];
        chars[0] = Some(c);
        let modifiers = u32::from(has(CGEventFlags::MaskShift)) * 2 + u32::from(has(CGEventFlags::MaskAlphaShift)) * 4 + u32::from(option) * 8;
        for (slot, layout) in chars[1..].iter_mut().zip(&self.layouts) {
            *slot = layout.char_of(code, modifiers);
        }
        Stroke::Char(Typed { chars })
    }
}

/// The tap with its place in the run loop.
struct Tap {
    port: CFRetained<CFMachPort>,
    _source: CFRetained<CFRunLoopSource>,
}

impl Tap {
    fn new() -> Result<Tap, String> {
        let bit = |t: CGEventType| 1u64 << t.0;
        let mask = bit(CGEventType::KeyDown)
            | bit(CGEventType::LeftMouseDown)
            | bit(CGEventType::RightMouseDown)
            | bit(CGEventType::OtherMouseDown);
        // An active tap: a listening one would need "Input Monitoring" on top of Accessibility.
        // SAFETY: a callback of the right signature that uses no user data.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::TailAppendEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(on_event),
                std::ptr::null_mut(),
            )
        }
        .ok_or("CGEventTapCreate failed")?;
        let source = CFMachPort::new_run_loop_source(None, Some(&port), 0).ok_or("no run loop source")?;
        let current = CFRunLoop::current().ok_or("no run loop")?;
        // SAFETY: a constant of CoreFoundation.
        current.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        CGEvent::tap_enable(&port, true);
        Ok(Tap { port, _source: source })
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.port, false);
        self.port.invalidate(); // takes the source out of the run loop too
    }
}

fn run(rx: mpsc::Receiver<Keywords>, found: mpsc::Sender<Found>) {
    // SAFETY: changes the calling thread only: every key of the system waits for it.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
    STATE.with(|c| *c.borrow_mut() = Some(State { engine: Engine::default(), found, layouts: Vec::new(), composes: false, front: 0 }));
    let mut tap: Option<Tap> = None;
    // The input sources belong to the main thread; it is asked, never waited for.
    let (sources, answers) = mpsc::channel();
    'live: loop {
        loop {
            match rx.try_recv() {
                Ok(keywords) if keywords.is_empty() => break 'live,
                Ok(keywords) => with_state(|s| s.engine.set_keywords(&keywords)),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break 'live,
            }
        }
        if let Some((layouts, composes)) = answers.try_iter().last() {
            with_state(|s| {
                if s.layouts != layouts || s.composes != composes {
                    s.engine.reset();
                }
                s.layouts = layouts;
                s.composes = composes;
            });
        }
        let to = sources.clone();
        super::post(move |mtm| {
            let _ = to.send(locale::layouts(mtm, LAYOUTS - 1));
        });
        if let Some(t) = &tap {
            // SAFETY: a constant of CoreFoundation.
            CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, NAP.as_secs_f64(), false);
            if LAPSED.take() {
                logx::warn("expand", "the event tap was switched off; on again");
                CGEvent::tap_enable(&t.port, true);
                with_state(|s| s.engine.reset());
            }
        } else if app::trusted() {
            match Tap::new() {
                Ok(t) => tap = Some(t),
                Err(e) => {
                    logx::warn("expand", &e);
                    std::thread::sleep(NAP * 10);
                }
            }
        } else {
            std::thread::sleep(NAP);
        }
    }
    drop(tap);
    STATE.with(|c| *c.borrow_mut() = None);
}

unsafe extern "C-unwind" fn on_event(_: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, _: *mut c_void) -> *mut CGEvent {
    if matches!(kind, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
        LAPSED.set(true);
        return event.as_ptr();
    }
    // SAFETY: a live event for the length of the call.
    let e = unsafe { event.as_ref() };
    let ours = CGEvent::integer_value_field(Some(e), CGEventField::EventSourceUserData) == crate::paste::INPUT_TAG as i64;
    if kind == CGEventType::KeyDown && !ours {
        with_state(|s| s.key(e));
    } else {
        // A click, or our own paste: what is before the caret is no longer what was typed.
        with_state(|s| s.engine.reset());
    }
    event.as_ptr()
}
