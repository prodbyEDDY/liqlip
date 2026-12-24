//! sherpa-onnx recognisers: one configuration per `Arch`, and live decoding with the models
//! that are streaming by nature. Runs in the worker process only: sherpa-onnx ends the process
//! (`_Exit`) on many errors.

use std::path::{Path, PathBuf};

use sherpa_onnx::*;

use super::catalog::Arch;
use super::proto;
use super::stream::{append, RATE};
use super::wire::LoadSpec;

/// A streaming model works in chunks up to 1.12 s and looks ahead: this much silence after the
/// last word pushes it out.
const FLUSH_S: f32 = 1.3;
/// Silence before the first sample: a word right at the start is lost otherwise. More is worse:
/// from 0.8 s on, the multilingual Zipformer turns the first Russian word into Chinese.
const LEAD_S: f32 = 0.5;

fn silence(seconds: f32) -> Vec<f32> {
    vec![0.0; (seconds * RATE as f32) as usize]
}

pub fn is_streaming(arch: Arch) -> bool {
    matches!(arch, Arch::OnlineTransducer | Arch::OnlineNemoCtc | Arch::OnlineToneCtc | Arch::OnlineParaformer)
}

/// Sequence-to-sequence models invent text for silence, the Chinese ones hear an "嗯" in noise.
pub fn invents_text(arch: Arch) -> bool {
    matches!(arch, Arch::SenseVoice | Arch::Paraformer | Arch::Whisper | Arch::Canary | Arch::Moonshine | Arch::Qwen3 | Arch::Cohere)
}

/// A file of the model; missing ones are an error here instead of an exit inside the library.
fn file(dir: &Path, name: &str) -> Result<Option<String>, String> {
    let p = dir.join(name);
    match p.exists() {
        true => Ok(Some(p.to_string_lossy().into_owned())),
        false => Err(format!("{name} is missing")),
    }
}

pub fn offline(arch: Arch, spec: &LoadSpec, threads: usize) -> Result<OfflineRecognizer, String> {
    let f = |name: &str| file(&spec.dir, name);
    let language = (!spec.language.is_empty()).then(|| spec.language.clone());
    let mut c = OfflineRecognizerConfig::default();
    c.decoding_method = Some("greedy_search".into());
    let m = &mut c.model_config;
    m.num_threads = threads as i32;
    m.provider = Some("cpu".into());
    m.debug = false;
    if arch != Arch::Qwen3 {
        m.tokens = f("tokens.txt")?;
    }
    match arch {
        Arch::NemoTransducer | Arch::Transducer => {
            m.transducer = OfflineTransducerModelConfig {
                encoder: f("encoder.onnx")?,
                decoder: f("decoder.onnx")?,
                joiner: f("joiner.onnx")?,
            };
            if arch == Arch::NemoTransducer {
                m.model_type = Some("nemo_transducer".into());
            }
        }
        Arch::NemoCtc => m.nemo_ctc.model = f("model.onnx")?,
        Arch::Whisper => {
            m.whisper.encoder = f("encoder.onnx")?;
            m.whisper.decoder = f("decoder.onnx")?;
            m.whisper.language = language;
            m.whisper.task = Some("transcribe".into());
        }
        Arch::SenseVoice => {
            m.sense_voice.model = f("model.onnx")?;
            m.sense_voice.language = Some(language.unwrap_or_else(|| "auto".into()));
            // Punctuation and digits.
            m.sense_voice.use_itn = true;
        }
        Arch::Moonshine => {
            m.moonshine.encoder = f("encoder.ort")?;
            m.moonshine.merged_decoder = f("decoder.ort")?;
        }
        Arch::Canary => {
            let language = Some(language.unwrap_or_else(|| "en".into()));
            m.canary = OfflineCanaryModelConfig {
                encoder: f("encoder.onnx")?,
                decoder: f("decoder.onnx")?,
                src_lang: language.clone(),
                tgt_lang: language,
                use_pnc: true,
            };
        }
        Arch::Paraformer => m.paraformer.model = f("model.onnx")?,
        Arch::ZipformerCtc => m.zipformer_ctc.model = f("model.onnx")?,
        Arch::Qwen3 => {
            m.qwen3_asr = OfflineQwen3ASRModelConfig {
                conv_frontend: f("conv_frontend.onnx")?,
                encoder: f("encoder.onnx")?,
                decoder: f("decoder.onnx")?,
                tokenizer: f("tokenizer")?,
                // 24 s of speech need more than the defaults leave.
                max_total_len: 1024,
                max_new_tokens: 400,
                hotwords: (!spec.vocabulary.is_empty())
                    .then(|| spec.vocabulary.iter().map(|w| w.replace([',', '<', '>'], " ")).collect::<Vec<_>>().join(",")),
                ..Default::default()
            };
        }
        Arch::Cohere => {
            m.cohere_transcribe = OfflineCohereTranscribeModelConfig {
                encoder: f("encoder.onnx")?,
                decoder: f("decoder.onnx")?,
                language: Some(language.unwrap_or_else(|| "en".into())),
                use_punct: true,
                use_itn: true,
            };
        }
        Arch::Omnilingual => m.omnilingual.model = f("model.onnx")?,
        Arch::OnlineTransducer | Arch::OnlineNemoCtc | Arch::OnlineToneCtc | Arch::OnlineParaformer | Arch::OrtNemoTdt | Arch::TinyAsr => {
            return Err(format!("{arch:?} is not an offline sherpa-onnx model"))
        }
    }
    let words = (arch == Arch::Transducer).then(|| Hotwords::write(spec)).flatten();
    if let Some(w) = &words {
        c.decoding_method = Some("modified_beam_search".into());
        c.max_active_paths = 4;
        c.hotwords_score = HOTWORDS_SCORE;
        c.hotwords_file = Some(w.words.to_string_lossy().into_owned());
        c.model_config.modeling_unit = Some("bpe".into());
        c.model_config.bpe_vocab = Some(w.vocab.to_string_lossy().into_owned());
    }
    OfflineRecognizer::create(&c).ok_or_else(|| "sherpa-onnx refused the model".into())
}

/// The default of sherpa-onnx (1.5) changed no name in the measurements, 4 did, and neither
/// touched ordinary speech (docs/dictation.md §4).
const HOTWORDS_SCORE: f32 = 4.0;

/// The user's vocabulary for a transducer with a `bpe.model`: files sherpa-onnx reads while it
/// loads. Deleted right after.
struct Hotwords {
    words: PathBuf,
    vocab: PathBuf,
}

impl Hotwords {
    fn write(spec: &LoadSpec) -> Option<Hotwords> {
        let model = spec.dir.join("bpe.model");
        if spec.vocabulary.is_empty() || !model.is_file() {
            return None;
        }
        let pieces = proto::sentence_pieces(&model).inspect_err(|e| eprintln!("bpe.model: {e}")).ok()?;
        let words = hotwords(&spec.vocabulary, &pieces);
        if words.is_empty() {
            return None;
        }
        let file = |ext: &str| std::env::temp_dir().join(format!("liqlip-stt-{}.{ext}", std::process::id()));
        let out = Hotwords { words: file("txt"), vocab: file("vocab") };
        let vocab: String = pieces.iter().map(|(p, s)| format!("{p}\t{s}\n")).collect();
        std::fs::write(&out.words, words).ok()?;
        std::fs::write(&out.vocab, vocab).ok()?;
        Some(out)
    }
}

impl Drop for Hotwords {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.words);
        let _ = std::fs::remove_file(&self.vocab);
    }
}

/// One phrase per line in the letters the model writes: most know a single case.
fn hotwords(vocabulary: &[String], pieces: &[(String, f32)]) -> String {
    let letters = || pieces.iter().filter(|(p, _)| !p.starts_with('<')).flat_map(|(p, _)| p.chars());
    let (upper, lower) = (letters().any(char::is_uppercase), letters().any(char::is_lowercase));
    let known: std::collections::HashSet<char> = letters().collect();
    vocabulary
        .iter()
        .map(|w| match (upper, lower) {
            (true, false) => w.to_uppercase(),
            (false, true) => w.to_lowercase(),
            _ => w.clone(),
        })
        .map(|w| w.split_whitespace().collect::<Vec<_>>().join(" "))
        // A letter the model does not have cannot be boosted (and `:` `#` `@` are syntax).
        .filter(|w| !w.is_empty() && w.chars().all(|c| c == ' ' || known.contains(&c) && !matches!(c, ':' | '#' | '@')))
        .map(|w| w + "\n")
        .collect()
}

/// Qwen3-ASR takes the language by its English name.
fn qwen_language(code: &str) -> Option<&'static str> {
    Some(match code {
        "zh" => "Chinese",
        "yue" => "Cantonese",
        "en" => "English",
        "ru" => "Russian",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "ar" => "Arabic",
        "tr" => "Turkish",
        "hi" => "Hindi",
        "id" => "Indonesian",
        "th" => "Thai",
        "vi" => "Vietnamese",
        "nl" => "Dutch",
        "pl" => "Polish",
        "cs" => "Czech",
        "sv" => "Swedish",
        "da" => "Danish",
        "fi" => "Finnish",
        "el" => "Greek",
        "ro" => "Romanian",
        "hu" => "Hungarian",
        "fa" => "Persian",
        "ms" => "Malay",
        _ => return None,
    })
}

pub fn decode(r: &OfflineRecognizer, arch: Arch, language: &str, samples: &[f32]) -> Result<String, String> {
    let s = r.create_stream();
    match arch {
        // The default of 6 cuts the end of Russian and Ukrainian sentences off: Cyrillic takes
        // more tokens. The limit still ends a loop of repeated words.
        Arch::Whisper => s.set_option("max_tokens_per_second", "15"),
        Arch::Qwen3 => {
            if let Some(name) = qwen_language(language) {
                s.set_option("language", name);
            }
        }
        _ => {}
    }
    s.accept_waveform(RATE as i32, samples);
    r.decode(&s);
    let text = s.get_result().ok_or("no result")?.text;
    Ok(if is_whisper_noise(&text) { String::new() } else { text.trim().to_string() })
}

/// The model writes an alphabet in capital letters only: its text is put in lower case then.
/// By alphabet, because one model may shout in Russian and whisper in Vietnamese.
pub fn shouts(dir: &Path) -> bool {
    shouting(&std::fs::read_to_string(dir.join("tokens.txt")).unwrap_or_default())
}

fn shouting(tokens: &str) -> bool {
    let latin = |c: char| c.is_ascii_alphabetic();
    let cyrillic = |c: char| matches!(c, '\u{400}'..='\u{4FF}');
    let words: Vec<&str> = tokens.lines().filter_map(|l| l.split_whitespace().next()).filter(|t| !t.starts_with(['<', '['])).collect();
    let count = |f: &dyn Fn(char) -> bool| words.iter().filter(|w| w.chars().any(f)).count();
    // A Japanese or Chinese model has the 26 letters for "NHK": that is no shouting.
    let only_capitals = |script: &dyn Fn(char) -> bool| {
        count(&|c| script(c) && c.is_uppercase()) > 100 && count(&|c| script(c) && c.is_lowercase()) == 0
    };
    only_capitals(&latin) || only_capitals(&cyrillic)
}

/// Credits of the subtitles Whisper was trained on: it "hears" them in breath and noise.
fn is_whisper_noise(text: &str) -> bool {
    let t = text.trim().trim_end_matches(['.', '!', '…']).to_lowercase();
    ["субтитры сделал dimatorzok", "субтитры создавал dimatorzok", "продолжение следует", "спасибо за просмотр", "thanks for watching", "thank you for watching"]
        .contains(&t.as_str())
}

pub fn online(arch: Arch, spec: &LoadSpec, threads: usize) -> Result<OnlineRecognizer, String> {
    let f = |name: &str| file(&spec.dir, name);
    let mut c = OnlineRecognizerConfig::default();
    c.decoding_method = Some("greedy_search".into());
    // Only Paraformer, which rewrites its text, needs utterances to commit anything. The others
    // only add words, and a reset at an endpoint costs them the first word after the pause.
    c.enable_endpoint = arch == Arch::OnlineParaformer;
    c.rule1_min_trailing_silence = 2.4;
    c.rule2_min_trailing_silence = 1.2;
    // Never by length alone: that would cut inside a word.
    c.rule3_min_utterance_length = 1e6;
    let m = &mut c.model_config;
    m.num_threads = threads as i32;
    m.tokens = f("tokens.txt")?;
    match arch {
        Arch::OnlineTransducer => {
            m.transducer = OnlineTransducerModelConfig {
                encoder: f("encoder.onnx")?,
                decoder: f("decoder.onnx")?,
                joiner: f("joiner.onnx")?,
            }
        }
        Arch::OnlineNemoCtc => m.nemo_ctc.model = f("model.onnx")?,
        Arch::OnlineToneCtc => m.t_one_ctc.model = f("model.onnx")?,
        Arch::OnlineParaformer => {
            m.paraformer = OnlineParaformerModelConfig { encoder: f("encoder.onnx")?, decoder: f("decoder.onnx")? }
        }
        _ => return Err(format!("{arch:?} is not a streaming model")),
    }
    OnlineRecognizer::create(&c).ok_or_else(|| "sherpa-onnx refused the model".into())
}

/// One dictation with a streaming model.
pub struct Online {
    stream: OnlineStream,
    /// Finished utterances (up to the last endpoint).
    done: String,
    /// Greedy transducers and CTC never change what they said; Paraformer does.
    grows_only: bool,
    text: String,
}

impl Online {
    pub fn new(r: &OnlineRecognizer, arch: Arch, language: &str) -> Online {
        let stream = r.create_stream();
        if !language.is_empty() {
            stream.set_option("language", language);
        }
        stream.accept_waveform(RATE as i32, &silence(LEAD_S));
        Online { stream, done: String::new(), grows_only: arch != Arch::OnlineParaformer, text: String::new() }
    }

    pub fn push(&mut self, r: &OnlineRecognizer, samples: &[f32]) {
        self.stream.accept_waveform(RATE as i32, samples);
        self.pump(r);
    }

    fn pump(&mut self, r: &OnlineRecognizer) {
        while r.is_ready(&self.stream) {
            r.decode(&self.stream);
            if r.is_endpoint(&self.stream) {
                self.read(r);
                append(&mut self.done, &std::mem::take(&mut self.text));
                r.reset(&self.stream);
            }
        }
        self.read(r);
    }

    fn read(&mut self, r: &OnlineRecognizer) {
        if let Some(x) = r.get_result(&self.stream) {
            self.text = x.text.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }

    /// `(committed, tentative)`. The last word may still be growing.
    pub fn split(&self) -> (String, String) {
        let at = if self.grows_only { self.text.rfind(' ').unwrap_or(0) } else { 0 };
        let mut committed = self.done.clone();
        append(&mut committed, &self.text[..at]);
        (committed, self.text[at..].trim().to_string())
    }

    pub fn finish(mut self, r: &OnlineRecognizer) -> String {
        self.stream.accept_waveform(RATE as i32, &silence(FLUSH_S));
        self.stream.input_finished();
        if !self.grows_only {
            self.stream.set_option("is_final", "1");
        }
        self.pump(r);
        append(&mut self.done, &self.text);
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotwords_take_the_case_of_the_model() {
        let pieces = |p: &[&str]| p.iter().map(|x| (x.to_string(), 0.0)).collect::<Vec<_>>();
        let words = ["Иван  Да".to_string(), "Liqlip".into(), "а:да".into()];
        assert_eq!(hotwords(&words, &pieces(&["<UNK>", "▁и", "ван", "▁да"])), "иван да\n");
        assert_eq!(hotwords(&words, &pieces(&["ИВАН", "ДА"])), "ИВАН ДА\n");
        assert_eq!(hotwords(&words, &pieces(&["Иван", "да", "Да"])), "Иван Да\n");
    }

    #[test]
    fn capitals_are_judged_by_alphabet() {
        let tokens = |f: &dyn Fn(char, char) -> String| -> String {
            ('А'..='Я').flat_map(|a| ('А'..='Е').map(move |b| (a, b))).map(|(a, b)| f(a, b) + " 1\n").collect()
        };
        let upper = tokens(&|a, b| format!("▁{a}{b}"));
        assert!(shouting(&upper));
        assert!(shouting(&(upper.clone() + "▁cũng 5\n<unk> 6\n")), "Vietnamese in the same list");
        assert!(!shouting(&(upper + "да 7\n")));
        assert!(!shouting("N 1\nH 2\nK 3\n時間 4\n"));
    }

    #[test]
    fn whisper_credits_are_noise_only_alone() {
        assert!(is_whisper_noise(" Субтитры сделал DimaTorzok "));
        assert!(is_whisper_noise("Продолжение следует..."));
        assert!(!is_whisper_noise("Продолжение следует завтра"));
    }
}
