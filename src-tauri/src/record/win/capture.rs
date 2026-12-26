//! The picture of a screen or a window through Windows.Graphics.Capture
//! (https://learn.microsoft.com/windows/uwp/audio-video-camera/screen-capture): composed by the
//! system on the video card, with the mouse, whatever covers a window left out.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::Arc;
use std::time::Duration;

use windows::core::{factory, IInspectable, Interface, Result};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, POINT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

/// Pictures the system may hold ready while the encoder is busy.
const BUFFERS: i32 = 3;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

pub struct Device {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// It can turn pictures into NV12 for an encoder.
    pub video: bool,
}

impl Device {
    /// The video card, else the processor in its place (a virtual machine, a broken driver).
    pub fn open() -> Result<Device> {
        let bgra = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        let tries = [
            (D3D_DRIVER_TYPE_HARDWARE, bgra | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, true),
            (D3D_DRIVER_TYPE_HARDWARE, bgra, false),
            (D3D_DRIVER_TYPE_WARP, bgra, false),
        ];
        let mut last = E_FAIL.into();
        for (kind, flags, video) in tries {
            let (mut device, mut context) = (None, None);
            // SAFETY: the out pointers live through the call.
            let r = unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)) };
            match (r, device, context) {
                (Ok(()), Some(device), Some(context)) => {
                    // The capture and the encoder use the device from threads of their own.
                    // SAFETY: a call without conditions.
                    let _ = unsafe { device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true) };
                    return Ok(Device { device, context, video });
                }
                (Err(e), ..) => last = e,
                _ => {}
            }
        }
        Err(last)
    }

    pub fn texture(&self, w: u32, h: u32, staging: bool) -> Result<ID3D11Texture2D> {
        let (usage, bind, cpu) = if staging {
            (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0)
        } else {
            (D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0, 0)
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: usage,
            BindFlags: bind as u32,
            CPUAccessFlags: cpu as u32,
            MiscFlags: 0,
        };
        let mut t = None;
        // SAFETY: the description and the out pointer live through the call.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut t))? };
        t.ok_or_else(|| E_FAIL.into())
    }
}

/// What is recorded.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    /// The monitor at this point (physical px) and a part of it: left, top, width, height.
    Monitor { at: (i32, i32), part: (u32, u32, u32, u32) },
    Window(isize),
}

/// The picture that stands now: our own copy, the system wants its own back at once.
pub struct Picture {
    pub texture: ID3D11Texture2D,
    pub w: u32,
    pub h: u32,
}

pub struct Capture {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    _item: GraphicsCaptureItem,
    winrt: IDirect3DDevice,
    size: SizeInt32,
    part: Option<(u32, u32, u32, u32)>,
    closed: Arc<AtomicBool>,
    pub picture: Option<Picture>,
    staging: Option<(ID3D11Texture2D, u32, u32)>,
}

impl Capture {
    /// `wake` gets a word whenever there is something new.
    pub fn open(d: &Device, source: Source, wake: SyncSender<()>) -> Result<Capture> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: a stale handle is an error, not a danger.
        let (item, part): (GraphicsCaptureItem, _) = unsafe {
            match source {
                Source::Monitor { at, part } => {
                    let m = MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST);
                    (interop.CreateForMonitor(m)?, Some(part))
                }
                Source::Window(h) => (interop.CreateForWindow(HWND(h as *mut _))?, None),
            }
        };
        let winrt: IDirect3DDevice = {
            let dxgi: IDXGIDevice = d.device.cast()?;
            // SAFETY: a live device.
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?
        };
        let size = item.Size()?;
        let size = SizeInt32 { Width: size.Width.max(1), Height: size.Height.max(1) };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, FORMAT, BUFFERS, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let closed = Arc::new(AtomicBool::new(false));
        let (flag, wake2) = (closed.clone(), wake.clone());
        item.Closed(&TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            flag.store(true, Ordering::Release);
            let _ = wake2.try_send(());
            Ok(())
        }))?;
        pool.FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
            let _ = wake.try_send(());
            Ok(())
        }))?;
        // Newer than the oldest Windows 10 we run on, each of them: without it, a yellow frame
        // (or 60 pictures at most, or no menus in a window) is the worst that happens.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(true);
        let _ = session.SetMinUpdateInterval(TimeSpan { Duration: 10_000 });
        if part.is_none() {
            let _ = session.SetIncludeSecondaryWindows(true);
        }
        session.StartCapture()?;
        Ok(Capture { session, pool, _item: item, winrt, size, part, closed, picture: None, staging: None })
    }

    /// The window was closed, the monitor unplugged.
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// The next picture that waits, and its moment.
    pub fn next(&self) -> Option<(Direct3D11CaptureFrame, i64)> {
        let frame = self.pool.TryGetNextFrame().ok()?;
        let at = frame.SystemRelativeTime().map(|t| t.Duration).ok()?;
        Some((frame, at))
    }

    /// Make `frame` the picture that stands. `true` — it has another size than the last one.
    pub fn keep(&mut self, d: &Device, frame: &Direct3D11CaptureFrame) -> Result<bool> {
        let content = frame.ContentSize()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface of a frame is a texture; descriptions are written into our own.
        let (texture, desc) = unsafe {
            let t: ID3D11Texture2D = access.GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut desc);
            (t, desc)
        };
        let whole = (0, 0, content.Width.max(1) as u32, content.Height.max(1) as u32);
        let (x, y, w, h) = self.part.unwrap_or(whole);
        let (x, y) = (x.min(desc.Width - 1), y.min(desc.Height - 1));
        let (w, h) = (w.min(desc.Width - x), h.min(desc.Height - y));
        let same = self.picture.as_ref().is_some_and(|p| (p.w, p.h) == (w, h));
        if !same {
            self.picture = Some(Picture { texture: d.texture(w, h, false)?, w, h });
        }
        if let Some(p) = &self.picture {
            let part = D3D11_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
            // SAFETY: the box lies inside the source and has the size of the target.
            unsafe { d.context.CopySubresourceRegion(&p.texture, 0, 0, 0, 0, &texture, 0, Some(&part)) };
        }
        // The window has grown or shrunk: the next pictures come whole.
        if (content.Width, content.Height) != (self.size.Width, self.size.Height) && content.Width > 0 && content.Height > 0 {
            self.size = content;
            self.pool.Recreate(&self.winrt, FORMAT, BUFFERS, content)?;
        }
        Ok(!same)
    }

    /// The picture that stands as bytes: BGRA rows of `stride` bytes.
    pub fn read<T>(&mut self, d: &Device, f: impl FnOnce(&[u8], usize, u32, u32) -> T) -> Result<T> {
        let Some(p) = &self.picture else { return Err(E_FAIL.into()) };
        if self.staging.as_ref().is_none_or(|s| (s.1, s.2) != (p.w, p.h)) {
            self.staging = Some((d.texture(p.w, p.h, true)?, p.w, p.h));
        }
        let Some((staging, ..)) = &self.staging else { return Err(E_FAIL.into()) };
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the bytes are used between `Map` and `Unmap`; a mapped texture has `RowPitch`
        // bytes for each of its rows.
        unsafe {
            d.context.CopyResource(staging, &p.texture);
            d.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let stride = map.RowPitch as usize;
            let bytes = std::slice::from_raw_parts(map.pData as *const u8, stride * (p.h as usize - 1) + p.w as usize * 4);
            let out = f(bytes, stride, p.w, p.h);
            d.context.Unmap(staging, 0);
            Ok(out)
        }
    }

    /// Wait for the first picture (an idle screen sends one as well).
    pub fn first(&mut self, d: &Device, wake: &Receiver<()>, limit: Duration) -> bool {
        let until = std::time::Instant::now() + limit;
        while self.picture.is_none() && std::time::Instant::now() < until && !self.closed() {
            let _ = wake.recv_timeout(Duration::from_millis(20));
            while let Some((frame, _)) = self.next() {
                let _ = self.keep(d, &frame);
            }
        }
        self.picture.is_some()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
