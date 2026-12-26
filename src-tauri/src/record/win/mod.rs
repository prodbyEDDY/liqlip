//! The Windows half of a recording: the picture ([`capture`]), the sound ([`sound`]) and the file
//! ([`encode`]).

pub mod capture;
pub mod encode;
pub mod mf;
pub mod outline;
pub mod run;
pub mod sound;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// COM of this thread; declared before everything that uses it, so it goes last.
pub struct Com;

impl Com {
    pub fn start() -> Com {
        // SAFETY: balanced by `Drop` on the same thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: see `start`.
        unsafe { CoUninitialize() }
    }
}

/// The performance counter in 100 ns units: the clock of the pictures and of the sound.
pub fn now() -> i64 {
    let (mut t, mut hz) = (0i64, 0i64);
    // SAFETY: both only write their argument; neither fails since Windows XP.
    unsafe {
        let _ = QueryPerformanceCounter(&mut t);
        let _ = QueryPerformanceFrequency(&mut hz);
    }
    (i128::from(t) * i128::from(super::timeline::SECOND) / i128::from(hz.max(1))) as i64
}
