//! Files only Windows can read: Media Foundation's Source Reader with the decoders of this Windows.
//! https://learn.microsoft.com/windows/win32/medfound/tutorial--decoding-audio
//!
//! The DLLs are looked up at run time: Windows N and Server come without them, and an ordinary
//! import would keep the whole app from starting there.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{s, w, Interface, GUID, HRESULT, PCSTR, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use super::media::{downmix, Blocks};
use crate::model::TranscriptError;

const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

type MfStartup = unsafe extern "system" fn(u32, u32) -> HRESULT;
type CreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateReader = unsafe extern "system" fn(PCWSTR, *mut c_void, *mut *mut c_void) -> HRESULT;

fn import(dll: PCWSTR, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: a system DLL by its bare name, from System32 only; it is never unloaded.
    unsafe { GetProcAddress(LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?, name) }
}

/// COM on this thread; let go after everything that uses it.
struct Com;

impl Com {
    fn start() -> Com {
        // SAFETY: balanced by `Drop` on the same thread (`Reader` is not `Send`).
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

struct Reader {
    reader: IMFSourceReader,
    format: Format,
    duration_ms: i64,
    _com: Com,
}

#[derive(Clone, Copy)]
struct Format {
    rate: u32,
    channels: usize,
    bits: u32,
}

pub fn open(path: &Path) -> Result<Box<dyn Blocks>, TranscriptError> {
    let com = Com::start();
    let (Some(startup), Some(create_type), Some(create_reader)) = (
        import(w!("mfplat.dll"), s!("MFStartup")),
        import(w!("mfplat.dll"), s!("MFCreateMediaType")),
        import(w!("mfreadwrite.dll"), s!("MFCreateSourceReaderFromURL")),
    ) else {
        crate::logx::warn("transcribe", "Media Foundation is not installed");
        return Err(TranscriptError::Unsupported);
    };
    let url: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the signatures are those of mfapi.h and mfreadwrite.h; `url` ends with a zero and
    // lives through the call; the out pointers receive an owned reference on success.
    let opened = unsafe {
        let startup: MfStartup = std::mem::transmute(startup);
        let create_type: CreateMediaType = std::mem::transmute(create_type);
        let create_reader: CreateReader = std::mem::transmute(create_reader);
        // Counted by Windows and never shut down: the process keeps it for the next file.
        startup(MF_VERSION, MFSTARTUP_NOSOCKET).ok().and_then(|()| {
            let mut raw = std::ptr::null_mut();
            create_reader(PCWSTR(url.as_ptr()), std::ptr::null_mut(), &mut raw).ok()?;
            let reader = IMFSourceReader::from_raw(raw);
            let mut raw = std::ptr::null_mut();
            create_type(&mut raw).ok()?;
            Ok((reader, IMFMediaType::from_raw(raw)))
        })
    };
    let (reader, pcm) = opened.map_err(|e| failed("open", &e, TranscriptError::Unsupported))?;
    // SAFETY: COM calls on interfaces this thread owns.
    unsafe {
        if reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).and_then(|()| reader.SetStreamSelection(AUDIO, true)).is_err() {
            return Err(TranscriptError::NoAudio);
        }
        let format = set(&pcm, &MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .and_then(|()| set(&pcm, &MF_MT_SUBTYPE, &MFAudioFormat_PCM))
            .and_then(|()| reader.SetCurrentMediaType(AUDIO, None, &pcm))
            .and_then(|()| format(&reader))
            .map_err(|e| failed("no decoder", &e, TranscriptError::Unsupported))?;
        // 100 ns units, `VT_UI8`.
        let duration = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION);
        let duration_ms = duration.ok().and_then(|v| u64::try_from(&v).ok()).map_or(0, |t| (t / 10_000) as i64);
        Ok(Box::new(Reader { reader, format, duration_ms, _com: com }))
    }
}

fn failed(what: &str, e: &windows::core::Error, code: TranscriptError) -> TranscriptError {
    crate::logx::warn("transcribe", &format!("Media Foundation, {what}: {:#010x}", e.code().0));
    code
}

unsafe fn set(t: &IMFMediaType, key: &GUID, value: &GUID) -> windows::core::Result<()> {
    unsafe { t.SetGUID(key, value) }
}

unsafe fn format(reader: &IMFSourceReader) -> windows::core::Result<Format> {
    unsafe {
        let t = reader.GetCurrentMediaType(AUDIO)?;
        Ok(Format {
            rate: t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
            channels: t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?.max(1) as usize,
            bits: t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)?,
        })
    }
}

impl Blocks for Reader {
    fn next(&mut self, mono: &mut Vec<f32>) -> Result<Option<u32>, String> {
        loop {
            let (mut flags, mut sample) = (0u32, None);
            // SAFETY: the out pointers live through the call.
            unsafe { self.reader.ReadSample(AUDIO, 0, None, Some(&mut flags), None, Some(&mut sample)) }.map_err(|e| e.to_string())?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                // SAFETY: as above.
                self.format = unsafe { format(&self.reader) }.map_err(|e| e.to_string())?;
            }
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err("the source reader gave up".into());
            }
            if let Some(sample) = sample {
                let pcm = read(&sample, self.format.bits).map_err(|e| e.to_string())?;
                if !pcm.is_empty() {
                    downmix(&pcm, self.format.channels, mono);
                    return Ok(Some(self.format.rate));
                }
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
        }
    }

    fn duration_ms(&self) -> i64 {
        self.duration_ms
    }
}

fn read(sample: &IMFSample, bits: u32) -> windows::core::Result<Vec<f32>> {
    // SAFETY: the bytes are read between `Lock` and `Unlock`, `len` of them.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
        buffer.Lock(&mut data, None, Some(&mut len))?;
        let pcm = if data.is_null() { Vec::new() } else { floats(std::slice::from_raw_parts(data, len as usize), bits) };
        buffer.Unlock()?;
        Ok(pcm)
    }
}

/// Little-endian integer PCM; 8 bits are unsigned.
fn floats(b: &[u8], bits: u32) -> Vec<f32> {
    match bits {
        8 => b.iter().map(|s| (f32::from(*s) - 128.0) / 128.0).collect(),
        24 => b.chunks_exact(3).map(|c| i32::from_le_bytes([0, c[0], c[1], c[2]]) as f32 / 2f32.powi(31)).collect(),
        32 => b.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2f32.powi(31)).collect(),
        _ => b.chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_of_every_width() {
        assert_eq!(floats(&[0, 128, 192], 8), [-1.0, 0.0, 0.5]);
        assert_eq!(floats(&[0, 0x40, 0, 0x80], 16), [0.5, -1.0]);
        assert_eq!(floats(&[0, 0, 0x40, 0, 0, 0x80], 24), [0.5, -1.0]);
        assert_eq!(floats(&[0, 0, 0, 0x40], 32), [0.5]);
    }
}
