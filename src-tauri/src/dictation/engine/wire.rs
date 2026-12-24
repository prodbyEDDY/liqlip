//! Host ⇄ worker protocol: length-prefixed frames over the worker's stdin / stdout.
//!
//! `[u32 LE length][u8 kind][payload]`; kind 0 is JSON, kind 1 is audio
//! (`[u32 LE stream id][f32 LE …]`, 16 kHz mono).

use std::io::{self, Read, Write};
use std::path::PathBuf;

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::catalog::Arch;
use crate::model::DictationDevice;

/// The worker prints this first: whatever reached stdout before it is skipped.
pub const MAGIC: &[u8; 8] = b"LIQSTT1\n";
/// 10 minutes of audio in one frame, with room to spare.
const MAX_FRAME: usize = 128 * 1024 * 1024;
const JSON: u8 = 0;
const AUDIO: u8 = 1;

/// Everything the worker needs to load a model; also the identity of a loaded engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadSpec {
    /// `Arch` by its variant name, see [`arch`].
    pub arch: String,
    pub dir: PathBuf,
    /// `""` = the model decides.
    pub language: String,
    pub device: DictationDevice,
    /// 0 = auto
    pub threads: u32,
    pub vocabulary: Vec<String>,
    /// Folder with the DirectML build of ONNX Runtime.
    pub directml_dir: PathBuf,
    pub vad: PathBuf,
}

impl LoadSpec {
    pub fn arch(&self) -> Option<Arch> {
        ARCHS.iter().copied().find(|a| format!("{a:?}") == self.arch)
    }
}

/// Every variant of `Arch` (it travels by name).
pub const ARCHS: &[Arch] = &[
    Arch::NemoTransducer,
    Arch::NemoCtc,
    Arch::Transducer,
    Arch::Whisper,
    Arch::SenseVoice,
    Arch::Moonshine,
    Arch::Canary,
    Arch::Paraformer,
    Arch::ZipformerCtc,
    Arch::Qwen3,
    Arch::Cohere,
    Arch::Omnilingual,
    Arch::OnlineTransducer,
    Arch::OnlineNemoCtc,
    Arch::OnlineToneCtc,
    Arch::OnlineParaformer,
    Arch::OrtNemoTdt,
    Arch::TinyAsr,
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToWorker {
    Load(LoadSpec),
    /// `live`: send updates while audio comes.
    Open { id: u32, live: bool },
    Finish { id: u32 },
    Drop { id: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub gpu: bool,
    pub gpu_name: Option<String>,
    pub gpu_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FromWorker {
    Loaded(Placement),
    LoadFailed(String),
    /// The video card failed while working; the engine runs on the CPU now.
    Moved(Placement),
    Update { id: u32, committed: String, tentative: String },
    /// `error` is a technical message for the log; an empty `text` means no speech.
    Done { id: u32, text: String, ms: i64, error: Option<String> },
}

pub enum Frame<T> {
    Msg(T),
    Audio(u32, Vec<f32>),
}

fn write_frame(w: &mut impl Write, kind: u8, parts: &[&[u8]]) -> io::Result<()> {
    let len: usize = parts.iter().map(|p| p.len()).sum();
    w.write_all(&(len as u32).to_le_bytes())?;
    w.write_all(&[kind])?;
    for p in parts {
        w.write_all(p)?;
    }
    w.flush()
}

pub fn write_msg(w: &mut impl Write, msg: &impl Serialize) -> io::Result<()> {
    write_frame(w, JSON, &[&serde_json::to_vec(msg)?])
}

pub fn write_audio(w: &mut impl Write, id: u32, samples: &[f32]) -> io::Result<()> {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    write_frame(w, AUDIO, &[&id.to_le_bytes(), &bytes])
}

pub fn read_frame<T: DeserializeOwned>(r: &mut impl Read) -> io::Result<Frame<T>> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let mut head = [0u8; 5];
    r.read_exact(&mut head)?;
    let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if len > MAX_FRAME {
        return Err(bad("frame too long"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    match head[4] {
        JSON => Ok(Frame::Msg(serde_json::from_slice(&body)?)),
        AUDIO if len >= 4 && len % 4 == 0 => {
            let word = |c: &[u8]| [c[0], c[1], c[2], c[3]];
            let id = u32::from_le_bytes(word(&body));
            Ok(Frame::Audio(id, body[4..].chunks_exact(4).map(|c| f32::from_le_bytes(word(c))).collect()))
        }
        _ => Err(bad("unknown frame")),
    }
}

/// Skip everything up to and including [`MAGIC`].
pub fn sync(r: &mut impl Read) -> io::Result<()> {
    let mut window = [0u8; MAGIC.len()];
    r.read_exact(&mut window)?;
    while &window != MAGIC {
        window.rotate_left(1);
        r.read_exact(&mut window[MAGIC.len() - 1..])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_after_noise() {
        let mut buf = b"running 1 test\n".to_vec();
        buf.extend_from_slice(MAGIC);
        write_msg(&mut buf, &ToWorker::Open { id: 7, live: true }).unwrap();
        write_audio(&mut buf, 7, &[0.5, -1.0]).unwrap();
        let mut r = &buf[..];
        sync(&mut r).unwrap();
        assert!(matches!(read_frame::<ToWorker>(&mut r).unwrap(), Frame::Msg(ToWorker::Open { id: 7, live: true })));
        match read_frame::<ToWorker>(&mut r).unwrap() {
            Frame::Audio(7, s) => assert_eq!(s, [0.5, -1.0]),
            _ => panic!("audio expected"),
        }
        assert!(read_frame::<ToWorker>(&mut r).is_err(), "end of stream");
    }

    #[test]
    fn broken_frames_are_errors() {
        let huge = [0xff, 0xff, 0xff, 0xff, 0];
        assert!(read_frame::<ToWorker>(&mut &huge[..]).is_err());
        let odd = [3, 0, 0, 0, 1, 1, 2, 3];
        assert!(read_frame::<ToWorker>(&mut &odd[..]).is_err());
    }

    #[test]
    fn archs_travel_by_name() {
        for a in ARCHS {
            assert_eq!(ARCHS.iter().filter(|b| format!("{b:?}") == format!("{a:?}")).count(), 1);
        }
    }
}
