//! Sound of any audio or video file as 16 kHz mono, block by block: a film of three hours never
//! sits in memory.
//!
//! Two readers. Symphonia (pure Rust, inside the app) takes the common containers: MP4 / MOV /
//! M4A, MKV / WebM, MP3, AAC, FLAC, OGG, WAV, AIFF, CAF. It has no Opus, so voice messages and WebM go
//! through `ropus` (pure Rust, too). Everything else (WMA, WMV, AVI, MPEG-TS, AMR, AC-3…) is
//! read by the system itself (`media_win`, `mac/media.rs`): what it knows. No codec pack and no ffmpeg in the installer.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use ropus::OpusMSDecoder;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, Track, TrackType};
use symphonia::core::io::MediaSourceStream;

use crate::dictation::audio::Resampler;
use crate::model::TranscriptError;

/// One reader of one file.
pub trait Blocks {
    /// Appends the next block, mono; its sample rate, `None` at the end. `Err`: the rest of the
    /// file cannot be read.
    fn next(&mut self, mono: &mut Vec<f32>) -> Result<Option<u32>, String>;
    /// 0 = the file does not say.
    fn duration_ms(&self) -> i64;
}

pub struct Media {
    blocks: Box<dyn Blocks>,
    resampler: Option<(u32, Resampler)>,
    mono: Vec<f32>,
    ended: bool,
}

impl Media {
    pub fn open(path: &Path) -> Result<Media, TranscriptError> {
        let mut head = Vec::new();
        File::open(path)
            .and_then(|f| f.take(16).read_to_end(&mut head))
            .map_err(|_| TranscriptError::Unreadable)?;
        // Probing a foreign container finds "MP3 frames" in an AVI: only what is known goes there.
        let ours = if known(&head) { Symphonia::open(path).map(|s| Box::new(s) as Box<dyn Blocks>) } else { Err(TranscriptError::Unsupported) };
        #[cfg(windows)]
        let ours = ours.or_else(|_| super::media_win::open(path));
        #[cfg(target_os = "macos")]
        let ours = ours.or_else(|_| crate::mac::media::open(path));
        Ok(Media { blocks: ours?, resampler: None, mono: Vec::new(), ended: false })
    }

    pub fn duration_ms(&self) -> i64 {
        self.blocks.duration_ms()
    }

    /// Appends the next piece at 16 kHz; `false` at the end.
    pub fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        if self.ended {
            return Ok(false);
        }
        self.mono.clear();
        let got = self.blocks.next(&mut self.mono);
        let rate = match got {
            Ok(Some(rate)) => rate,
            Ok(None) | Err(_) => {
                self.ended = true;
                if let Some((_, r)) = &mut self.resampler {
                    r.flush(out);
                }
                return got.map(|_| true);
            }
        };
        if self.resampler.as_ref().is_none_or(|(r, _)| *r != rate) {
            if let Some((_, r)) = &mut self.resampler {
                r.flush(out);
            }
            self.resampler = Some((rate, Resampler::new(rate)));
        }
        if let Some((_, r)) = &mut self.resampler {
            r.process(&self.mono, out);
        }
        Ok(true)
    }
}

/// The file begins like a container Symphonia reads.
fn known(head: &[u8]) -> bool {
    let at = |n: usize, magic: &[u8]| head.get(n..n + magic.len()) == Some(magic);
    let riff = at(0, b"RIFF") && at(8, b"WAVE");
    let aiff = at(0, b"FORM") && at(8, b"AIF");
    let mp4 = [b"ftyp", b"moov", b"mdat", b"wide", b"free", b"skip"].iter().any(|m| at(4, *m));
    // MPEG audio and ADTS begin with eleven set bits.
    let frames = matches!(head, [0xff, b, ..] if b & 0xe0 == 0xe0);
    riff || aiff || mp4 || frames || at(0, b"ID3") || at(0, b"fLaC") || at(0, b"OggS") || at(0, b"caff") || at(0, b"\x1a\x45\xdf\xa3")
}

enum Codec {
    Symphonia(Box<dyn AudioDecoder>),
    Opus(Box<OpusMSDecoder>, usize),
}

struct Symphonia {
    format: Box<dyn FormatReader>,
    track: u32,
    codec: Codec,
    duration_ms: i64,
    pcm: Vec<f32>,
    opus: Vec<i16>,
}

/// The Opus decoder gives any of its own rates; this one needs no resampling afterwards.
const OPUS_RATE: i32 = 16_000;
/// The longest Opus packet: 120 ms.
const OPUS_PACKET: usize = OPUS_RATE as usize * 120 / 1000;

impl Symphonia {
    fn open(path: &Path) -> Result<Symphonia, TranscriptError> {
        let file = File::open(path).map_err(|_| TranscriptError::Unreadable)?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, MediaSourceStream::new(Box::new(file), Default::default()), Default::default(), Default::default())
            .map_err(|_| TranscriptError::Unsupported)?;
        let (track, codec, duration_ms) = choose(&*format)?;
        Ok(Symphonia { format, track, codec, duration_ms, pcm: Vec::new(), opus: Vec::new() })
    }
}

/// The default sound track, or the first other one that can be decoded.
fn choose(format: &dyn FormatReader) -> Result<(u32, Codec, i64), TranscriptError> {
    let audio = |t: &&Track| t.codec_params.as_ref().is_some_and(|p| p.audio().is_some());
    let first = format.default_track(TrackType::Audio);
    let mut tracks = first.into_iter().chain(format.tracks().iter()).filter(audio).peekable();
    if tracks.peek().is_none() {
        return Err(TranscriptError::NoAudio);
    }
    tracks
        .find_map(|t| {
            let codec = codec(t.codec_params.as_ref()?.audio()?)?;
            // Matroska gives only the length of the whole file.
            let whole = format.media_info();
            let time = t.time_base.zip(t.duration).or(whole.time_base.zip(whole.duration)).and_then(|(b, d)| b.calc_duration(d));
            Some((t.id, codec, time.map_or(0, |t| t.as_millis() as i64)))
        })
        .ok_or(TranscriptError::Unsupported)
}

fn codec(p: &AudioCodecParameters) -> Option<Codec> {
    if p.codec == CODEC_ID_OPUS {
        // `OpusHead` (RFC 7845 §5.1): channels at 9; for the families with a table: the family at 18,
        // streams at 19, coupled streams at 20, then one byte per channel.
        let head = p.extra_data.as_deref().unwrap_or_default();
        let channels = head.get(9).copied().unwrap_or(1).max(1);
        let n = usize::from(channels);
        let table = head.get(21..21 + n).filter(|_| head[18] != 0);
        let decoder = match table {
            Some(map) => OpusMSDecoder::new(OPUS_RATE, channels.into(), head[19].into(), head[20].into(), map),
            None => OpusMSDecoder::new(OPUS_RATE, channels.into(), 1, i32::from(channels == 2), &[0, 1]),
        };
        return decoder.ok().map(|d| Codec::Opus(Box::new(d), n));
    }
    symphonia::default::get_codecs().make_audio_decoder(p, &AudioDecoderOptions::default()).ok().map(Codec::Symphonia)
}

impl Blocks for Symphonia {
    fn next(&mut self, mono: &mut Vec<f32>) -> Result<Option<u32>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(None),
                // The next stream of a chained OGG.
                Err(Error::ResetRequired) => {
                    let (track, codec, _) = choose(&*self.format).map_err(|_| "the next stream")?;
                    (self.track, self.codec) = (track, codec);
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track {
                continue;
            }
            let (rate, channels) = match &mut self.codec {
                Codec::Symphonia(d) => match d.decode(&packet) {
                    Ok(b) => {
                        self.pcm.resize(b.samples_interleaved(), 0.0);
                        b.copy_to_slice_interleaved(&mut self.pcm);
                        (b.spec().rate(), b.spec().channels().count())
                    }
                    // One broken packet is a click, not the end.
                    Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                    Err(e) => return Err(e.to_string()),
                },
                Codec::Opus(d, channels) => {
                    self.opus.resize(OPUS_PACKET * *channels, 0);
                    let Ok(n) = d.decode(Some(&packet.data), packet.data.len() as i32, &mut self.opus, OPUS_PACKET as i32, false) else { continue };
                    self.pcm.clear();
                    self.pcm.extend(self.opus[..n as usize * *channels].iter().map(|s| f32::from(*s) / 32768.0));
                    (OPUS_RATE as u32, *channels)
                }
            };
            if self.pcm.is_empty() || rate == 0 {
                continue;
            }
            downmix(&self.pcm, channels, mono);
            return Ok(Some(rate));
        }
    }

    fn duration_ms(&self) -> i64 {
        self.duration_ms
    }
}

pub fn downmix(pcm: &[f32], channels: usize, mono: &mut Vec<f32>) {
    let n = channels.max(1);
    mono.extend(pcm.chunks_exact(n).map(|f| f.iter().sum::<f32>() / n as f32));
}
