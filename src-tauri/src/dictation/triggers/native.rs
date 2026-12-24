//! `WH_KEYBOARD_LL` / `WH_MOUSE_LL` for the triggers, on their own thread (docs/dictation.md §5.3).
//!
//! The hook callbacks, the timer and the settings all run on this one thread, so [`Engine`] needs
//! no lock: a callback reads the event, asks the engine, queues the result and returns (CLAUDE.md
//! hard rule 3). The thread and each hook exist only while something needs them.

use super::engine::{Engine, Key, World};
use super::grammar::Trigger;
use super::{Job, RECORDING, SESSION};
use crate::logx;
use crate::model::TriggerMode;
use parking_lot::Mutex;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS};
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, HOOKPROC, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WINDOWS_HOOK_ID, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

const WM_WAKE: u32 = WM_APP + 0x4D;
/// Windows drops a slow hook without telling (LowLevelKeyboardProc docs): put it back this often.
const HOOK_REFRESH_MS: u32 = 10_000;
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);

/// What the hooks have to serve now.
#[derive(Clone, Default)]
pub(super) struct Need {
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

struct HookThread {
    id: u32,
    tx: mpsc::Sender<Update>,
    join: std::thread::JoinHandle<()>,
}

static THREAD: Mutex<Option<HookThread>> = Mutex::new(None);

/// Bring the hooks to `need`. Any thread but the hook thread; waits for the result.
pub(super) fn apply(need: Need, jobs: &mpsc::Sender<Job>) -> Result<(), String> {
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
    t.tx.send(Update { need, reply }).map_err(|_| "hook thread gone".to_string())?;
    // SAFETY: a plain message to a thread that made its queue before reporting ready.
    unsafe { PostThreadMessageW(t.id, WM_WAKE, WPARAM(0), LPARAM(0)) }.map_err(|e| format!("hook thread: {e}"))?;
    let result = answer.recv_timeout(REPLY_TIMEOUT).map_err(|_| "hook thread timed out".to_string())?;
    if !wanted {
        if let Some(t) = slot.take() {
            let _ = t.join.join();
        }
    }
    result
}

fn spawn(jobs: mpsc::Sender<Job>) -> Result<HookThread, String> {
    let (tx, rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let join = std::thread::Builder::new()
        .name("liqlip-dictation-hook".into())
        .spawn(move || run(ready_tx, rx, jobs))
        .map_err(|e| format!("spawn: {e}"))?;
    let id = ready_rx.recv_timeout(REPLY_TIMEOUT).map_err(|_| "hook thread did not start".to_string())?;
    Ok(HookThread { id, tx, join })
}

struct State {
    engine: Engine,
    jobs: mpsc::Sender<Job>,
    started: Instant,
    timer: usize,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Ask the engine something, pass on what it decided, re-arm its timer.
fn with_engine<R: Default>(f: impl FnOnce(&mut Engine, u64) -> R) -> R {
    STATE.with(|cell| {
        // The callbacks do not nest (nothing here pumps messages); if they ever did, pass the event.
        let Ok(mut guard) = cell.try_borrow_mut() else { return R::default() };
        let Some(s) = guard.as_mut() else { return R::default() };
        let now = s.started.elapsed().as_millis() as u64;
        s.engine.session = SESSION.load(Ordering::Relaxed);
        s.engine.recording = RECORDING.load(Ordering::Relaxed);
        let r = f(&mut s.engine, now);
        for act in s.engine.drain() {
            let _ = s.jobs.send(Job::Act(act));
        }
        // SAFETY: a thread timer (no window) owned by this thread.
        unsafe {
            if s.timer != 0 {
                let _ = KillTimer(None, s.timer);
                s.timer = 0;
            }
            if let Some(ms) = s.engine.next_tick(now) {
                s.timer = SetTimer(None, 0, ms as u32, None);
            }
        }
        r
    })
}

fn is_down(vk: u32) -> bool {
    // SAFETY: a plain query; the high bit is "down now". Inside a hook callback it is the state
    // before the current event (LowLevelKeyboardProc docs).
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

fn world() -> World {
    World {
        // VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2.
        clicking: [1, 2, 4, 5, 6].into_iter().any(is_down),
        // The secure desktop (UAC, lock screen) cannot be opened by an ordinary process.
        // SAFETY: the handle is closed right away.
        desktop: unsafe {
            OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).map(|h| CloseDesktop(h)).is_ok()
        },
    }
}

/// One of the two hooks: installed or not.
struct Hook {
    id: WINDOWS_HOOK_ID,
    proc: HOOKPROC,
    handle: Option<HHOOK>,
}

impl Hook {
    fn install(&self) -> Result<HHOOK, String> {
        // SAFETY: a global low-level hook with a procedure of this module.
        unsafe {
            let module = GetModuleHandleW(None).map(|h| HINSTANCE(h.0)).ok();
            SetWindowsHookExW(self.id, self.proc, module, 0)
        }
        .map_err(|e| format!("SetWindowsHookExW: {e}"))
    }

    fn set(&mut self, on: bool) -> Result<(), String> {
        if on && self.handle.is_none() {
            self.handle = Some(self.install()?);
        } else if !on {
            self.remove();
        }
        Ok(())
    }

    /// The new hook goes in before the old one is taken out, so no event is missed.
    fn refresh(&mut self) {
        if self.handle.is_none() {
            return;
        }
        match self.install() {
            Ok(h) => {
                self.remove();
                self.handle = Some(h);
            }
            Err(e) => logx::warn("dictation", &format!("hook watchdog: {e}")),
        }
    }

    fn remove(&mut self) {
        if let Some(h) = self.handle.take() {
            // SAFETY: a handle from SetWindowsHookExW on this thread. It fails when Windows has
            // already dropped the hook — nothing to do then.
            let _ = unsafe { UnhookWindowsHookEx(h) };
        }
    }
}

fn run(ready: mpsc::Sender<u32>, rx: mpsc::Receiver<Update>, jobs: mpsc::Sender<Job>) {
    let mut msg = MSG::default();
    // SAFETY: creates this thread's message queue (PostThreadMessage docs) and raises its own
    // priority: every key and mouse event of the system waits for the callbacks below.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        if ready.send(GetCurrentThreadId()).is_err() {
            return;
        }
    }
    STATE.with(|c| *c.borrow_mut() = Some(State { engine: Engine::default(), jobs, started: Instant::now(), timer: 0 }));
    let mut keyboard = Hook { id: WH_KEYBOARD_LL, proc: Some(keyboard_proc), handle: None };
    let mut mouse = Hook { id: WH_MOUSE_LL, proc: Some(mouse_proc), handle: None };
    let mut capture = None;
    // SAFETY: a thread timer owned by this thread, killed below.
    let watchdog = unsafe { SetTimer(None, 0, HOOK_REFRESH_MS, None) };
    'pump: loop {
        // SAFETY: the message loop low-level hooks need on their thread.
        if unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 <= 0 {
            break;
        }
        match msg.message {
            WM_WAKE => {
                while let Ok(Update { need, reply }) = rx.try_recv() {
                    let hooks = keyboard.set(need.keyboard).and(mouse.set(need.mouse));
                    with_engine(|e, now| {
                        e.set_triggers(need.triggers, now);
                        match need.capture {
                            None => e.stop_capture(),
                            // Once per recording: a late update must not arm a finished one again.
                            Some(n) if capture != Some(n) => e.start_capture(now),
                            Some(_) => {}
                        }
                    });
                    capture = need.capture.or(capture);
                    let _ = reply.send(hooks);
                    if !need.keyboard && !need.mouse {
                        break 'pump;
                    }
                }
            }
            WM_TIMER if msg.wParam.0 == watchdog => {
                keyboard.refresh();
                mouse.refresh();
            }
            WM_TIMER => with_engine(|e, now| e.tick(now, world(), &is_down)),
            _ => {
                // SAFETY: msg came from GetMessageW.
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
    keyboard.remove();
    mouse.remove();
    // SAFETY: timers of this thread.
    unsafe {
        let _ = KillTimer(None, watchdog);
        STATE.with(|c| {
            if let Some(s) = c.borrow_mut().take() {
                if s.timer != 0 {
                    let _ = KillTimer(None, s.timer);
                }
            }
        });
    }
}

/// Windows reports sided keys here; programs that inject the generic ones are read by scan code
/// and the extended flag.
fn sided(vk: u32, scan: u32, extended: bool) -> u32 {
    match (vk, extended) {
        (0x10, _) => if scan == 0x36 { 0xA1 } else { 0xA0 },
        (0x11, right) => 0xA2 + u32::from(right),
        (0x12, right) => 0xA4 + u32::from(right),
        _ => vk,
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION lParam points to a KBDLLHOOKSTRUCT.
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // Only OUR injected keys are skipped: Logi Options+ and AutoHotkey inject too, and those
        // are what the user binds.
        let ours = kb.dwExtraInfo == crate::paste::INPUT_TAG;
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let vk = sided(kb.vkCode, kb.scanCode, kb.flags.contains(LLKHF_EXTENDED));
        let swallow = with_engine(|e, now| {
            e.muted = !ours && down && crate::hotkeys::recording();
            e.key(Key { vk, scan: kb.scanCode, down, ours }, now, &is_down)
        });
        if swallow {
            return LRESULT(1);
        }
    }
    // SAFETY: the event goes on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let msg = wparam.0 as u32;
    if code == HC_ACTION as i32 && msg != WM_MOUSEMOVE {
        // SAFETY: for HC_ACTION lParam points to an MSLLHOOKSTRUCT.
        let ms = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        // The high word of mouseData names the X button (MSLLHOOKSTRUCT docs).
        let x = 3 + (ms.mouseData >> 16) as u8;
        let event = match msg {
            WM_MBUTTONDOWN => Some((3, true)),
            WM_MBUTTONUP => Some((3, false)),
            WM_XBUTTONDOWN => Some((x, true)),
            WM_XBUTTONUP => Some((x, false)),
            _ => None,
        };
        let swallow = match event {
            Some((button, down)) => with_engine(|e, now| {
                e.muted = down && crate::hotkeys::recording();
                e.mouse(button, down, now, &is_down)
            }),
            None => {
                if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL) {
                    with_engine(|e, now| e.mouse_used(now));
                }
                false
            }
        };
        if swallow {
            return LRESULT(1);
        }
    }
    // SAFETY: the event goes on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
