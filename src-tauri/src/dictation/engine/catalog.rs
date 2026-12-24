//! Model catalog: ids, files (URL, SHA-256, size), architecture and the user-facing facts.
#![allow(dead_code)] // foundation stub

use crate::model::SttFamily;

/// How the runtime loads a model. File names inside `models/<id>/` are fixed per variant and
/// listed next to it, whatever they are called at the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    /// encoder.onnx decoder.onnx joiner.onnx tokens.txt (sherpa `nemo_transducer`)
    NemoTransducer,
    /// model.onnx tokens.txt
    NemoCtc,
    /// encoder.onnx decoder.onnx joiner.onnx tokens.txt [bpe.model]
    Transducer,
    /// encoder.onnx decoder.onnx tokens.txt (external data keeps its original name)
    Whisper,
    /// model.onnx tokens.txt
    SenseVoice,
    /// encoder.ort decoder.ort tokens.txt (Moonshine v2, 2026)
    Moonshine,
    /// encoder.onnx decoder.onnx tokens.txt
    Canary,
    /// model.onnx tokens.txt
    Paraformer,
    /// model.onnx tokens.txt
    ZipformerCtc,
    /// conv_frontend.onnx encoder.onnx decoder.onnx tokenizer/
    Qwen3,
    /// encoder.onnx decoder.onnx tokens.txt
    Cohere,
    /// model.onnx tokens.txt
    Omnilingual,
    /// Streaming: encoder.onnx decoder.onnx joiner.onnx tokens.txt
    OnlineTransducer,
    /// Streaming: model.onnx tokens.txt
    OnlineNemoCtc,
    /// Streaming: encoder.onnx decoder.onnx tokens.txt
    OnlineParaformer,
    /// ONNX Runtime + DirectML, onnx-asr layout: encoder.onnx [encoder.onnx.data]
    /// decoder_joint.onnx nemo128.onnx vocab.txt (port of Liquid Tools `parakeet.rs`)
    OrtNemoTdt,
}

pub struct RemoteFile {
    /// Path inside `models/<id>/`.
    pub name: &'static str,
    /// Direct file URL pinned to a commit (Hugging Face `resolve/<sha>/…`).
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub family: SttFamily,
    pub arch: Arch,
    pub files: &'static [RemoteFile],
    /// ISO 639-1, main ones first.
    pub languages: &'static [&'static str],
    pub language_count: u32,
    /// The recogniser takes a language hint (Whisper, Canary, …).
    pub takes_language: bool,
    pub streaming: bool,
    pub punctuation: bool,
    pub recommended: bool,
    pub accuracy: u32,
    pub speed: u32,
    pub license: &'static str,
    pub source_url: &'static str,
    pub note_en: &'static str,
    pub note_ru: &'static str,
}

pub static CATALOG: &[Entry] = &[];

pub fn find(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.id == id)
}
