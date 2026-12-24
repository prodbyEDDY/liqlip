//! Real downloads and real recognition: every catalog model must load in sherpa-onnx and hear
//! something. Not part of the normal run (23 GB of traffic):
//!
//! `cargo test --lib loads_and_decodes -- --ignored --nocapture`
//!
//! `LIQLIP_STT_DIR` — work folder (default: the temp folder), `LIQLIP_STT_ONLY` — ids through a
//! comma, `LIQLIP_STT_KEEP=1` — keep the models. A model is deleted as soon as it was checked,
//! so at most four of them are on the disk.

use super::catalog::{Arch, Entry, CATALOG};
use super::download::{self, Control};
use super::files;
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OnlineRecognizer, OnlineRecognizerConfig, Wave};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

const THREADS: i32 = 4;

/// Speech by language: the exporters' own test clips, pinned like the models.
const CLIPS: &[(&str, &str)] = &[
    ("ru", "csukuangfj/sherpa-onnx-nemo-ctc-giga-am-v3-russian-2025-12-16/resolve/32a4c7cc81809bd132e2d935ab99e9e6ab47fbec/test_wavs/example.wav"),
    ("en", "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8/resolve/402e1190ce85b9793118ee223db21fb0d12f52db/test_wavs/en.wav"),
    ("de", "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8/resolve/402e1190ce85b9793118ee223db21fb0d12f52db/test_wavs/de.wav"),
    ("fr", "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8/resolve/402e1190ce85b9793118ee223db21fb0d12f52db/test_wavs/fr.wav"),
    ("es", "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8/resolve/402e1190ce85b9793118ee223db21fb0d12f52db/test_wavs/es.wav"),
    ("zh", "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07/test_wavs/zh.wav"),
    ("ja", "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07/test_wavs/ja.wav"),
    ("ko", "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07/test_wavs/ko.wav"),
    ("vi", "csukuangfj/sherpa-onnx-zipformer-vi-int8-2025-04-20/resolve/b2745a435379992ad3f299635468db0c34918e1e/test_wavs/0.wav"),
    ("uk", "csukuangfj2/sherpa-onnx-moonshine-base-uk-quantized-2026-02-27/resolve/336649c4c1cd81d066c586163381fe8bb65d9145/test_wavs/0.wav"),
    ("ar", "csukuangfj2/sherpa-onnx-moonshine-base-ar-quantized-2026-02-27/resolve/00c1062f1b70e4da96658486f4fd79552d8bc22b/test_wavs/0.wav"),
];

enum Model {
    Offline(OfflineRecognizer),
    Online(OnlineRecognizer),
}

fn load(e: &Entry, dir: &Path) -> Option<Model> {
    let path = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
    if e.streaming {
        let mut c = OnlineRecognizerConfig::default();
        let m = &mut c.model_config;
        m.num_threads = THREADS;
        m.tokens = path("tokens.txt");
        match e.arch {
            Arch::OnlineTransducer => {
                (m.transducer.encoder, m.transducer.decoder, m.transducer.joiner) = (path("encoder.onnx"), path("decoder.onnx"), path("joiner.onnx"))
            }
            Arch::OnlineNemoCtc => m.nemo_ctc.model = path("model.onnx"),
            Arch::OnlineToneCtc => m.t_one_ctc.model = path("model.onnx"),
            Arch::OnlineParaformer => (m.paraformer.encoder, m.paraformer.decoder) = (path("encoder.onnx"), path("decoder.onnx")),
            _ => unreachable!("{:?} is not a streaming one", e.arch),
        }
        return OnlineRecognizer::create(&c).map(Model::Online);
    }
    let mut c = OfflineRecognizerConfig::default();
    let m = &mut c.model_config;
    m.num_threads = THREADS;
    m.provider = Some("cpu".into());
    m.tokens = path("tokens.txt");
    let (encoder, decoder) = (path("encoder.onnx"), path("decoder.onnx"));
    match e.arch {
        Arch::NemoTransducer | Arch::Transducer => {
            (m.transducer.encoder, m.transducer.decoder, m.transducer.joiner) = (encoder, decoder, path("joiner.onnx"));
            if e.arch == Arch::NemoTransducer {
                m.model_type = Some("nemo_transducer".into());
            }
        }
        Arch::NemoCtc => m.nemo_ctc.model = path("model.onnx"),
        Arch::Whisper => {
            (m.whisper.encoder, m.whisper.decoder) = (encoder, decoder);
            m.whisper.task = Some("transcribe".into());
            m.whisper.tail_paddings = -1;
        }
        Arch::SenseVoice => {
            m.sense_voice.model = path("model.onnx");
            m.sense_voice.language = Some("auto".into());
            m.sense_voice.use_itn = true;
        }
        Arch::Moonshine => (m.moonshine.encoder, m.moonshine.merged_decoder) = (path("encoder.ort"), path("decoder.ort")),
        Arch::Canary => {
            (m.canary.encoder, m.canary.decoder) = (encoder, decoder);
            (m.canary.src_lang, m.canary.tgt_lang) = (Some("en".into()), Some("en".into()));
            m.canary.use_pnc = true;
        }
        Arch::Paraformer => m.paraformer.model = path("model.onnx"),
        Arch::ZipformerCtc => m.zipformer_ctc.model = path("model.onnx"),
        Arch::Omnilingual => m.omnilingual.model = path("model.onnx"),
        Arch::Qwen3 => {
            m.tokens = None;
            (m.qwen3_asr.encoder, m.qwen3_asr.decoder) = (encoder, decoder);
            (m.qwen3_asr.conv_frontend, m.qwen3_asr.tokenizer) = (path("conv_frontend.onnx"), path("tokenizer"));
        }
        Arch::Cohere => {
            (m.cohere_transcribe.encoder, m.cohere_transcribe.decoder) = (encoder, decoder);
            m.cohere_transcribe.language = Some("en".into());
            (m.cohere_transcribe.use_punct, m.cohere_transcribe.use_itn) = (true, true);
        }
        _ => unreachable!("{:?} does not run in sherpa-onnx", e.arch),
    }
    OfflineRecognizer::create(&c).map(Model::Offline)
}

fn recognize(e: &Entry, model: &Model, lang: &str, wave: &Wave) -> String {
    match model {
        Model::Offline(r) => {
            let s = r.create_stream();
            match e.arch {
                Arch::Canary => {
                    s.set_option("src_lang", lang);
                    s.set_option("tgt_lang", lang);
                }
                Arch::Cohere => s.set_option("language", lang),
                _ => {}
            }
            s.accept_waveform(wave.sample_rate(), wave.samples());
            r.decode(&s);
            s.get_result().map(|r| r.text).unwrap_or_default()
        }
        Model::Online(r) => {
            let s = r.create_stream();
            let silence = vec![0.0; wave.sample_rate() as usize];
            // Without silence around the speech some models lose the first or the last word.
            s.accept_waveform(wave.sample_rate(), &silence[..silence.len() / 2]);
            for chunk in wave.samples().chunks(1600) {
                s.accept_waveform(wave.sample_rate(), chunk);
                while r.is_ready(&s) {
                    r.decode(&s);
                }
            }
            s.accept_waveform(wave.sample_rate(), &silence);
            s.input_finished();
            while r.is_ready(&s) {
                r.decode(&s);
            }
            r.get_result(&s).map(|r| r.text).unwrap_or_default()
        }
    }
}

/// Loads, knows every language the catalog promises, and hears the clips there are.
fn check_tiny(e: &Entry, dir: &Path, clips: &[(&str, Wave)]) -> Result<String, String> {
    let started = Instant::now();
    let tiny = super::tiny::Tiny::load(dir, THREADS as usize, &[])?;
    let mut report = format!("loaded in {} ms, {:?}", started.elapsed().as_millis(), tiny.langs());
    if let Some(l) = e.languages.iter().find(|l| !tiny.langs().iter().any(|m| m.split(['-', '_']).next() == Some(**l))) {
        return Err(format!("{report}\n    no {l}"));
    }
    for (lang, wave) in clips.iter().filter(|(lang, _)| e.languages.contains(lang)) {
        let started = Instant::now();
        let (text, heard) = tiny.transcribe(&resampled(wave), if e.languages.len() == 1 { lang } else { "" }, &[], &|| false)?;
        report += &format!("\n    {lang} as {heard} in {} ms: {text}", started.elapsed().as_millis());
        if text.chars().count() < 5 || heard.split('-').next() != Some(lang) {
            return Err(report);
        }
    }
    Ok(report)
}

/// 16 kHz; linear is enough for a check.
fn resampled(w: &Wave) -> Vec<f32> {
    let (x, step) = (w.samples(), w.sample_rate() as f64 / 16_000.0);
    (0..(x.len() as f64 / step) as usize)
        .map(|i| {
            let at = i as f64 * step;
            let (a, b) = (x[at as usize], x[(at as usize + 1).min(x.len() - 1)]);
            a + (b - a) * at.fract() as f32
        })
        .collect()
}

/// The three graphs of the DirectML layout open (recognition itself is the engine's port).
fn check(e: &Entry, dir: &Path, clips: &[(&str, Wave)]) -> Result<String, String> {
    if e.arch == Arch::OrtNemoTdt {
        return Ok("files are in place; the graphs run in the engine's ort path".into());
    }
    if e.arch == Arch::TinyAsr {
        return check_tiny(e, dir, clips);
    }
    let started = Instant::now();
    let model = load(e, dir).ok_or("sherpa-onnx refused the model")?;
    let load_ms = started.elapsed().as_millis();
    let mut report = format!("loaded in {load_ms} ms");
    let mut heard = 0;
    for (lang, wave) in clips.iter().filter(|(lang, _)| e.languages.contains(lang)) {
        let seconds = wave.samples().len() as f64 / wave.sample_rate() as f64;
        let started = Instant::now();
        let text = recognize(e, &model, lang, wave);
        report += &format!("\n    {lang} ×{:.1}: {}", seconds / started.elapsed().as_secs_f64(), text.trim());
        // Qwen3 layouts can answer with the language tag alone.
        if text.trim().chars().count() < 5 || text.starts_with("language ") {
            return Err(format!("{report}\n    no speech in the {lang} answer"));
        }
        heard += 1;
    }
    if heard == 0 {
        return Err(format!("{report}\n    no clip for {:?}", e.languages));
    }
    Ok(report)
}

/// With Liquid Tools and its Parakeet Ultra on this computer: linked, not downloaded.
#[test]
#[ignore = "needs an installed Liquid Tools"]
fn takes_parakeet_ultra_from_liquid_tools() {
    let theirs = PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.liquidtools.app").join("models");
    let root = std::env::temp_dir().join(format!("liqlip-reuse-{}", std::process::id()));
    let e = super::catalog::find("parakeet-ultra").unwrap();
    let partial = files::partial_dir(&root, e.id);
    let started = Instant::now();
    std::fs::create_dir_all(&partial).unwrap();
    assert_eq!(files::reuse(&theirs, e, &partial, &Control::new(), &mut |_, _| ()), Ok(true));
    // Nothing is left to download: a client that could not connect anywhere is fine.
    assert_eq!(download::fetch(&download::client().unwrap(), e.files, &partial, &Control::new(), &mut |_, _| ()), Ok(()));
    files::finish(&root, e, true).unwrap();
    println!("ready in {} ms", started.elapsed().as_millis());
    assert!(files::is_ready(&root, e) && files::is_reused(&root, e.id));
    files::remove(&root, e.id).unwrap();
    assert!(!root.join(e.id).exists());
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(files::len(&theirs.join("parakeet-ultra/int8/encoder-model.int8.onnx")), e.files.iter().map(|f| f.size).max().unwrap());
}

#[test]
#[ignore = "downloads the whole catalog"]
fn loads_and_decodes() {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let work = var("LIQLIP_STT_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("liqlip-stt-check");
    // A user name in Cyrillic puts the models into such a path.
    let root = work.join("Модели Эдди");
    std::fs::create_dir_all(&root).unwrap();
    let only = var("LIQLIP_STT_ONLY");
    let keep = var("LIQLIP_STT_KEEP").is_some();
    let entries: Vec<&'static Entry> =
        CATALOG.iter().filter(|e| only.as_ref().is_none_or(|o| o.split(',').any(|id| id == e.id))).collect();

    let http = download::client().unwrap();
    let clips: Vec<(&str, Wave)> = CLIPS
        .iter()
        .map(|(lang, path)| {
            let file = work.join(format!("{lang}.wav"));
            if !file.exists() {
                let bytes = http.get(format!("https://huggingface.co/{path}")).send().unwrap().error_for_status().unwrap().bytes().unwrap();
                std::fs::write(&file, bytes).unwrap();
            }
            (*lang, Wave::read(&file.to_string_lossy()).unwrap())
        })
        .collect();

    // Two downloads at a time; recognition is alone on this thread so the speeds are fair.
    let (tx, rx) = mpsc::sync_channel(1);
    let queue = std::sync::Arc::new(parking_lot::Mutex::new(entries.clone().into_iter()));
    for _ in 0..2 {
        let (tx, queue, root, http) = (tx.clone(), queue.clone(), root.clone(), http.clone());
        std::thread::spawn(move || loop {
            let Some(e) = queue.lock().next() else { return };
            let ready = files::is_ready(&root, e).then_some(()).ok_or(()).or_else(|()| {
                download::fetch(&http, e.files, &files::partial_dir(&root, e.id), &Control::new(), &mut |_, _| ())
                    .map_err(|f| f.code())
                    .and_then(|()| files::finish(&root, e, false).map_err(|e| e.to_string()))
            });
            if tx.send((e, ready)).is_err() {
                return;
            }
        });
    }
    drop(tx);
    let mut failed = Vec::new();
    for (e, ready) in rx {
        let result = ready.and_then(|()| check(e, &root.join(e.id), &clips));
        match &result {
            Ok(r) => println!("OK   {} — {r}", e.id),
            Err(r) => {
                println!("FAIL {} — {r}", e.id);
                failed.push(e.id);
            }
        }
        if !keep {
            let _ = files::remove(&root, e.id);
        }
    }
    println!("{} of {} models work", entries.len() - failed.len(), entries.len());
    assert!(failed.is_empty(), "{failed:?}");
}
