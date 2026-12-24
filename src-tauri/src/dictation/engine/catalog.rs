//! Model catalog: ids, files (URL, SHA-256, size), architecture and the user-facing facts.
//! The table itself (`catalog_data.rs`) is generated: `node scripts/stt-catalog.mjs gen`.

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
    /// Streaming: model.onnx tokens.txt (sherpa `t_one_ctc`; an 8 kHz model)
    OnlineToneCtc,
    /// Streaming: encoder.onnx decoder.onnx tokens.txt
    OnlineParaformer,
    /// ONNX Runtime + DirectML, onnx-asr layout: encoder.onnx [encoder.onnx.data]
    /// decoder_joint.onnx nemo128.onnx vocab.txt (port of Liquid Tools `parakeet.rs`)
    OrtNemoTdt,
    /// Streaming, in the app itself (`tiny.rs`): model.tzf.gz silero_vad.onnx.gz, and
    /// tinylid.bin.gz when there is a choice of languages. Not ONNX.
    TinyAsr,
}

impl Arch {
    /// Can run on the video card (DirectML); sherpa-onnx models use the processor.
    pub fn gpu(self) -> bool {
        self == Arch::OrtNemoTdt
    }

    /// Words appear while the user speaks, without decoding everything again and again.
    pub fn streaming(self) -> bool {
        matches!(
            self,
            Arch::OnlineTransducer | Arch::OnlineNemoCtc | Arch::OnlineToneCtc | Arch::OnlineParaformer | Arch::TinyAsr
        )
    }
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

impl Entry {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

pub use super::catalog_data::CATALOG;

pub fn find(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn required(arch: Arch) -> &'static [&'static str] {
        match arch {
            Arch::NemoTransducer | Arch::Transducer | Arch::OnlineTransducer => &["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"],
            Arch::NemoCtc
            | Arch::SenseVoice
            | Arch::Paraformer
            | Arch::ZipformerCtc
            | Arch::Omnilingual
            | Arch::OnlineNemoCtc
            | Arch::OnlineToneCtc => &["model.onnx", "tokens.txt"],
            Arch::Whisper | Arch::Canary | Arch::Cohere | Arch::OnlineParaformer => &["encoder.onnx", "decoder.onnx", "tokens.txt"],
            Arch::Moonshine => &["encoder.ort", "decoder.ort", "tokens.txt"],
            Arch::Qwen3 => &["conv_frontend.onnx", "encoder.onnx", "decoder.onnx", "tokenizer/vocab.json", "tokenizer/merges.txt"],
            Arch::OrtNemoTdt => &["encoder.onnx", "decoder_joint.onnx", "nemo128.onnx", "vocab.txt"],
            Arch::TinyAsr => &["model.tzf.gz", "silero_vad.onnx.gz"],
        }
    }

    fn is_extra(arch: Arch, name: &str) -> bool {
        match arch {
            Arch::Transducer | Arch::OnlineTransducer => name == "bpe.model",
            Arch::Qwen3 => name.starts_with("tokenizer/"),
            Arch::TinyAsr => name == "tinylid.bin.gz",
            _ => name.ends_with(".data"),
        }
    }

    #[test]
    fn catalog_is_consistent() {
        assert!((40..=90).contains(&CATALOG.len()), "{} models", CATALOG.len());
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for e in CATALOG {
            assert!(ids.insert(e.id) && names.insert(e.name), "duplicate {}", e.id);
            // The id is a folder name.
            assert!(e.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b)), "{}", e.id);
            assert!((1..=5).contains(&e.accuracy) && (1..=5).contains(&e.speed), "{}", e.id);
            assert!(!e.languages.is_empty() && e.language_count as usize >= e.languages.len(), "{}", e.id);
            assert!(e.languages.iter().all(|l| (2..=3).contains(&l.len())), "{}", e.id);
            assert_eq!(e.languages.iter().collect::<HashSet<_>>().len(), e.languages.len(), "{}", e.id);
            assert!(!e.license.is_empty() && e.source_url.starts_with("https://"), "{}", e.id);
            assert!(e.note_en.is_ascii() && e.note_ru.chars().any(|c| ('а'..='я').contains(&c)), "{}", e.id);
            assert_eq!(e.streaming, e.arch.streaming(), "{}", e.id);
            assert!(find(e.id).is_some_and(|f| std::ptr::eq(f, e)));
        }
        assert!((3..=4).contains(&CATALOG.iter().filter(|e| e.recommended).count()));
    }

    #[test]
    fn files_are_pinned_and_match_the_architecture() {
        for e in CATALOG {
            let mut names = HashSet::new();
            for f in e.files {
                assert!(names.insert(f.name), "{}: {} twice", e.id, f.name);
                assert!(!f.name.contains("..") && !f.name.contains('\\') && !f.name.starts_with('/'), "{}: {}", e.id, f.name);
                assert!(f.size > 0, "{}: {}", e.id, f.name);
                assert!(f.sha256.len() == 64 && f.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{}: {}", e.id, f.name);
                let rest = f.url.strip_prefix("https://huggingface.co/").unwrap_or_else(|| panic!("{}: {}", e.id, f.url));
                let commit = rest.split("/resolve/").nth(1).and_then(|r| r.split('/').next()).unwrap_or_default();
                assert!(commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()), "{}: {}", e.id, f.url);
            }
            for need in required(e.arch) {
                assert!(names.contains(need), "{} lacks {need}", e.id);
            }
            for name in &names {
                assert!(required(e.arch).contains(name) || is_extra(e.arch, name), "{}: unexpected {name}", e.id);
            }
        }
    }

    /// Liquid Tools must be able to share its Parakeet Ultra (same bytes, other names).
    #[test]
    fn parakeet_ultra_is_the_build_liquid_tools_installs() {
        let hashes: Vec<_> = find("parakeet-ultra").unwrap().files.iter().map(|f| f.sha256).collect();
        for sha in [
            "a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f",
            "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
            "8a2b47169cf3f1b114010e12c0221bc6f07203289477a65a44847b9e3f1e01ed",
            "667ffde2242a560923cba6bc7f69ef03d736f8a36ca9588f2e6f9fa818cf2fc1",
        ] {
            assert!(hashes.contains(&sha), "{sha}");
        }
    }
}
