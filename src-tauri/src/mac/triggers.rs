//! Dictation keys and buttons: a `CGEventTap` on a thread of its own (the macOS half of
//! `dictation/triggers/native.rs`). It needs the Accessibility permission; without it the thread
//! keeps trying, so the keys work as soon as the user allows them.
//!
//! The rules are those of the Windows hooks: the callback asks the engine, queues the result and
//! returns — every key of the system waits for it.

use super::{app, keys};
use crate::dictation::triggers::engine::{Engine, Key, World};
use crate::dictation::triggers::grammar::Trigger;
use crate::dictation::triggers::{Job, RECORDING, SESSION};
use crate::logx;
use crate::model::TriggerMode;
use objc2_core_foundation::{kCFRunLoopDefaultMode, CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType, CGMouseButton,
};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// The longest nap of the thread; also how soon it sees a new permission.
const NAP: Duration = Duration::from_millis(500);

/// What the tap has to serve now.
#[derive(Clone, Default)]
pub(crate) struct Need {
    pub keyboard: bool,
    pub mouse: bool,
    pub triggers: Vec<(Trigger, TriggerMode)>,
    /// Number of the armed recording.
    pub capture: Option<u64>,
}

struct Update {
    need: Need,
    reply: mpsc::Sender<Result<(), String>>,
}

/// The run loop of the tap thread; `CFRunLoopStop` may be called from any thread.
struct Loop(CFRetained<CFRunLoop>);
// SAFETY: CFRunLoop is documented as thread-safe (Threading Programming Guide).
unsafe impl Send for Loop {}

struct TapThread {
    run_loop: Loop,
    tx: mpsc::Sender<Update>,
    join: std::thread::JoinHandle<()>,
}

static THREAD: Mutex<Option<TapThread>> = Mutex::new(None);

/// Bring the tap to `need`. Any thread but the tap thread; waits for the result.
pub(crate) fn apply(need: Need, jobs: &mpsc::Sender<Job>) -> Result<(), String> {
    let mut slot = THREAD.lock();
    let wanted = need.keyboard || need.mouse;
    if slot.as_ref().is_some_and(|t| t.join.is_finished()) {
        *slot = None;
    }
    if slot.is_none() {
        if !wanted {
            return Ok(());
        }
        *slot = Some(spawn(jobs.clone())?);
    }
    let Some(t) = slot.as_ref() else { return Ok(()) };
    let (reply, answer) = mpsc::channel();
    t.tx.send(Update { need, reply }).map_err(|_| "tap thread gone".to_string())?;
    t.run_loop.0.stop();
    let result = answer.recv_timeout(REPLY_TIMEOUT).map_err(|_| "tap thread timed out".to_string())?;
    if !wanted {
        if let Some(t) = slot.take() {
            let _ = t.join.join();
        }
    }
    result
}

fn spawn(jobs: mpsc::Sender<Job>) -> Result<TapThread, String> {
    let (tx, rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let join = std::thread::Builder::new()
        .name("liqlip-dictation-tap".into())
        .spawn(move || run(ready_tx, rx, jobs))
        .map_err(|e| format!("spawn: {e}"))?;
    let run_loop = ready_rx.recv_timeout(REPLY_TIMEOUT).map_err(|_| "tap thread did not start".to_string())?;
    Ok(TapThread { run_loop, tx, join })
}

struct State {
    engine: Engine,
    jobs: mpsc::Sender<Job>,
    started: Instant,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// macOS switched the tap off (a slow callback, or a key-logger scare).
    static LAPSED: Cell<bool> = const { Cell::new(false) };
}

/// Ask the engine something and pass on what it decided.
fn with_engine<R: Default>(f: impl FnOnce(&mut Engine, u64) -> R) -> R {
    STATE.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return R::default() };
        let Some(s) = guard.as_mut() else { return R::default() };
        let now = s.started.elapsed().as_millis() as u64;
        s.engine.session = SESSION.load(Ordering::Relaxed);
        s.engine.recording = RECORDING.load(Ordering::Relaxed);
        let r = f(&mut s.engine, now);
        for act in s.engine.drain() {
            crate::logx::warn("trace", &format!("act {act:?}")); // TRACE
            let _ = s.jobs.send(Job::Act(act));
        }
        r
    })
}

/// A modifier that another program presses (a remapper, remote control) changes the flags only.
fn is_down(vk: u32) -> bool {
    let flags = || CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).0;
    keys::is_down(vk as u16) || keys::device_bit(vk as u16).is_some_and(|bit| flags() & bit != 0)
}

fn world() -> World {
    let down = |b| CGEventSource::button_state(CGEventSourceStateID::HIDSystemState, CGMouseButton(b));
    World { clicking: (0..5).any(down), desktop: !app::is_locked() }
}

/// The tap with its place in the run loop.
struct Tap {
    port: CFRetained<CFMachPort>,
    _source: CFRetained<CFRunLoopSource>,
    wants: (bool, bool),
}

impl Tap {
    fn new(wants: (bool, bool)) -> Result<Tap, String> {
        if !app::ask_for_trust() {
            return Err("no Accessibility permission".into());
        }
        let bit = |t: CGEventType| 1u64 << t.0;
        let mut mask = 0;
        if wants.0 {
            mask |= bit(CGEventType::KeyDown) | bit(CGEventType::KeyUp) | bit(CGEventType::FlagsChanged);
        }
        // Clicks and the wheel matter to the keyboard rules as well: Ctrl + click is no dictation.
        mask |= bit(CGEventType::LeftMouseDown) | bit(CGEventType::RightMouseDown) | bit(CGEventType::ScrollWheel);
        if wants.1 {
            mask |= bit(CGEventType::OtherMouseDown) | bit(CGEventType::OtherMouseUp);
        }
        // SAFETY: a callback of the right signature that uses no user data.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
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
        Ok(Tap { port, _source: source, wants })
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.port, false);
        self.port.invalidate(); // takes the source out of the run loop too
    }
}

fn run(ready: mpsc::Sender<Loop>, rx: mpsc::Receiver<Update>, jobs: mpsc::Sender<Job>) {
    // SAFETY: changes the calling thread only: every key of the system waits for it.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
    let Some(current) = CFRunLoop::current() else { return };
    if ready.send(Loop(current)).is_err() {
        return;
    }
    STATE.with(|c| *c.borrow_mut() = Some(State { engine: Engine::default(), jobs, started: Instant::now() }));
    let (mut tap, mut wants, mut capture): (Option<Tap>, _, _) = (None, (false, false), None);
    // An update that woke the thread out of its nap without a tap.
    let mut early: Option<Update> = None;
    'live: loop {
        while let Some(Update { need, reply }) = early.take().or_else(|| rx.try_recv().ok()) {
            wants = (need.keyboard, need.mouse);
            let mut result = Ok(());
            if tap.as_ref().map(|t| t.wants) != Some(wants) {
                tap = None;
                if wants != (false, false) {
                    match Tap::new(wants) {
                        Ok(t) => tap = Some(t),
                        Err(e) => result = Err(e),
                    }
                }
            }
            with_engine(|e, now| {
                crate::logx::warn("trace", &format!("need {:?}", need.triggers));
                e.set_triggers(need.triggers, now);
                match need.capture {
                    None => e.stop_capture(),
                    // Once per recording: a late update must not arm a finished one again.
                    Some(n) if capture != Some(n) => e.start_capture(now),
                    Some(_) => {}
                }
            });
            capture = need.capture.or(capture);
            let _ = reply.send(result);
            if wants == (false, false) {
                break 'live;
            }
        }
        let due = with_engine(|e, now| e.next_tick(now)).map(Duration::from_millis);
        let nap = due.unwrap_or(NAP).min(NAP);
        let since = Instant::now();
        if let Some(t) = &tap {
            // SAFETY: a constant of CoreFoundation.
            CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, nap.as_secs_f64(), true);
            if LAPSED.take() {
                logx::warn("dictation", "the event tap was switched off; on again");
                CGEvent::tap_enable(&t.port, true);
            }
        } else {
            early = rx.recv_timeout(nap).ok();
            if early.is_none() && app::trusted() {
                tap = Tap::new(wants).inspect_err(|e| logx::warn("dictation", e)).ok();
            }
        }
        if due.is_some_and(|d| since.elapsed() >= d) {
            with_engine(|e, now| { let w = world(); crate::logx::warn("trace", &format!("tick clicking {} desktop {} ralt {}", w.clicking, w.desktop, is_down(0xA5))); e.tick(now, w, &is_down) });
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
    let swallow = handle(kind, unsafe { event.as_ref() });
    if swallow { std::ptr::null_mut() } else { event.as_ptr() }
}

fn handle(kind: CGEventType, event: &CGEvent) -> bool {
    let field = |f| CGEvent::integer_value_field(Some(event), f);
    let ours = field(CGEventField::EventSourceUserData) == crate::paste::INPUT_TAG as i64;
    if kind == CGEventType::FlagsChanged {
        crate::logx::warn("trace", &format!("flags code {} flags {:x} ours {ours} user {} rec {}", field(CGEventField::KeyboardEventKeycode), CGEvent::flags(Some(event)).0, field(CGEventField::EventSourceUserData), crate::hotkeys::recording()));
    }
    let key = |vk: u16, down: bool, repeat: bool| {
        with_engine(|e, now| {
            e.muted = !ours && down && crate::hotkeys::recording();
            // The engine wants the state BEFORE the event, and the keyboard has moved on.
            let before = |other: u32| if other == u32::from(vk) { !down || repeat } else { is_down(other) };
            e.key(Key { vk: u32::from(vk), scan: 0, down, ours }, now, &before)
        })
    };
    match kind {
        CGEventType::KeyDown | CGEventType::KeyUp => {
            let Some(vk) = keys::to_vk(field(CGEventField::KeyboardEventKeycode) as u16) else { return false };
            key(vk, kind == CGEventType::KeyDown, field(CGEventField::KeyboardEventAutorepeat) != 0)
        }
        CGEventType::FlagsChanged => {
            let Some(vk) = keys::to_vk(field(CGEventField::KeyboardEventKeycode) as u16) else { return false };
            match keys::device_bit(vk) {
                Some(bit) => key(vk, CGEvent::flags(Some(event)).0 & bit != 0, false),
                // Caps Lock reports the lamp, not the key: one event for a whole press.
                None => key(vk, true, false) | key(vk, false, false),
            }
        }
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => {
            // 2 = the wheel, 3 and 4 = the side buttons; ours are numbered from 1.
            let Ok(button) = u8::try_from(field(CGEventField::MouseEventButtonNumber) + 1) else { return false };
            let down = kind == CGEventType::OtherMouseDown;
            (3..=5).contains(&button)
                && with_engine(|e, now| {
                    e.muted = down && crate::hotkeys::recording();
                    e.mouse(button, down, now, &is_down)
                })
        }
        _ => {
            with_engine(|e, now| e.mouse_used(now));
            false
        }
    }
}

