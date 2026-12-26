//! What the computer plays (WASAPI loopback) and the microphone, each on a thread of its own:
//! 48 kHz stereo floats, stamped with the performance counter.
//! https://learn.microsoft.com/windows/win32/coreaudio/loopback-recording

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{Result, HSTRING};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

use super::Com;
use crate::logx;
use crate::record::mix::RATE;

/// WASAPI's own store: a second, so that a busy moment loses nothing.
const BUFFER: i64 = 10_000_000;
const STEP: Duration = Duration::from_millis(10);
const RETRY: Duration = Duration::from_millis(500);
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

pub struct Packet {
    /// 0 — the computer, 1 — the microphone.
    pub source: usize,
    pub at: i64,
    pub data: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    System,
    /// Endpoint id; empty — the default one.
    Mic(String),
}

/// Listens until `stop`; opens again after a device has gone or another became the default.
/// `heard`: the device is open.
pub fn listen(input: Input, tx: Sender<Packet>, stop: Arc<AtomicBool>, heard: Arc<AtomicBool>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("liqlip-record-sound".into()).spawn(move || {
        let _com = Com::start();
        let mut said = false;
        while !stop.load(Ordering::Acquire) {
            let r = Device::open(&input).and_then(|d| {
                heard.store(true, Ordering::Release);
                d.run(&input, &tx, &stop)
            });
            heard.store(false, Ordering::Release);
            if let Err(e) = r {
                if !std::mem::replace(&mut said, true) {
                    let what = if input == Input::System { "system sound" } else { "microphone" };
                    logx::warn("record", &format!("{what}: {:#010x}", e.code().0));
                }
                let until = Instant::now() + RETRY;
                while Instant::now() < until && !stop.load(Ordering::Acquire) {
                    std::thread::sleep(STEP);
                }
            }
        }
    })
}

struct Device {
    list: IMMDeviceEnumerator,
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

fn find(list: &IMMDeviceEnumerator, input: &Input) -> Result<IMMDevice> {
    // SAFETY: plain calls; the id lives through its own.
    unsafe {
        match input {
            Input::System => list.GetDefaultAudioEndpoint(eRender, eConsole),
            Input::Mic(id) if !id.is_empty() => list.GetDevice(&HSTRING::from(id)).or_else(|_| list.GetDefaultAudioEndpoint(eCapture, eConsole)),
            Input::Mic(_) => list.GetDefaultAudioEndpoint(eCapture, eConsole),
        }
    }
}

fn id_of(d: &IMMDevice) -> Result<String> {
    // SAFETY: the string is ours to free.
    unsafe {
        let raw = d.GetId()?;
        let id = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const _));
        Ok(id)
    }
}

impl Device {
    fn open(input: &Input) -> Result<Device> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if *input == Input::System {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        // SAFETY: COM calls on objects made here; the format lives through its call.
        unsafe {
            let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = find(&list, input)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Device { id: id_of(&device)?, list, client, capture })
        }
    }

    fn run(&self, input: &Input, tx: &Sender<Packet>, stop: &AtomicBool) -> Result<()> {
        let source = usize::from(*input != Input::System);
        let mut looked = Instant::now();
        while !stop.load(Ordering::Acquire) {
            std::thread::sleep(STEP);
            // Headphones plugged in: Windows goes on playing there, and so do we.
            if looked.elapsed() > Duration::from_secs(1) {
                looked = Instant::now();
                if find(&self.list, input).and_then(|d| id_of(&d)).is_ok_and(|id| id != self.id) {
                    return Ok(());
                }
            }
            // SAFETY: the bytes are copied between `GetBuffer` and `ReleaseBuffer`, `n` frames of
            // the format asked for above.
            unsafe {
                while self.capture.GetNextPacketSize()? > 0 {
                    let (mut p, mut n, mut flags, mut at) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                    self.capture.GetBuffer(&mut p, &mut n, &mut flags, None, Some(&mut at))?;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let data = if silent || p.is_null() { vec![0.0; n as usize * 2] } else { std::slice::from_raw_parts(p as *const f32, n as usize * 2).to_vec() };
                    self.capture.ReleaseBuffer(n)?;
                    let at = if flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0 { super::now() } else { at as i64 };
                    if tx.send(Packet { source, at, data }).is_err() {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: a plain call.
        let _ = unsafe { self.client.Stop() };
    }
}
