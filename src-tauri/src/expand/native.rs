//! `WH_KEYBOARD_LL` for snippet keywords, on its own thread (ARCHITECTURE §6.10).
//!
//! The thread and the hook exist only while some snippet has a keyword. Nothing is ever swallowed:
//! the callback reads the key as a character, asks the engine, queues a hit and returns (CLAUDE.md
//! hard rule 3). The mouse hook is in only while the beginning of a keyword is on the screen: a
//! click then moves the caret away from it.

use super::engine::{Engine, Hit, Stroke, Typed, LAYOUTS};
use super::{Found, STROKES};
use crate::logx;
use parking_lot::Mutex;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyboardLayoutList, ToUnicodeEx, HKL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, KillTimer, PeekMessageW,
    PostThreadMessageW, SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, HOOKPROC,
    KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WINDOWS_HOOK_ID, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_TIMER,
};

/// New keywords are waiting / the mouse hook is wanted (`wParam` 1) or not (0).
const WM_WAKE: u32 = WM_APP + 0x4E;
const WM_MOUSE: u32 = WM_APP + 0x4F;
/// Windows drops a slow hook without telling (LowLevelKeyboardProc docs): put it back this often.
/// The installed layouts are read again at the same time.
const REFRESH_MS: u32 = 10_000;
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);

const VK_BACK: u32 = 0x08;
const VK_SHIFT: usize = 0x10;
const VK_CONTROL: usize = 0x11;
const VK_MENU: usize = 0x12;
/// Do not touch the keyboard state, so dead keys go on working in the user's window (ToUnicodeEx:
/// "If bit 2 is set, keyboard state is not changed (Windows 10, version 1607 and newer)").
const KEEP_STATE: u32 = 1 << 2;

type Keywords = Vec<(i64, String)>;

struct HookThread {
    id: u32,
    tx: mpsc::Sender<Keywords>,
    join: std::thread::JoinHandle<()>,
}

static THREAD: Mutex<Option<HookThread>> = Mutex::new(None);

/// Watch for `keywords`; none = no thread and no hook. Not from the hook thread.
pub(super) fn apply(keywords: Keywords, found: &mpsc::Sender<Found>) -> Result<(), String> {
    let mut slot = THREAD.lock();
    if slot.as_ref().is_some_and(|t| t.join.is_finished()) {
        *slot = None;
    }
    let done = keywords.is_empty();
    if slot.is_none() {
        if done {
            return Ok(());
        }
        *slot = Some(spawn(found.clone())?);
    }
    let Some(t) = slot.as_ref() else { return Ok(()) };
    t.tx.send(keywords).map_err(|_| "hook thread gone".to_string())?;
    // SAFETY: a plain message to a thread that made its queue before reporting ready.
    unsafe { PostThreadMessageW(t.id, WM_WAKE, WPARAM(0), LPARAM(0)) }.map_err(|e| format!("hook thread: {e}"))?;
    if done {
        if let Some(t) = slot.take() {
            let _ = t.join.join();
        }
    }
    Ok(())
}

fn spawn(found: mpsc::Sender<Found>) -> Result<HookThread, String> {
    let (tx, rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let join = std::thread::Builder::new()
        .name("liqlip-expand-hook".into())
        .spawn(move || run(ready_tx, rx, found))
        .map_err(|e| format!("spawn: {e}"))?;
    let id = ready_rx.recv_timeout(REPLY_TIMEOUT).map_err(|_| "hook thread did not start".to_string())??;
    Ok(HookThread { id, tx, join })
}

struct State {
    engine: Engine,
    found: mpsc::Sender<Found>,
    layouts: Vec<HKL>,
    thread: u32,
    /// The window of the last key and whether it is one of ours.
    window: isize,
    own: bool,
    mouse_wanted: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R: Default>(f: impl FnOnce(&mut State) -> R) -> R {
    // The callbacks do not nest; if they ever did, the event just passes.
    STATE.with(|c| c.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)).unwrap_or_default())
}

impl State {
    /// A key went down.
    fn key(&mut self, vk: u32, scan: u32) {
        STROKES.fetch_add(1, Ordering::SeqCst);
        // SAFETY: plain queries; a window that is gone gives thread 0.
        let (hwnd, thread, pid) = unsafe {
            let hwnd = GetForegroundWindow();
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            (hwnd.0 as isize, thread, pid)
        };
        if hwnd != self.window {
            self.window = hwnd;
            // SAFETY: trivial.
            self.own = pid == unsafe { GetCurrentProcessId() };
            self.engine.reset();
        }
        // Our own windows: the keyword is being edited there, or looked for in the shelf.
        if self.own || hwnd == 0 || crate::hotkeys::recording() {
            self.engine.reset();
            return;
        }
        // SAFETY: a plain query.
        let active = unsafe { GetKeyboardLayout(thread) };
        let stroke = if vk == VK_BACK && !down(VK_CONTROL) && !down(VK_MENU) { Stroke::Backspace } else { self.read(vk, scan, active) };
        if let Some(Hit { snippet, erase }) = self.engine.stroke(stroke) {
            let _ = self.found.send(Found { snippet, erase, window: hwnd, strokes: STROKES.load(Ordering::SeqCst) });
        }
        self.want_mouse();
    }

    fn read(&self, vk: u32, scan: u32, active: HKL) -> Stroke {
        let (shift, ctrl, alt) = (down(VK_SHIFT), down(VK_CONTROL), down(VK_MENU));
        // Ctrl + Alt together is AltGr and may give a character; one of them alone, or Win, is a
        // shortcut.
        if ctrl != alt || down(0x5B) || down(0x5C) || composes(active) {
            return Stroke::Break;
        }
        let mut keys = [0u8; 256];
        keys[VK_SHIFT] = u8::from(shift) << 7;
        keys[VK_CONTROL] = u8::from(ctrl) << 7;
        keys[VK_MENU] = u8::from(alt) << 7;
        let Some(c) = char_of(vk, scan, &keys, active) else { return Stroke::Break };
        let mut chars = [None; LAYOUTS];
        chars[0] = Some(c);
        // The full list in its own order: a slot means the same layout for every key.
        for (slot, layout) in chars[1..].iter_mut().zip(&self.layouts) {
            *slot = char_of(vk, scan, &keys, *layout);
        }
        Stroke::Char(Typed { chars })
    }

    fn want_mouse(&mut self) {
        let want = self.engine.partial();
        if want != self.mouse_wanted {
            self.mouse_wanted = want;
            // SAFETY: a message to this very thread; the hook is set outside the callback.
            let _ = unsafe { PostThreadMessageW(self.thread, WM_MOUSE, WPARAM(usize::from(want)), LPARAM(0)) };
        }
    }
}

/// Inside a hook callback this is the state before the current event (LowLevelKeyboardProc docs).
fn down(vk: usize) -> bool {
    // SAFETY: a plain query; the high bit is "down now".
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Chinese, Japanese and Korean input: the keys are not the text.
fn composes(layout: HKL) -> bool {
    matches!(layout.0 as usize & 0x3FF, 0x04 | 0x11 | 0x12)
}

fn char_of(vk: u32, scan: u32, keys: &[u8; 256], layout: HKL) -> Option<char> {
    let mut buf = [0u16; 8];
    // SAFETY: valid buffers; the keyboard state of the system stays as it is (KEEP_STATE).
    let n = unsafe { ToUnicodeEx(vk, scan, keys, &mut buf, KEEP_STATE, Some(layout)) };
    // A dead key is negative, "no character" is 0, two are a dead key that did not combine.
    if n != 1 {
        return None;
    }
    char::from_u32(u32::from(buf[0])).filter(|c| !c.is_control())
}

fn installed_layouts() -> Vec<HKL> {
    let mut list = [HKL::default(); LAYOUTS - 1];
    // SAFETY: a valid buffer; returns how many handles were written.
    let n = unsafe { GetKeyboardLayoutList(Some(&mut list)) };
    list[..(n.max(0) as usize).min(list.len())].to_vec()
}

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

    /// The new hook goes in before the old one is taken out, so no key is missed.
    fn refresh(&mut self) {
        if self.handle.is_none() {
            return;
        }
        match self.install() {
            Ok(h) => {
                self.remove();
                self.handle = Some(h);
            }
            Err(e) => logx::warn("expand", &format!("hook watchdog: {e}")),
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

fn run(ready: mpsc::Sender<Result<u32, String>>, rx: mpsc::Receiver<Keywords>, found: mpsc::Sender<Found>) {
    let mut msg = MSG::default();
    // SAFETY: creates this thread's message queue (PostThreadMessage docs) and raises its own
    // priority: every key of the system waits for the callback below.
    let thread = unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        GetCurrentThreadId()
    };
    STATE.with(|c| {
        *c.borrow_mut() = Some(State {
            engine: Engine::default(),
            found,
            layouts: installed_layouts(),
            thread,
            window: 0,
            own: false,
            mouse_wanted: false,
        });
    });
    let mut keyboard = Hook { id: WH_KEYBOARD_LL, proc: Some(keyboard_proc), handle: None };
    let mut mouse = Hook { id: WH_MOUSE_LL, proc: Some(mouse_proc), handle: None };
    let hooked = keyboard.set(true);
    let failed = hooked.is_err();
    if ready.send(hooked.map(|()| thread)).is_err() || failed {
        keyboard.remove();
        return;
    }
    // SAFETY: a thread timer owned by this thread, killed below.
    let watchdog = unsafe { SetTimer(None, 0, REFRESH_MS, None) };
    'pump: loop {
        // SAFETY: the message loop low-level hooks need on their thread.
        if unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 <= 0 {
            break;
        }
        match msg.message {
            WM_WAKE => {
                while let Ok(keywords) = rx.try_recv() {
                    if keywords.is_empty() {
                        break 'pump;
                    }
                    with_state(|s| {
                        s.engine.set_keywords(&keywords);
                        s.want_mouse();
                    });
                }
            }
            WM_MOUSE => {
                if let Err(e) = mouse.set(msg.wParam.0 == 1) {
                    // Without it a click cannot be seen: better no expansion than a wrong one.
                    logx::warn("expand", &format!("mouse hook: {e}"));
                    with_state(|s| s.engine.reset());
                }
            }
            WM_TIMER if msg.wParam.0 == watchdog => {
                keyboard.refresh();
                let layouts = installed_layouts();
                with_state(|s| {
                    if s.layouts != layouts {
                        s.layouts = layouts;
                        s.engine.reset();
                        s.want_mouse();
                    }
                });
            }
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
    // SAFETY: a timer of this thread.
    let _ = unsafe { KillTimer(None, watchdog) };
    STATE.with(|c| c.borrow_mut().take());
}

/// Shift, Ctrl, Alt, Win and the locks: no text and no caret move of their own.
fn silent(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0x90 | 0x91 | 0xA0..=0xA5)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: for HC_ACTION lParam points to a KBDLLHOOKSTRUCT.
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if kb.dwExtraInfo == crate::paste::INPUT_TAG {
            // Our own paste: what is before the caret is no longer what was typed.
            with_state(|s| {
                s.engine.reset();
                s.want_mouse();
            });
        } else if !silent(kb.vkCode) {
            with_state(|s| s.key(kb.vkCode, kb.scanCode));
        }
    }
    // SAFETY: the event goes on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wparam.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        with_state(|s| {
            s.engine.reset();
            s.want_mouse();
        });
    }
    // SAFETY: the event goes on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
