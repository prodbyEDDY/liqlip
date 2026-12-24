//! Global shortcuts: Carbon `RegisterEventHotKey` (the only public way that needs no permission)
//! and the recorder of the settings window. The names are those of `hotkeys/native.rs`.
//!
//! Carbon events arrive on the main thread, so the registrations live there too. macOS does not
//! tell when another app has the same chord: both get it.

use super::keys;
use crate::hotkeys::combo::{self, Combo, Mods, Slots, SLOTS};
use crate::hotkeys::{schedule, Job, ACTIONS, CAPTURE};
use crate::logx;
use crate::model::SettingsErrorCode;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::mpsc;

pub(crate) enum Request {
    Apply { prev: Slots<Option<Combo>>, want: Slots<Option<Combo>>, reply: mpsc::Sender<Slots<Option<SettingsErrorCode>>> },
    Status { reply: mpsc::Sender<Slots<Option<SettingsErrorCode>>> },
    Suspend { reply: mpsc::Sender<()> },
    Resume { reply: mpsc::Sender<()> },
}

/// Hand a request to the main thread and wait for the answer.
pub(crate) fn request<T: Send>(make: impl FnOnce(mpsc::Sender<T>) -> Request) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    let request = make(tx);
    super::main(move |_| ENGINE.with(|e| e.borrow_mut().handle(request))).ok_or("the main thread is busy")?;
    rx.try_recv().map_err(|_| "no answer".to_string())
}

// ── Carbon (HIToolbox/CarbonEvents.h) ───────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, handler: Handler, n: usize, types: *const EventType, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, mods: u32, id: HotKeyId, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(event: *mut c_void, name: u32, kind: u32, actual: *mut u32, size: usize, actual_size: *mut usize, out: *mut c_void) -> i32;
}

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

const SIGNATURE: u32 = code(b"LQLP");
const EVENT_CLASS_KEYBOARD: u32 = code(b"keyb");
const EVENT_HOT_KEY_PRESSED: u32 = 5;
const PARAM_DIRECT_OBJECT: u32 = code(b"----");
const TYPE_HOT_KEY_ID: u32 = code(b"hkid");
const EVENT_HOT_KEY_EXISTS: i32 = -9878;

fn carbon_mods(m: Mods) -> u32 {
    // cmdKey, shiftKey, optionKey, controlKey (HIToolbox/Events.h).
    [(m.win, 0x100), (m.shift, 0x200), (m.alt, 0x800), (m.ctrl, 0x1000)].into_iter().filter(|p| p.0).map(|p| p.1).sum()
}

unsafe extern "C" fn pressed(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    // SAFETY: a hot-key event carries its id as the direct object; `id` has its size.
    let r = unsafe {
        GetEventParameter(event, PARAM_DIRECT_OBJECT, TYPE_HOT_KEY_ID, null_mut(), size_of::<HotKeyId>(), null_mut(), (&raw mut id).cast())
    };
    if r == 0 && id.signature == SIGNATURE {
        if let Some(action) = ACTIONS.get(id.id as usize) {
            schedule(Job::Action(*action));
        }
    }
    0
}

#[derive(Default)]
struct Engine {
    listening: bool,
    keys: Slots<Option<NonNull<c_void>>>,
    live: Slots<Option<Combo>>,
    want: Slots<Option<Combo>>,
    suspended: bool,
}

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::default();
    static RECORDER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

impl Engine {
    fn listen(&mut self) {
        if self.listening {
            return;
        }
        let kind = EventType { class: EVENT_CLASS_KEYBOARD, kind: EVENT_HOT_KEY_PRESSED };
        // SAFETY: main thread; the type list is copied, the handler is a static function.
        let r = unsafe { InstallEventHandler(GetApplicationEventTarget(), pressed, 1, &kind, null_mut(), null_mut()) };
        self.listening = r == 0;
        if r != 0 {
            logx::warn("hotkeys", &format!("InstallEventHandler: {r}"));
        }
    }

    fn register(keys: &mut Slots<Option<NonNull<c_void>>>, slot: usize, c: Combo) -> Result<(), SettingsErrorCode> {
        // A modifier as the main key cannot be a hot key, and some keys (PrtSc) are not there.
        let code = (combo::sided_modifier_token(c.vk).is_none()).then(|| keys::from_vk(c.vk as u16)).flatten().ok_or(SettingsErrorCode::Invalid)?;
        let mut key = null_mut();
        // SAFETY: main thread; `key` receives the registration.
        let r = unsafe {
            RegisterEventHotKey(u32::from(code), carbon_mods(c.mods), HotKeyId { signature: SIGNATURE, id: slot as u32 }, GetApplicationEventTarget(), 0, &mut key)
        };
        match r {
            0 => {
                keys[slot] = NonNull::new(key);
                Ok(())
            }
            EVENT_HOT_KEY_EXISTS => Err(SettingsErrorCode::Taken),
            r => {
                logx::warn("hotkeys", &format!("RegisterEventHotKey slot {slot}: {r}"));
                Err(SettingsErrorCode::Invalid)
            }
        }
    }

    fn unregister(keys: &mut Slots<Option<NonNull<c_void>>>, slot: usize) {
        if let Some(key) = keys[slot].take() {
            // SAFETY: a live registration of ours, released once.
            unsafe { UnregisterEventHotKey(key.as_ptr()) };
        }
    }

    fn reconcile(&mut self, prev: Slots<Option<Combo>>, want: Slots<Option<Combo>>) -> Slots<Option<SettingsErrorCode>> {
        self.listen();
        let keys = RefCell::new(&mut self.keys);
        let (live, errors) = combo::reconcile(
            self.live,
            prev,
            want,
            &mut |slot, c| Self::register(&mut keys.borrow_mut(), slot, c),
            &mut |slot, _| Self::unregister(&mut keys.borrow_mut(), slot),
        );
        self.live = live;
        self.want = std::array::from_fn(|i| if errors[i].is_none() { want[i] } else { live[i].or(prev[i]) });
        errors
    }

    fn resume(&mut self) {
        if !std::mem::take(&mut self.suspended) {
            return;
        }
        for i in 0..SLOTS {
            if self.live[i].is_some_and(|c| Self::register(&mut self.keys, i, c).is_err()) {
                self.live[i] = None;
            }
        }
    }

    fn handle(&mut self, request: Request) {
        match request {
            Request::Apply { prev, want, reply } => {
                self.resume();
                let _ = reply.send(self.reconcile(prev, want));
            }
            Request::Status { reply } => {
                let want = self.want;
                let _ = reply.send(if self.suspended || self.live == want { [None; SLOTS] } else { self.reconcile(want, want) });
            }
            Request::Suspend { reply } => {
                if !std::mem::replace(&mut self.suspended, true) {
                    (0..SLOTS).for_each(|i| Self::unregister(&mut self.keys, i));
                }
                let _ = reply.send(());
            }
            Request::Resume { reply } => {
                self.resume();
                let _ = reply.send(());
            }
        }
    }
}

// ── Recorder ────────────────────────────────────────────────────────────────

/// Chords never need a hook here.
pub(crate) fn has_hook_bindings() -> bool {
    false
}

/// Watch the keys our own windows get while a chord is recorded.
pub(crate) fn sync_hook(needed: bool) -> Result<(), String> {
    super::main(move |_| {
        RECORDER.with(|r| {
            let mut r = r.borrow_mut();
            if needed && r.is_none() {
                let watch = RcBlock::new(|event: NonNull<NSEvent>| {
                    // SAFETY: a live event for the length of the call.
                    let swallow = record(unsafe { event.as_ref() });
                    if swallow { null_mut() } else { event.as_ptr() }
                });
                // SAFETY: the block has the documented signature.
                *r = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown | NSEventMask::FlagsChanged, &watch) };
            } else if !needed {
                if let Some(monitor) = r.take() {
                    // SAFETY: the object `addLocalMonitor…` returned.
                    unsafe { NSEvent::removeMonitor(&monitor) };
                }
            }
            if needed && r.is_none() { Err("no event monitor".to_string()) } else { Ok(()) }
        })
    })
    .ok_or("the main thread is busy")?
}

fn mods(flags: NSEventModifierFlags) -> Mods {
    Mods {
        ctrl: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        shift: flags.contains(NSEventModifierFlags::Shift),
        win: flags.contains(NSEventModifierFlags::Command),
    }
}

/// One key while the recorder is armed; `true` = the window must not see it. A chord made only of
/// modifiers cannot be a hot key on a Mac and is not offered.
fn record(event: &NSEvent) -> bool {
    if event.r#type() != NSEventType::KeyDown {
        return false;
    }
    let mut armed = CAPTURE.lock();
    if armed.is_none() {
        return false;
    }
    let Some(vk) = keys::to_vk(event.keyCode()).map(u32::from) else { return true };
    let mods = mods(event.modifierFlags());
    let chord = if vk == combo::VK_ESCAPE && !mods.any() {
        String::new() // cancelled
    } else {
        match combo::vk_token(vk) {
            Some(token) => combo::combo_string(mods, &token),
            None => return true,
        }
    };
    *armed = None;
    drop(armed);
    schedule(Job::Captured(chord));
    true
}

