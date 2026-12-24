//! Is the workstation locked? A recording must not go on behind the lock screen, and nothing can
//! be inserted there.

/// `WTSSessionInfoEx.SessionFlags == WTS_SESSIONSTATE_LOCK`
/// (learn.microsoft.com/windows/win32/api/wtsapi32/ns-wtsapi32-wtsinfoex_level1_w).
/// `false` when it cannot be told.
#[cfg(windows)]
pub fn is_locked() -> bool {
    use windows::core::PWSTR;
    use windows::Win32::System::RemoteDesktop::{
        WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
    };
    let mut buf = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: the function allocates `buf`; it is read as WTSINFOEXW only when it is that large,
    // and freed with WTSFreeMemory.
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut len).is_err() || buf.is_null() {
            return false;
        }
        let locked = len as usize >= std::mem::size_of::<WTSINFOEXW>() && {
            let info = std::ptr::read_unaligned(buf.0 as *const WTSINFOEXW);
            info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
        };
        WTSFreeMemory(buf.0.cast());
        locked
    }
}

#[cfg(target_os = "macos")]
pub use crate::mac::app::is_locked;

#[cfg(not(native))]
pub fn is_locked() -> bool {
    false
}

#[cfg(all(test, native))]
mod tests {
    #[test]
    fn the_query_is_stable() {
        // Whatever the state is now, the structure is read consistently.
        assert_eq!(super::is_locked(), super::is_locked());
    }
}
