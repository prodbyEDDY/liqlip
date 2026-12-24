//! Which video card to use, and starting ONNX Runtime for it.

use std::path::Path;

#[cfg(windows)]
use windows::core::HSTRING;
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, LoadLibraryW};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// The index of `EnumAdapters1`, which is also DirectML's `device_id`.
    pub index: i32,
    pub name: String,
    pub memory: u64,
}

/// `device: auto` uses a card with at least this much memory of its own: integrated graphics
/// lose to the CPU on these models.
const AUTO_MIN_MEMORY: u64 = 3 * 1024 * 1024 * 1024;

impl Adapter {
    pub fn worth_it(&self) -> bool {
        self.memory >= AUTO_MIN_MEMORY
    }
}

/// The hardware adapter with the most memory of its own.
#[cfg(windows)]
pub fn best() -> Option<Adapter> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<Adapter> = None;
    for index in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else { break };
        let Ok(d) = (unsafe { adapter.GetDesc1() }) else { continue };
        // "Microsoft Basic Render Driver" (a PC without a graphics driver, a virtual machine) comes
        // without the flag when it drives a display; its ids are in the DXGI overview.
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId, d.DeviceId) == (0x1414, 0x8C) {
            continue;
        }
        let end = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len());
        let a = Adapter {
            index: index as i32,
            name: String::from_utf16_lossy(&d.Description[..end]).trim().to_string(),
            memory: d.DedicatedVideoMemory as u64,
        };
        if best.as_ref().is_none_or(|b| a.memory > b.memory) {
            best = Some(a);
        }
    }
    best
}

/// Loads our `onnxruntime.dll` and `sherpa-onnx-c-api.dll` from the folder of the exe before
/// anything calls sherpa-onnx (a delay-loaded import, see `build.rs`). Windows has an older
/// `onnxruntime.dll` of its own in System32 and would take that one if ours were gone.
#[cfg(all(windows, not(test)))]
pub fn bind_runtime() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    for name in ["onnxruntime.dll", "sherpa-onnx-c-api.dll"] {
        let path = exe.with_file_name(name);
        unsafe { LoadLibraryW(&HSTRING::from(path.as_os_str())) }.map_err(|e| format!("runtime: {name}: {e}"))?;
    }
    Ok(())
}

fn start(dll: &Path) -> Result<(), String> {
    ort::init_from(dll).map_err(|e| e.to_string())?.with_name("liqlip").with_telemetry(false).commit();
    Ok(())
}

/// ONNX Runtime with DirectML, from its own folder by full path. sherpa-onnx must have been
/// called before: its `onnxruntime.dll` is found by bare name, and Windows would hand it this
/// one if it were in the process already.
#[cfg(windows)]
pub fn start_directml(dir: &Path) -> Result<(), String> {
    sherpa_runtime()?;
    // onnxruntime.dll asks for DirectML.dll by name: ours goes first, or the older copy of
    // System32 is taken. The module stays for the life of the process.
    let dml = dir.join("DirectML.dll");
    if !dml.is_file() {
        return Err("DirectML.dll is missing".into());
    }
    unsafe { LoadLibraryW(&HSTRING::from(dml.as_os_str())) }.map_err(|e| format!("DirectML.dll: {e}"))?;
    start(&dir.join("onnxruntime.dll"))
}

/// The CPU path shares the runtime of sherpa-onnx (nothing else to load). A no-op when
/// DirectML's is running already.
pub fn start_cpu() -> Result<(), String> {
    start(&sherpa_runtime()?)
}

/// The path of the `onnxruntime.dll` that belongs to sherpa-onnx, loaded.
#[cfg(windows)]
fn sherpa_runtime() -> Result<std::path::PathBuf, String> {
    let _ = sherpa_onnx::onnxruntime_version();
    let mut path = [0u16; 1024];
    let n = unsafe {
        let module = GetModuleHandleW(&HSTRING::from("onnxruntime.dll")).map_err(|e| e.to_string())?;
        GetModuleFileNameW(Some(module), &mut path)
    } as usize;
    if n == 0 || n == path.len() {
        return Err("onnxruntime.dll has no path".into());
    }
    Ok(String::from_utf16_lossy(&path[..n]).into())
}

// ── macOS: the processor only ───────────────────────────────────────────────

/// Core ML would have to compile every model on the user's Mac first, and the models here are
/// quantized for the processor.
#[cfg(not(windows))]
pub fn best() -> Option<Adapter> {
    None
}

/// The libraries lie in the app bundle and are bound at launch (`build.rs`).
#[cfg(all(not(windows), not(test)))]
pub fn bind_runtime() -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn start_directml(_dir: &Path) -> Result<(), String> {
    Err("DirectML is Windows-only".into())
}

/// The ONNX Runtime that sherpa-onnx brought into the process.
/// https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man3/dyld.3.html
#[cfg(target_os = "macos")]
fn sherpa_runtime() -> Result<std::path::PathBuf, String> {
    use std::ffi::{c_char, CStr};
    extern "C" {
        fn _dyld_image_count() -> u32;
        fn _dyld_get_image_name(image_index: u32) -> *const c_char;
    }
    let _ = sherpa_onnx::onnxruntime_version();
    // SAFETY: an index past the end gives null; libraries of the bundle are never unloaded, so a
    // name stays valid.
    let names = unsafe { (0.._dyld_image_count()).map(|i| _dyld_get_image_name(i)).filter(|p| !p.is_null()) };
    names
        .map(|p| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
        .find(|p| p.rsplit('/').next().is_some_and(|f| f.starts_with("libonnxruntime") && f.ends_with(".dylib")))
        .map(Into::into)
        .ok_or_else(|| "runtime: libonnxruntime.dylib is not loaded".into())
}

#[cfg(not(native))]
fn sherpa_runtime() -> Result<std::path::PathBuf, String> {
    Err("runtime: not on this system".into())
}
