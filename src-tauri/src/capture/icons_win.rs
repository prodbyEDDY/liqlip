//! The Win32 half of `icons.rs`: exe → HICON → PNG.

use super::icons::ICON_SIZE;
use super::win32::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::Shell::{SHDefExtractIconW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Balanced COM init for this call (SHGetFileInfoW requires it). `S_FALSE` (already
/// initialized) also needs `CoUninitialize`; `RPC_E_CHANGED_MODE` (thread is MTA) does not.
/// https://learn.microsoft.com/windows/win32/api/combaseapi/nf-combaseapi-coinitializeex
struct ComScope(bool);

impl ComScope {
    fn enter() -> Self {
        // SAFETY: no preconditions; result checked.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        // `is_ok()` covers S_OK and S_FALSE; RPC_E_CHANGED_MODE (an MTA thread) is a failure.
        ComScope(hr.is_ok())
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Owns an HICON.
struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: icon created for us by SHDefExtractIconW / SHGetFileInfoW.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

pub fn extract_png(exe: &str) -> Option<Vec<u8>> {
    let _com = ComScope::enter();
    let path = wide(exe);
    let icon = sized_icon(&path).or_else(|| shell_icon(&path))?;
    let (w, h, rgba) = rasterize(icon.0)?;
    drop(icon);
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let img = if (w, h) == (ICON_SIZE, ICON_SIZE) {
        img
    } else {
        image::imageops::resize(&img, ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Triangle)
    };
    super::imaging::encode_png(ICON_SIZE, ICON_SIZE, img.as_raw()).ok()
}

fn sized_icon(path: &[u16]) -> Option<Icon> {
    let mut large = HICON::default();
    // SAFETY: `path` is NUL-terminated; `large` receives an icon we must destroy.
    let hr = unsafe { SHDefExtractIconW(PCWSTR(path.as_ptr()), 0, 0, Some(&mut large as *mut HICON), None, ICON_SIZE) };
    if hr == S_OK && !large.is_invalid() {
        Some(Icon(large))
    } else {
        if !large.is_invalid() {
            drop(Icon(large));
        }
        None
    }
}

fn shell_icon(path: &[u16]) -> Option<Icon> {
    let mut sfi = SHFILEINFOW::default();
    // SAFETY: `sfi` is sized as passed; `path` NUL-terminated; COM initialized (ComScope).
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(path.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut sfi as *mut SHFILEINFOW),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    (ok != 0 && !sfi.hIcon.is_invalid()).then(|| Icon(sfi.hIcon))
}

/// HICON → (w, h, RGBA8). Frees both bitmaps from `GetIconInfo` and the DC.
fn rasterize(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    let mut ii = ICONINFO::default();
    // SAFETY: valid icon; on success we own hbmColor/hbmMask.
    unsafe { GetIconInfo(hicon, &mut ii) }.ok()?;
    struct Bitmaps(HGDIOBJ, HGDIOBJ);
    impl Drop for Bitmaps {
        fn drop(&mut self) {
            // SAFETY: bitmaps returned by GetIconInfo; deleting a null handle is a no-op.
            unsafe {
                let _ = DeleteObject(self.0);
                let _ = DeleteObject(self.1);
            }
        }
    }
    let _bitmaps = Bitmaps(HGDIOBJ(ii.hbmColor.0), HGDIOBJ(ii.hbmMask.0));
    if ii.hbmColor.is_invalid() {
        return None; // monochrome icon
    }
    let mut bm = BITMAP::default();
    // SAFETY: `bm` is a BITMAP of the size passed.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(ii.hbmColor.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut core::ffi::c_void),
        )
    };
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    if got == 0 || w <= 0 || h <= 0 || w > 512 || h > 512 {
        return None;
    }
    // SAFETY: memory DC compatible with the screen; deleted below.
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let px = (w as usize) * (h as usize);
    let mut color = vec![0u8; px * 4];
    // SAFETY: `color` holds w×h 32-bpp pixels as described by `bmi`.
    let lines = unsafe {
        GetDIBits(dc, ii.hbmColor, 0, h as u32, Some(color.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS)
    };
    if lines == 0 {
        // SAFETY: DC created above.
        let _ = unsafe { DeleteDC(dc) };
        return None;
    }
    for p in color.chunks_exact_mut(4) {
        p.swap(0, 2); // BGRA → RGBA
    }
    if !color.chunks_exact(4).any(|p| p[3] != 0) {
        // No per-pixel alpha: the 1-bpp AND mask decides (0 = opaque).
        let mut mask = vec![0u8; px * 4];
        let mlines = if ii.hbmMask.is_invalid() {
            0
        } else {
            // SAFETY: same geometry, read as 32 bpp.
            unsafe { GetDIBits(dc, ii.hbmMask, 0, h as u32, Some(mask.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS) }
        };
        for (c, m) in color.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
            c[3] = if mlines == 0 || m[0] == 0 { 255 } else { 0 };
        }
    }
    // SAFETY: DC created above.
    let _ = unsafe { DeleteDC(dc) };
    Some((w as u32, h as u32, color))
}
