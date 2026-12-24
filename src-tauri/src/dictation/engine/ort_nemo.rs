//! NeMo and GigaAM models over ONNX Runtime directly (`ort`): the only path to the video card
//! (DirectML), and the CPU path for the models sherpa-onnx cannot run or feeds with features
//! they were not trained on. Decoding is a port of onnx-asr (MIT) / Liquid Tools `parakeet.rs`.
//!
//! Only the encoder runs on the GPU: the decoder is hundreds of tiny calls where dispatch costs
//! more than it saves. DirectML compiles the graph for every new input length (0.3–0.6 s), so
//! the GPU encoder is built for ONE length — [`GPU_FRAMES`] — at load time and every utterance
//! is padded to it; the true length goes in as the model's own mask input.

use std::path::{Path, PathBuf};

use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::{Tensor, TensorElementType, ValueType};

use super::catalog::Arch;
use super::features::{Features, Kind, HOP};
use super::proto::OnnxMeta;

/// 24 s: the longest segment `stream` hands out, padding included.
pub const GPU_FRAMES: usize = 24 * 100;
const MAX_SYMBOLS_PER_FRAME: usize = 10;
const FOREIGN_VOCAB: &str = "the token list is of another model";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Where the encoder runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Cpu,
    /// DXGI adapter index.
    Gpu(i32),
}

struct Files {
    encoder: PathBuf,
    decoder: Option<PathBuf>,
    joiner: Option<PathBuf>,
    vocab: PathBuf,
}

impl Files {
    fn of(arch: Arch, dir: &Path) -> Option<Files> {
        let f = |n: &str| dir.join(n);
        Some(match arch {
            Arch::OrtNemoTdt => {
                Files { encoder: f("encoder.onnx"), decoder: Some(f("decoder_joint.onnx")), joiner: None, vocab: f("vocab.txt") }
            }
            Arch::NemoTransducer => Files {
                encoder: f("encoder.onnx"),
                decoder: Some(f("decoder.onnx")),
                joiner: Some(f("joiner.onnx")),
                vocab: f("tokens.txt"),
            },
            Arch::NemoCtc => Files { encoder: f("model.onnx"), decoder: None, joiner: None, vocab: f("tokens.txt") },
            _ => return None,
        })
    }
}

/// The CPU path must be this one too: no sherpa layout (`OrtNemoTdt`) or GigaAM.
pub fn required(arch: Arch, dir: &Path) -> bool {
    match (arch, Files::of(arch, dir)) {
        (Arch::OrtNemoTdt, _) => true,
        (_, Some(f)) => OnnxMeta::read(&f.encoder).is_ok_and(|m| m.prop("is_giga_am") == "1"),
        _ => false,
    }
}

fn feature_kind(meta: &OnnxMeta, mels: usize) -> Result<Kind, String> {
    if meta.prop("is_giga_am") == "1" {
        // The CTC exports of v3 say version 1 and "v3" in the comment.
        let v3 = meta.int("version").unwrap_or(0) >= 3 || ["v3", "v4"].iter().any(|v| meta.prop("comment").contains(v));
        return Ok(if v3 { Kind::GigaamV3 } else { Kind::GigaamV2 });
    }
    match meta.prop("normalize_type") {
        // onnx-asr exports (`OrtNemoTdt`) carry no metadata: they are all per-feature.
        "per_feature" => Ok(Kind::Nemo { mels, normalize: true }),
        "" if meta.props.is_empty() => Ok(Kind::Nemo { mels, normalize: true }),
        "" | "NA" => Ok(Kind::Nemo { mels, normalize: false }),
        other => Err(format!("normalize_type {other}")),
    }
}

fn session(path: &Path, target: Target, threads: usize, dims: &[(String, i64)]) -> Result<Session, String> {
    let mut b = Session::builder()
        .map_err(err)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(err)?
        .with_intra_threads(threads)
        .map_err(err)?;
    if let Target::Gpu(adapter) = target {
        // DirectML needs sequential execution without memory patterns
        // (onnxruntime.ai/docs/execution-providers/DirectML-ExecutionProvider.html).
        b = b
            .with_parallel_execution(false)
            .map_err(err)?
            .with_memory_pattern(false)
            .map_err(err)?
            // Fused into one DirectML graph, fixed-size encoders of Parakeet and GigaAM v3 return
            // garbage (measured against the CPU, 1.24.4); operator by operator they are exact and
            // as fast (docs/dictation.md §4).
            .with_config_entry("ep.dml.disable_graph_fusion", "1")
            .map_err(err)?
            .with_execution_providers([gpu_provider(adapter)])
            .map_err(err)?;
        for (name, size) in dims {
            b = b.with_dimension_override(name, *size).map_err(err)?;
        }
    }
    b.commit_from_file(path)
        .map_err(|e| format!("{}: {e}", path.file_name().unwrap_or_default().to_string_lossy()))
}

#[cfg(windows)]
fn gpu_provider(adapter: i32) -> ort::ep::ExecutionProviderDispatch {
    ort::ep::DirectML::default().with_device_id(adapter).build().error_on_failure()
}

/// Never asked for: `gpu::best` finds no card here.
#[cfg(not(windows))]
fn gpu_provider(_adapter: i32) -> ort::ep::ExecutionProviderDispatch {
    ort::ep::CPU::default().build()
}

fn is_i64(ty: &ValueType) -> bool {
    matches!(ty, ValueType::Tensor { ty: TensorElementType::Int64, .. })
}

fn int_input(i64_: bool, shape: &[usize], v: i64) -> Result<SessionInputValue<'static>, String> {
    Ok(if i64_ {
        Tensor::from_array((shape.to_vec(), vec![v])).map_err(err)?.into()
    } else {
        Tensor::from_array((shape.to_vec(), vec![v as i32])).map_err(err)?.into()
    })
}

/// The prediction network (and, in one file, the joint one). Inputs go by position, as in
/// sherpa-onnx: the names differ between exports.
struct Decoder {
    net: Session,
    joiner: Option<Session>,
    names: Vec<String>,
    targets_i64: bool,
    length_i64: bool,
    states: [(usize, usize); 2],
}

pub struct OrtAsr {
    encoder: Session,
    inputs: [String; 2],
    decoder: Option<Decoder>,
    vocab: Vec<String>,
    blank: usize,
    features: Features,
    target: Target,
}

struct Encoded {
    /// `[frames][dim]`
    rows: Vec<f32>,
    dim: usize,
    frames: usize,
}

impl OrtAsr {
    /// ONNX Runtime must be initialised (`runtime`).
    pub fn load(arch: Arch, dir: &Path, target: Target, threads: usize) -> Result<OrtAsr, String> {
        let files = Files::of(arch, dir).ok_or("not a NeMo model")?;
        let vocab = load_vocab(&files.vocab)?;
        let blank = vocab.iter().position(|t| t == "<blk>").ok_or("no <blk> in the vocabulary")?;
        let meta = OnnxMeta::read(&files.encoder).map_err(err)?;
        // Batch 1 everywhere; the time axis of the features gets the one GPU length.
        let dims: Vec<(String, i64)> =
            meta.dims.iter().map(|(_, axis, name)| (name.clone(), if *axis == 2 { GPU_FRAMES as i64 } else { 1 })).collect();
        let encoder = session(&files.encoder, target, threads, &dims)?;
        let inputs = match encoder.inputs() {
            [audio, length] if is_i64(length.dtype()) => [audio.name().to_string(), length.name().to_string()],
            other => return Err(format!("encoder with {} inputs", other.len())),
        };
        let mels = match encoder.inputs()[0].dtype().tensor_shape().map(|s| s.to_vec()).as_deref() {
            Some(&[_, m, _]) if m > 0 => m as usize,
            s => return Err(format!("encoder input shape {s:?}")),
        };
        let features = Features::new(feature_kind(&meta, mels)?);
        if features.mels() != mels {
            return Err(format!("{mels} mel bins"));
        }
        let decoder = files
            .decoder
            .map(|path| {
                // Tiny sequential calls: more threads only add hand-offs.
                let net = session(&path, Target::Cpu, 1, &[])?;
                let joiner = files.joiner.map(|p| session(&p, Target::Cpu, 1, &[])).transpose()?;
                let skip = if joiner.is_some() { 0 } else { 1 };
                let ins = net.inputs();
                if ins.len() != skip + 4 {
                    return Err(format!("decoder with {} inputs", ins.len()));
                }
                let state = |i: usize| -> (usize, usize) {
                    let d = |axis: usize, key: &str| {
                        let fixed = ins[i].dtype().tensor_shape().and_then(|s| s.get(axis).copied()).filter(|n| *n > 0);
                        fixed.map(|n| n as usize).or(meta.int(key)).unwrap_or(0)
                    };
                    (d(0, "pred_rnn_layers"), d(2, "pred_hidden"))
                };
                let states = [state(skip + 2), state(skip + 3)];
                if states.iter().any(|s| s.0 * s.1 == 0) {
                    return Err("decoder states of unknown size".into());
                }
                Ok(Decoder {
                    names: ins.iter().map(|i| i.name().to_string()).collect(),
                    targets_i64: is_i64(ins[skip].dtype()),
                    length_i64: is_i64(ins[skip + 1].dtype()),
                    states,
                    net,
                    joiner,
                })
            })
            .transpose()?;
        let mut asr = OrtAsr { encoder, inputs, decoder, vocab, blank, features, target };
        // Compiles the GPU graph; on the CPU it warms the allocator up.
        asr.transcribe(&vec![0.0; 16_000])?;
        Ok(asr)
    }

    pub fn gpu(&self) -> bool {
        self.target != Target::Cpu
    }

    /// 16 kHz mono in [-1, 1].
    pub fn transcribe(&mut self, wave: &[f32]) -> Result<String, String> {
        let Some(enc) = self.encode(wave)? else { return Ok(String::new()) };
        let ids = match &mut self.decoder {
            Some(d) => d.greedy(&enc, self.vocab.len(), self.blank)?,
            None if enc.dim != self.vocab.len() => return Err(FOREIGN_VOCAB.into()),
            None => ctc(&enc, self.blank),
        };
        Ok(join(ids.iter().map(|i| self.vocab[*i].as_str())))
    }

    /// `None`: too short to hold a frame.
    fn encode(&mut self, wave: &[f32]) -> Result<Option<Encoded>, String> {
        // The fixed GPU length holds GPU_FRAMES; longer audio is cut by the caller.
        let wave = if self.gpu() { &wave[..wave.len().min((GPU_FRAMES - 1) * HOP)] } else { wave };
        let m = self.features.compute(wave);
        if m.frames < 4 {
            return Ok(None);
        }
        let (mels, frames) = (self.features.mels(), m.frames);
        let (data, width) = if self.gpu() {
            let mut padded = vec![self.features.silence(); mels * GPU_FRAMES];
            for (to, from) in padded.chunks_exact_mut(GPU_FRAMES).zip(m.data.chunks_exact(frames)) {
                to[..frames].copy_from_slice(from);
            }
            (padded, GPU_FRAMES)
        } else {
            (m.data, frames)
        };
        let ctc = self.decoder.is_none();
        let out = self
            .encoder
            .run(ort::inputs![
                self.inputs[0].as_str() => Tensor::from_array(([1usize, mels, width], data)).map_err(err)?,
                self.inputs[1].as_str() => Tensor::from_array(([1usize], vec![frames as i64])).map_err(err)?,
            ])
            .map_err(err)?;
        let (shape, data) = out[0].try_extract_tensor::<f32>().map_err(err)?;
        let &[_, a, b] = &shape[..] else { return Err(format!("encoder output {shape:?}")) };
        let (a, b) = (a as usize, b as usize);
        // CTC gives [1, T, V], the transducer encoders [1, D, T].
        let (dim, steps) = if ctc { (b, a) } else { (a, b) };
        let valid = if out.len() > 1 {
            match out[1].try_extract_tensor::<i64>() {
                Ok((_, l)) => l.first().copied().unwrap_or(0),
                Err(_) => out[1].try_extract_tensor::<i32>().map_err(err)?.1.first().copied().unwrap_or(0).into(),
            }
        } else {
            // No length output: the subsampling ratio is what the shapes say.
            let ratio = width.div_ceil(steps.max(1)).max(1);
            ((frames - 1) / ratio + 1) as i64
        };
        let frames = (valid.max(0) as usize).min(steps);
        let rows = if ctc {
            data[..frames * dim].to_vec()
        } else {
            let mut rows = vec![0f32; frames * dim];
            for (d, from) in data.chunks_exact(steps).enumerate() {
                for (t, x) in from[..frames].iter().enumerate() {
                    rows[t * dim + d] = *x;
                }
            }
            rows
        };
        Ok(Some(Encoded { rows, dim, frames }))
    }
}

fn argmax(v: &[f32]) -> usize {
    let mut best = 0;
    for (i, x) in v.iter().enumerate() {
        if *x > v[best] {
            best = i;
        }
    }
    best
}

fn ctc(enc: &Encoded, blank: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut prev = blank;
    for row in enc.rows.chunks_exact(enc.dim) {
        let id = argmax(row);
        if id != blank && id != prev {
            out.push(id);
        }
        prev = id;
    }
    out
}

impl Decoder {
    /// Greedy RNN-T; a joint output longer than the vocabulary carries TDT durations.
    fn greedy(&mut self, enc: &Encoded, vocab: usize, blank: usize) -> Result<Vec<usize>, String> {
        let mut states = self.states.map(|(l, h)| vec![0f32; l * h]);
        let mut ids: Vec<usize> = Vec::new();
        // The prediction for the last token stays valid until the next one (split networks).
        let mut predicted: Option<(Vec<i64>, Vec<f32>)> = None;
        let mut next_states = states.clone();
        let (mut t, mut emitted) = (0, 0);
        while t < enc.frames {
            let frame = || Tensor::from_array(([1usize, enc.dim, 1], enc.rows[t * enc.dim..(t + 1) * enc.dim].to_vec())).map_err(err);
            let logits: Vec<f32>;
            if self.joiner.is_none() || predicted.is_none() {
                let mut inputs: Vec<(&str, SessionInputValue)> = Vec::with_capacity(5);
                let mut names = self.names.iter().map(String::as_str);
                let mut name = || names.next().unwrap_or_default();
                if self.joiner.is_none() {
                    inputs.push((name(), frame()?.into()));
                }
                let last = ids.last().copied().unwrap_or(blank) as i64;
                inputs.push((name(), int_input(self.targets_i64, &[1, 1], last)?));
                inputs.push((name(), int_input(self.length_i64, &[1], 1)?));
                for (s, (l, h)) in states.iter().zip(self.states) {
                    inputs.push((name(), Tensor::from_array(([l, 1, h], s.clone())).map_err(err)?.into()));
                }
                let out = self.net.run(inputs).map_err(err)?;
                let (shape, first) = out[0].try_extract_tensor::<f32>().map_err(err)?;
                // The new states are the other float outputs; a length may stand between them.
                let mut rest = (1..out.len()).filter_map(|i| out[i].try_extract_tensor::<f32>().ok());
                let (Some(a), Some(b)) = (rest.next(), rest.next()) else { return Err("decoder without states".into()) };
                next_states = [a.1.to_vec(), b.1.to_vec()];
                predicted = Some((shape.to_vec(), first.to_vec()));
            }
            let Some((shape, value)) = &predicted else { return Err("no prediction".into()) };
            match &mut self.joiner {
                Some(j) => {
                    let names = [j.inputs()[0].name().to_string(), j.inputs()[1].name().to_string()];
                    let out = j
                        .run(ort::inputs![
                            names[0].as_str() => frame()?,
                            names[1].as_str() => Tensor::from_array((shape.clone(), value.clone())).map_err(err)?,
                        ])
                        .map_err(err)?;
                    logits = out[0].try_extract_tensor::<f32>().map_err(err)?.1.to_vec();
                }
                None => logits = value.clone(),
            }
            if logits.len() < vocab {
                return Err(FOREIGN_VOCAB.into());
            }
            let id = argmax(&logits[..vocab]);
            let skip = if logits.len() > vocab { argmax(&logits[vocab..]) } else { 0 };
            if id != blank {
                ids.push(id);
                states = next_states.clone();
                predicted = None;
                emitted += 1;
            }
            if skip > 0 {
                t += skip;
                emitted = 0;
            } else if id == blank || emitted == MAX_SYMBOLS_PER_FRAME {
                t += 1;
                emitted = 0;
            }
        }
        Ok(ids)
    }
}

/// Lines are `<token> <id>`; `▁` marks a word start.
fn load_vocab(path: &Path) -> Result<Vec<String>, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let body = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
    let mut vocab = Vec::new();
    for line in body.lines().filter(|l| !l.is_empty()) {
        // A character model has the space itself as a token.
        let (token, id) = line.rsplit_once(' ').ok_or_else(|| format!("{name}: malformed line"))?;
        let id: usize = id.trim().parse().map_err(|_| format!("{name}: bad id"))?;
        if id > 1 << 20 {
            return Err(format!("{name}: bad id"));
        }
        if vocab.len() <= id {
            vocab.resize(id + 1, String::new());
        }
        vocab[id] = if token.is_empty() { " ".into() } else { token.replace('\u{2581}', " ") };
    }
    Ok(vocab)
}

/// Joins tokens; a space survives only before a word, a quote or a bracket (never before
/// `,` or `.`), and special tokens (`<unk>`, `<|en|>`) disappear.
pub fn join<'a>(tokens: impl Iterator<Item = &'a str>) -> String {
    let raw: String = tokens.filter(|t| !(t.starts_with('<') && t.ends_with('>'))).collect();
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_whitespace() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            match chars.peek() {
                Some(n) if n.is_whitespace() || matches!(n, ',' | '.' | '!' | '?' | ':' | ';' | '%') => {}
                Some(_) => out.push(' '),
                None => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_spaces_words_and_punctuation() {
        let j = |t: &[&str]| join(t.iter().copied());
        assert_eq!(j(&[" Hel", "lo", ",", " world", " ."]), "Hello, world.");
        assert_eq!(j(&[" При", "вет", " «", "мир", "»", "<unk>", "!"]), "Привет «мир»!");
        assert_eq!(j(&[" ", "a", " ", " ", "b", " "]), "a b");
    }

    #[test]
    fn ctc_collapses_repeats() {
        let row = |i: usize| (0..3).map(|k| if k == i { 1.0 } else { 0.0 }).collect::<Vec<f32>>();
        let rows = [0, 0, 2, 0, 1, 1, 2].map(row).concat();
        assert_eq!(ctc(&Encoded { rows, dim: 3, frames: 7 }, 2), [0, 0, 1]);
    }

    #[test]
    fn gigaam_versions_pick_their_features() {
        let meta = |pairs: &[(&str, &str)]| OnnxMeta {
            props: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..Default::default()
        };
        let kind = |p: &[(&str, &str)]| feature_kind(&meta(p), 64).unwrap();
        assert_eq!(kind(&[("is_giga_am", "1"), ("version", "2")]), Kind::GigaamV2);
        assert_eq!(kind(&[("is_giga_am", "1"), ("version", "4")]), Kind::GigaamV3);
        assert_eq!(kind(&[("is_giga_am", "1"), ("version", "1"), ("comment", "v3 with puncutations")]), Kind::GigaamV3);
        assert_eq!(kind(&[]), Kind::Nemo { mels: 64, normalize: true });
        assert_eq!(kind(&[("normalize_type", "")]), Kind::Nemo { mels: 64, normalize: false });
    }
}
