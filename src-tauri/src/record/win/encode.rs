//! The film: H.264 and AAC in an MP4 through the Sink Writer
//! (https://learn.microsoft.com/windows/win32/medfound/sink-writer). With an encoder on the video
//! card the picture never leaves it: the video processor turns it into NV12, the encoder takes the
//! same texture. Without one the processor does both, in a size it can keep up with.

use std::mem::ManuallyDrop;
use std::path::Path;
use std::time::Duration;

use windows::core::{Interface, Result, GUID};
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_RATIONAL};
use windows::Win32::Media::MediaFoundation::*;

use super::capture::{Capture, Device, Picture};
use super::mf::{self, Mf};
use crate::record::shape::{self, Fit};
use crate::record::timeline::{slot_time, FPS, SECOND};
use crate::record::mix::RATE;

/// Pictures between the video processor and the encoder at most.
const IN_FLIGHT: u32 = 10;
/// Bytes a second of the sound: 192 kbit, the highest rate the AAC encoder has.
const AAC_BYTES: u32 = 24_000;

pub struct Encoder {
    mf: &'static Mf,
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    pub film: (u32, u32),
    way: Way,
}

enum Way {
    Card(Box<Card>),
    /// The NV12 picture that stands; empty — it has to be made.
    Processor(Vec<u8>),
}

struct Card {
    context: ID3D11VideoContext,
    device: ID3D11VideoDevice,
    allocator: IMFVideoSampleAllocatorEx,
    _manager: IMFDXGIDeviceManager,
    tool: Option<Tool>,
}

/// The video processor for a picture of one size.
struct Tool {
    list: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    input: ID3D11VideoProcessorInputView,
}

fn pair(a: u32, b: u32) -> u64 {
    u64::from(a) << 32 | u64::from(b)
}

unsafe fn video_type(mf: &Mf, format: &GUID, film: (u32, u32)) -> Result<IMFMediaType> {
    unsafe {
        let t = mf.media_type()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, format)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(film.0, film.1))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS as u32, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    }
}

unsafe fn audio_type(mf: &Mf, format: &GUID) -> Result<IMFMediaType> {
    unsafe {
        let t = mf.media_type()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, format)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        Ok(t)
    }
}

impl Encoder {
    /// A film for pictures of `w` × `h`. `card`: try the encoder of the video card.
    pub fn open(d: &Device, path: &Path, (w, h): (u32, u32), sound: bool, card: bool) -> Result<Encoder> {
        let mf = mf::get().ok_or(E_NOTIMPL)?;
        let card = card && d.video && mf.has_hardware_h264();
        let film = shape::film(w, h, card);
        // SAFETY: COM calls on objects made here; every pointer lives through its call.
        unsafe {
            let attributes = mf.attributes()?;
            attributes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let nv12 = video_type(mf, &MFVideoFormat_NV12, film)?;
            let way = if card {
                attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
                let manager = mf.device_manager(&d.device)?;
                attributes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
                let allocator = mf.allocator()?;
                allocator.SetDirectXManager(&manager)?;
                let how = mf.attributes()?;
                how.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32)?;
                allocator.InitializeSampleAllocatorEx(2, IN_FLIGHT, &how, &nv12)?;
                Way::Card(Box::new(Card { context: d.context.cast()?, device: d.device.cast()?, allocator, _manager: manager, tool: None }))
            } else {
                Way::Processor(Vec::new())
            };
            let writer = mf.sink_writer(path, &attributes)?;
            let h264 = video_type(mf, &MFVideoFormat_H264, film)?;
            let rate = shape::bitrate(film.0, film.1);
            h264.SetUINT32(&MF_MT_AVG_BITRATE, rate)?;
            h264.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let video = writer.AddStream(&h264)?;
            // Wishes to the encoder: it may not know them.
            let wishes = mf.attributes()?;
            wishes.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32)?;
            wishes.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, rate)?;
            wishes.SetUINT32(&CODECAPI_AVEncMPVGOPSize, FPS as u32 * 2)?;
            writer.SetInputMediaType(video, &nv12, &wishes).or_else(|_| writer.SetInputMediaType(video, &nv12, None))?;
            let audio = if sound {
                let aac = audio_type(mf, &MFAudioFormat_AAC)?;
                aac.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AAC_BYTES)?;
                let pcm = audio_type(mf, &MFAudioFormat_PCM)?;
                pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                pcm.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE as u32 * 4)?;
                let i = writer.AddStream(&aac)?;
                writer.SetInputMediaType(i, &pcm, None)?;
                Some(i)
            } else {
                None
            };
            writer.BeginWriting()?;
            Ok(Encoder { mf, writer, video, audio, film, way })
        }
    }

    pub fn on_card(&self) -> bool {
        matches!(self.way, Way::Card(_))
    }

    /// The picture that stands is another one now (`resized`: of another size as well).
    pub fn changed(&mut self, resized: bool) {
        match &mut self.way {
            Way::Card(c) if resized => c.tool = None,
            Way::Card(_) => {}
            Way::Processor(nv12) => nv12.clear(),
        }
    }

    /// Put the picture that stands on place `slot` of the film.
    pub fn picture(&mut self, d: &Device, capture: &mut Capture, slot: u64) -> Result<()> {
        let film = self.film;
        let sample = match &mut self.way {
            Way::Card(card) => card.picture(capture.picture.as_ref().ok_or(E_FAIL)?, film)?,
            Way::Processor(nv12) => {
                if nv12.is_empty() {
                    capture.read(d, |bytes, stride, w, h| shape::to_nv12(bytes, stride, w, h, shape::fit(w, h, film), film, nv12))?;
                }
                self.mf.sample(nv12)?
            }
        };
        // SAFETY: a sample of ours.
        unsafe {
            sample.SetSampleTime(slot_time(slot))?;
            sample.SetSampleDuration(slot_time(slot + 1) - slot_time(slot))?;
            self.writer.WriteSample(self.video, &sample)
        }
    }

    /// Sound from frame `at` on, interleaved stereo.
    pub fn sound(&mut self, at: i64, pcm: &[i16]) -> Result<()> {
        let Some(stream) = self.audio else { return Ok(()) };
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        let sample = self.mf.sample(&bytes)?;
        // SAFETY: a sample of ours.
        unsafe {
            sample.SetSampleTime(at * SECOND / RATE)?;
            sample.SetSampleDuration(pcm.len() as i64 / 2 * SECOND / RATE)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    /// Write the end of the file: without it, nothing plays it.
    pub fn finish(self) -> Result<()> {
        // SAFETY: a plain call.
        unsafe { self.writer.Finalize() }
    }
}

impl Card {
    fn tool(&mut self, p: &Picture, film: (u32, u32)) -> Result<&Tool> {
        if self.tool.is_none() {
            let rate = DXGI_RATIONAL { Numerator: FPS as u32, Denominator: 1 };
            let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: p.w,
                InputHeight: p.h,
                OutputFrameRate: rate,
                OutputWidth: film.0,
                OutputHeight: film.1,
                Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            };
            let Fit { x, y, w, h } = shape::fit(p.w, p.h, film);
            let rect = |x: u32, y: u32, w: u32, h: u32| RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 };
            // One point more than the film (an odd size) is cut off, not squeezed in.
            let cut = |have: u32, want: u32| if have == want + 1 { want } else { have };
            let (from, to) = (rect(0, 0, cut(p.w, w), cut(p.h, h)), rect(x, y, w, h));
            let black = D3D11_VIDEO_COLOR { Anonymous: D3D11_VIDEO_COLOR_0 { RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 } } };
            // SAFETY: descriptions and rectangles live through their calls.
            unsafe {
                let list = self.device.CreateVideoProcessorEnumerator(&desc)?;
                let processor = self.device.CreateVideoProcessor(&list, 0)?;
                let view = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
                let mut input = None;
                self.device.CreateVideoProcessorInputView(&p.texture, &list, &view, Some(&mut input))?;
                let c = &self.context;
                c.VideoProcessorSetStreamFrameFormat(&processor, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
                // No "improvements" of the driver: noise filters blur text.
                c.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
                c.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&from));
                c.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&to));
                c.VideoProcessorSetOutputBackgroundColor(&processor, false, &black);
                let c: ID3D11VideoContext1 = c.cast()?;
                c.VideoProcessorSetStreamColorSpace1(&processor, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
                c.VideoProcessorSetOutputColorSpace1(&processor, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
                self.tool = Some(Tool { list, processor, input: input.ok_or(E_FAIL)? });
            }
        }
        self.tool.as_ref().ok_or_else(|| E_FAIL.into())
    }

    fn picture(&mut self, p: &Picture, film: (u32, u32)) -> Result<IMFSample> {
        let sample = self.free()?;
        let (device, context) = (self.device.clone(), self.context.clone());
        let tool = self.tool(p, film)?;
        // SAFETY: the texture belongs to the sample, which outlives the view; the stream's
        // `ManuallyDrop` keeps a reference of its own that is let go below.
        unsafe {
            let buffer: IMFDXGIBuffer = sample.GetBufferByIndex(0)?.cast()?;
            let mut raw = std::ptr::null_mut();
            buffer.GetResource(&ID3D11Texture2D::IID, &mut raw)?;
            let texture = ID3D11Texture2D::from_raw(raw);
            let index = buffer.GetSubresourceIndex()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let mut view = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            if desc.ArraySize > 1 {
                view.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
                view.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: index, ArraySize: 1 };
            }
            let mut output = None;
            device.CreateVideoProcessorOutputView(&texture, &tool.list, &view, Some(&mut output))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(Some(tool.input.clone())), ..Default::default() };
            let done = context.VideoProcessorBlt(&tool.processor, output.as_ref().ok_or(E_FAIL)?, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done?;
            // The Sink Writer wants to know how much of the buffer is used.
            if let Ok(b) = buffer.cast::<IMF2DBuffer>().and_then(|b| b.GetContiguousLength()) {
                buffer.cast::<IMFMediaBuffer>()?.SetCurrentLength(b)?;
            }
        }
        Ok(sample)
    }

    /// A texture the encoder is done with; waits for one while it works on all of them.
    fn free(&self) -> Result<IMFSample> {
        let mut tries = 0;
        loop {
            // SAFETY: a plain call.
            match unsafe { self.allocator.AllocateSample() } {
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY && tries < 1000 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(1));
                }
                other => return other,
            }
        }
    }
}
