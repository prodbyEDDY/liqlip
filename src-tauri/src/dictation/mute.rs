//! `settings.dictation.muteAudio`: the system output is muted while the microphone listens.
//!
//! Muting outlives the process, so the way back is made certain first: the ids of the devices we
//! are about to mute are written to `dictation-mute.json` BEFORE the mute, and the file is deleted
//! after they are unmuted. A crash or a power cut leaves the file, and the next start finishes the
//! job ([`recover`]). A device the user had muted already is left alone.

use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MARKER: &str = "dictation-mute.json";

/// Muting and unmuting outputs by endpoint id (a fake in tests).
pub(crate) trait Outputs {
    /// Ids of the default outputs that are not muted now.
    fn audible(&self) -> Vec<String>;
    fn set_mute(&self, id: &str, on: bool) -> bool;
}

#[derive(Default)]
struct State {
    muted: Vec<String>,
    /// Muted by us, then unplugged before they could be given back.
    owed: Vec<String>,
}

/// The whole logic, on any [`Outputs`].
fn engage_with(out: &impl Outputs, dir: &Path, state: &mut State, wanted: impl Fn() -> bool) {
    if !wanted() || !state.muted.is_empty() {
        return;
    }
    let ids = out.audible();
    if ids.is_empty() {
        return;
    }
    let all: Vec<&String> = ids.iter().chain(&state.owed).collect();
    let json = serde_json::to_vec(&all).unwrap_or_default();
    if let Err(e) = crate::fsx::write_atomic(&dir.join(MARKER), &json) {
        // Without the marker a crash would leave the computer silent: do not mute.
        crate::logx::warn("dictation", &format!("mute marker: {e}; not muting"));
        return;
    }
    state.muted = ids;
    for id in &state.muted {
        if !out.set_mute(id, true) {
            crate::logx::warn("dictation", "an output could not be muted");
        }
    }
}

fn restore_with(out: &impl Outputs, dir: &Path, state: &mut State) {
    if state.muted.is_empty() {
        return;
    }
    let mut ids = std::mem::take(&mut state.muted);
    ids.append(&mut state.owed);
    // A device that is unplugged now stays in the file: the next time tries again.
    ids.retain(|id| !out.set_mute(id, false));
    let marker = dir.join(MARKER);
    let saved = if ids.is_empty() {
        std::fs::remove_file(&marker).map_err(|e| e.to_string())
    } else {
        crate::fsx::write_atomic(&marker, &serde_json::to_vec(&ids).unwrap_or_default())
    };
    if let Err(e) = saved {
        crate::logx::warn("dictation", &format!("mute marker: {e}"));
    }
    state.owed = ids;
}

fn recover_with(out: &impl Outputs, dir: &Path, state: &mut State) {
    let Ok(bytes) = std::fs::read(dir.join(MARKER)) else { return };
    match serde_json::from_slice::<Vec<String>>(&bytes) {
        Ok(ids) => {
            crate::logx::warn("dictation", "the last run ended while the sound was muted; restoring it");
            state.muted = ids;
            restore_with(out, dir, state);
        }
        Err(_) => {
            let _ = std::fs::remove_file(dir.join(MARKER));
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State { muted: Vec::new(), owed: Vec::new() });
/// The newest wish; a mute that comes late (its thread was slow) sees it and does nothing.
static WANTED: AtomicBool = AtomicBool::new(false);

fn dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.path().app_data_dir().ok()
}

/// Mute after `delay` (the start sound must be heard) unless [`release`] comes first.
pub fn engage(app: &tauri::AppHandle, delay: Duration) {
    let Some(dir) = dir(app) else { return };
    WANTED.store(true, Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        with_outputs(|out| engage_with(out, &dir, &mut STATE.lock(), || WANTED.load(Ordering::SeqCst)));
    });
}

/// Give the sound back. Returns when it is done, or after 1 s with a stuck audio driver.
pub fn release(app: &tauri::AppHandle) {
    let was = WANTED.swap(false, Ordering::SeqCst);
    if !was {
        return;
    }
    let Some(dir) = dir(app) else { return };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        with_outputs(|out| restore_with(out, &dir, &mut STATE.lock()));
        let _ = tx.send(());
    });
    if rx.recv_timeout(Duration::from_secs(1)).is_err() {
        crate::logx::warn("dictation", "restoring the sound takes long");
    }
}

/// App start: undo a mute that a crash left behind.
pub fn recover(app: &tauri::AppHandle) {
    let Some(dir) = dir(app) else { return };
    if dir.join(MARKER).exists() {
        std::thread::spawn(move || with_outputs(|out| recover_with(out, &dir, &mut STATE.lock())));
    }
}

#[cfg(not(native))]
fn with_outputs(_: impl FnOnce(&NoOutputs)) {}
#[cfg(not(native))]
struct NoOutputs;
#[cfg(not(native))]
impl Outputs for NoOutputs {
    fn audible(&self) -> Vec<String> {
        Vec::new()
    }
    fn set_mute(&self, _: &str, _: bool) -> bool {
        false
    }
}

#[cfg(native)]
use win::with_outputs;

#[cfg(target_os = "macos")]
use crate::mac::mute as win;

#[cfg(windows)]
mod win {
    use super::Outputs;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    pub struct Endpoints(IMMDeviceEnumerator);

    /// Run `f` with COM ready (always called on a fresh thread).
    pub fn with_outputs(f: impl FnOnce(&Endpoints)) {
        // SAFETY: balanced CoInitializeEx / CoUninitialize on this thread; the enumerator is
        // released (dropped) before CoUninitialize.
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => {
                    let out = Endpoints(e);
                    f(&out);
                    drop(out);
                }
                Err(e) => crate::logx::warn("dictation", &format!("audio endpoints: {e}")),
            }
            CoUninitialize();
        }
    }

    /// learn.microsoft.com/windows/win32/api/endpointvolume/nn-endpointvolume-iaudioendpointvolume
    fn volume(d: &IMMDevice) -> Option<IAudioEndpointVolume> {
        // SAFETY: a valid device; Activate returns a new reference.
        unsafe { d.Activate(CLSCTX_ALL, None) }.ok()
    }

    impl Outputs for Endpoints {
        fn audible(&self) -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for role in [eConsole, eMultimedia, eCommunications] {
                // SAFETY: documented calls on valid interfaces; the id string is freed with
                // CoTaskMemFree, as GetId requires.
                unsafe {
                    let Ok(d) = self.0.GetDefaultAudioEndpoint(eRender, role) else { continue };
                    let Ok(raw) = d.GetId() else { continue };
                    let id = raw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(raw.0.cast()));
                    let audible = volume(&d).and_then(|v| v.GetMute().ok()).is_some_and(|m| !m.as_bool());
                    if audible && !id.is_empty() && !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
            out
        }

        fn set_mute(&self, id: &str, on: bool) -> bool {
            let id = HSTRING::from(id);
            // SAFETY: a NUL-terminated id that outlives the call; a null event context is allowed.
            unsafe {
                let Ok(d) = self.0.GetDevice(PCWSTR(id.as_ptr())) else { return false };
                volume(&d).is_some_and(|v| v.SetMute(on, std::ptr::null()).is_ok())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// `(id, muted, connected)`
    struct Fake(RefCell<Vec<(&'static str, bool, bool)>>);

    impl Outputs for Fake {
        fn audible(&self) -> Vec<String> {
            self.0.borrow().iter().filter(|d| !d.1 && d.2).map(|d| d.0.to_string()).collect()
        }
        fn set_mute(&self, id: &str, on: bool) -> bool {
            let mut all = self.0.borrow_mut();
            let Some(d) = all.iter_mut().find(|d| d.0 == id && d.2) else { return false };
            d.1 = on;
            true
        }
    }

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("liqlip-mute-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn marked(&self) -> bool {
            self.0.join(MARKER).exists()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn mutes_what_was_audible_and_gives_exactly_that_back() {
        let out = Fake(RefCell::new(vec![("speakers", false, true), ("tv", true, true)]));
        let (dir, mut st) = (Dir::new("round"), State::default());
        engage_with(&out, &dir.0, &mut st, || true);
        assert!(dir.marked());
        assert_eq!(*out.0.borrow(), [("speakers", true, true), ("tv", true, true)]);
        engage_with(&out, &dir.0, &mut st, || true); // a second recording while muted
        restore_with(&out, &dir.0, &mut st);
        assert_eq!(*out.0.borrow(), [("speakers", false, true), ("tv", true, true)], "the user's own mute stays");
        assert!(!dir.marked());
    }

    #[test]
    fn a_crash_is_undone_at_the_next_start() {
        let out = Fake(RefCell::new(vec![("speakers", false, true)]));
        let dir = Dir::new("crash");
        engage_with(&out, &dir.0, &mut State::default(), || true); // the state is lost with the process
        assert!(out.0.borrow()[0].1);
        recover_with(&out, &dir.0, &mut State::default());
        assert!(!out.0.borrow()[0].1);
        assert!(!dir.marked());
        recover_with(&out, &dir.0, &mut State::default());
    }

    /// The real devices, read only: nothing is muted here.
    #[cfg(windows)]
    #[test]
    fn default_outputs_are_found_once_each() {
        std::thread::spawn(|| {
            with_outputs(|out| {
                let ids = out.audible();
                let unique: std::collections::HashSet<_> = ids.iter().collect();
                assert_eq!(unique.len(), ids.len());
                assert!(!out.set_mute("no such endpoint", false));
            })
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_late_mute_after_the_end_does_nothing() {
        let out = Fake(RefCell::new(vec![("speakers", false, true)]));
        let (dir, mut st) = (Dir::new("late"), State::default());
        engage_with(&out, &dir.0, &mut st, || false);
        assert!(!out.0.borrow()[0].1 && !dir.marked());
    }

    #[test]
    fn an_unplugged_output_is_retried_at_the_next_start() {
        let out = Fake(RefCell::new(vec![("headset", false, true)]));
        let (dir, mut st) = (Dir::new("unplug"), State::default());
        engage_with(&out, &dir.0, &mut st, || true);
        out.0.borrow_mut()[0].2 = false;
        restore_with(&out, &dir.0, &mut st);
        assert!(dir.marked());
        // Another recording on another output must not forget the headset.
        out.0.borrow_mut().push(("speakers", false, true));
        engage_with(&out, &dir.0, &mut st, || true);
        restore_with(&out, &dir.0, &mut st);
        assert!(dir.marked());
        out.0.borrow_mut()[0].2 = true;
        recover_with(&out, &dir.0, &mut State::default());
        assert!(!out.0.borrow()[0].1 && !dir.marked());
    }
}
