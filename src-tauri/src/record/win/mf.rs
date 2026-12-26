//! The functions of Media Foundation a recording needs, looked up at run time: Windows N comes
//! without these DLLs, and an ordinary import would keep the whole app from starting there
//! (as in `transcribe/media_win.rs`).

use std::ffi::c_void;
use std::sync::OnceLock;
use windows::core::{s, w, Interface, Result, GUID, HRESULT, PCSTR, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Out = *mut *mut c_void;

/// The signatures are those of mfapi.h and mfreadwrite.h.
pub struct Mf {
    attributes: unsafe extern "system" fn(Out, u32) -> HRESULT,
    media_type: unsafe extern "system" fn(Out) -> HRESULT,
    sample: unsafe extern "system" fn(Out) -> HRESULT,
    memory: unsafe extern "system" fn(u32, Out) -> HRESULT,
    device_manager: unsafe extern "system" fn(*mut u32, Out) -> HRESULT,
    allocator: unsafe extern "system" fn(*const GUID, Out) -> HRESULT,
    #[allow(clippy::type_complexity)]
    enumerate: unsafe extern "system" fn(GUID, u32, *const MFT_REGISTER_TYPE_INFO, *const MFT_REGISTER_TYPE_INFO, *mut *mut Option<IMFActivate>, *mut u32) -> HRESULT,
    sink_writer: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut c_void, Out) -> HRESULT,
}

type Import = unsafe extern "system" fn() -> isize;

fn import(dll: PCWSTR, name: PCSTR) -> Option<Import> {
    // SAFETY: a system DLL by its bare name, from System32 only; it is never unloaded.
    unsafe { GetProcAddress(LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?, name) }
}

fn load() -> Option<Mf> {
    let plat = |name| import(w!("mfplat.dll"), name);
    // SAFETY: every pointer is cast to the documented signature of its own name.
    #[allow(clippy::missing_transmute_annotations)] // the fields say it
    unsafe {
        let startup: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(plat(s!("MFStartup"))?);
        let mf = Mf {
            attributes: std::mem::transmute(plat(s!("MFCreateAttributes"))?),
            media_type: std::mem::transmute(plat(s!("MFCreateMediaType"))?),
            sample: std::mem::transmute(plat(s!("MFCreateSample"))?),
            memory: std::mem::transmute(plat(s!("MFCreateMemoryBuffer"))?),
            device_manager: std::mem::transmute(plat(s!("MFCreateDXGIDeviceManager"))?),
            allocator: std::mem::transmute(plat(s!("MFCreateVideoSampleAllocatorEx"))?),
            enumerate: std::mem::transmute(plat(s!("MFTEnumEx"))?),
            sink_writer: std::mem::transmute(import(w!("mfreadwrite.dll"), s!("MFCreateSinkWriterFromURL"))?),
        };
        // Never shut down: the process keeps it for the next recording.
        startup(MF_VERSION, MFSTARTUP_NOSOCKET).ok().ok()?;
        Some(mf)
    }
}

/// `None` on a Windows without Media Foundation.
pub fn get() -> Option<&'static Mf> {
    static MF: OnceLock<Option<Mf>> = OnceLock::new();
    MF.get_or_init(load).as_ref()
}

fn made<T: Interface>(f: impl FnOnce(Out) -> HRESULT) -> Result<T> {
    let mut raw = std::ptr::null_mut();
    f(&mut raw).ok()?;
    // SAFETY: on success the function handed over one reference to a `T`.
    Ok(unsafe { T::from_raw(raw) })
}

impl Mf {
    pub fn attributes(&self) -> Result<IMFAttributes> {
        made(|out| unsafe { (self.attributes)(out, 4) })
    }

    pub fn media_type(&self) -> Result<IMFMediaType> {
        made(|out| unsafe { (self.media_type)(out) })
    }

    pub fn device_manager(&self, device: &windows::Win32::Graphics::Direct3D11::ID3D11Device) -> Result<IMFDXGIDeviceManager> {
        let mut token = 0;
        let manager: IMFDXGIDeviceManager = made(|out| unsafe { (self.device_manager)(&mut token, out) })?;
        // SAFETY: the token is the one of this manager.
        unsafe { manager.ResetDevice(device, token)? };
        Ok(manager)
    }

    pub fn allocator(&self) -> Result<IMFVideoSampleAllocatorEx> {
        made(|out| unsafe { (self.allocator)(&IMFVideoSampleAllocatorEx::IID, out) })
    }

    /// A sample with the bytes `data`.
    pub fn sample(&self, data: &[u8]) -> Result<IMFSample> {
        let buffer: IMFMediaBuffer = made(|out| unsafe { (self.memory)(data.len() as u32, out) })?;
        let sample: IMFSample = made(|out| unsafe { (self.sample)(out) })?;
        // SAFETY: the buffer has room for `data.len()` bytes and is locked while they are copied.
        unsafe {
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            sample.AddBuffer(&buffer)?;
        }
        Ok(sample)
    }

    pub fn sink_writer(&self, path: &std::path::Path, attributes: &IMFAttributes) -> Result<IMFSinkWriter> {
        use std::os::windows::ffi::OsStrExt;
        let url: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        made(|out| unsafe { (self.sink_writer)(PCWSTR(url.as_ptr()), std::ptr::null_mut(), attributes.as_raw(), out) })
    }

    /// The video card encodes H.264.
    pub fn has_hardware_h264(&self) -> bool {
        let output = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
        let (mut list, mut n) = (std::ptr::null_mut(), 0u32);
        let flags = MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER;
        // SAFETY: the list and every entry in it are ours to free (documentation of `MFTEnumEx`).
        unsafe {
            if (self.enumerate)(MFT_CATEGORY_VIDEO_ENCODER, flags.0 as u32, std::ptr::null(), &output, &mut list, &mut n).is_err() || list.is_null() {
                return false;
            }
            for i in 0..n as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const c_void));
        }
        n > 0
    }
}
