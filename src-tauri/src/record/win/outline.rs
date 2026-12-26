//! The frame around a recorded area: a hollow window of our own, 2 px white and 2 px black, that
//! lets every click through and is in no picture.

use std::sync::Once;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, FillRect, GetStockObject, SetWindowRgn, BLACK_BRUSH, HBRUSH, HDC, RGN_DIFF, WHITE_BRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::screenshot::windows::PxRect;

/// Physical px of each of the two lines.
const LINE: i32 = 2;

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg != WM_ERASEBKGND {
        // SAFETY: the arguments are passed on as they came.
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    }
    // SAFETY: `wParam` of WM_ERASEBKGND is the device context to paint in; stock brushes.
    unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let dc = HDC(wp.0 as *mut _);
        FillRect(dc, &r, HBRUSH(GetStockObject(WHITE_BRUSH).0));
        let inner = RECT { left: LINE, top: LINE, right: r.right - LINE, bottom: r.bottom - LINE };
        FillRect(dc, &inner, HBRUSH(GetStockObject(BLACK_BRUSH).0));
    }
    LRESULT(1)
}

/// On the main thread (it has the message loop). 0 — no frame, the recording does without.
pub fn show(area: PxRect) -> isize {
    static CLASS: Once = Once::new();
    // SAFETY: the class lives as long as the process; a region belongs to the window after
    // `SetWindowRgn`.
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        CLASS.call_once(|| {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module, lpszClassName: w!("LiqlipRecordOutline"), ..Default::default() };
            RegisterClassW(&class);
        });
        let out = 2 * LINE;
        let (w, h) = (area.w + 2 * out, area.h + 2 * out);
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let made = CreateWindowExW(style, w!("LiqlipRecordOutline"), w!("Liqlip"), WS_POPUP, area.x - out, area.y - out, w, h, None, None, Some(module), None);
        let Ok(win) = made else { return 0 };
        let (ring, hole) = (CreateRectRgn(0, 0, w, h), CreateRectRgn(out, out, w - out, h - out));
        CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        SetWindowRgn(win, Some(ring), false);
        let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetWindowDisplayAffinity(win, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        win.0 as isize
    }
}

/// On the main thread as well.
pub fn hide(win: isize) {
    if win != 0 {
        // SAFETY: a window of ours on its own thread.
        let _ = unsafe { DestroyWindow(HWND(win as *mut _)) };
    }
}
