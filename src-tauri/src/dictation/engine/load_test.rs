//! Real downloads and real recognition: every catalog model must load in the engine and hear
//! something, on the processor and on the video card. `node scripts/fetch-stt-runtime.mjs` first. Not part of the normal run (23 GB of traffic):
//!
//! `cargo test --lib loads_and_decodes -- --ignored --nocapture`
//!
//! `LIQLIP_STT_DIR` — work folder (default: the temp folder), `LIQLIP_STT_ONLY` — ids through a
//! comma, `LIQLIP_STT_KEEP=1` — keep the models. A model is deleted as soon as it was checked,
//! so at most four of them are on the disk.

use super::catalog::{Arch, Entry, CATALOG};
use super::download::{self, Control};
use super::files;
use super::host::{HostStream, State, Worker};
use crate::model::{DictationDevice, DictationSettings};
use sherpa_onnx::Wave;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Instant;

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

/// 16 kHz mono, whatever the clip is.
fn samples(w: &Wave) -> Vec<f32> {
    let step = w.sample_rate() as f64 / 16_000.0;
    let s = w.samples();
    (0..(s.len() as f64 / step) as usize)
        .map(|i| {
            let at = i as f64 * step;
            let (a, b) = (s[at as usize], s[(at as usize + 1).min(s.len() - 1)]);
            a + (b - a) * at.fract() as f32
        })
        .collect()
}

/// The engine itself on this model: whole and in 100 ms blocks (as fast as it goes), on the
/// processor and, where it can, on the video card.
fn check(e: &Entry, dir: &Path, clips: &[(&str, Wave)]) -> Result<String, String> {
    let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("stt");
    let mut report = String::new();
    if e.arch == Arch::TinyAsr {
        // There are clips for a few languages only: the file must at least know all it promises.
        let tiny = super::tiny::Tiny::load(dir, 4, &[])?;
        report = format!("{:?}", tiny.langs());
        if let Some(l) = e.languages.iter().find(|l| !tiny.langs().iter().any(|m| m.split(['-', '_']).next() == Some(**l))) {
            return Err(format!("{report}\n    no {l}"));
        }
    }
    for device in [DictationDevice::Cpu, DictationDevice::Gpu] {
        if device == DictationDevice::Gpu && !e.arch.gpu() {
            continue;
        }
        let mut heard = 0;
        let mut loaded: Option<(String, Arc<Worker>)> = None;
        for (lang, wave) in clips.iter().filter(|(lang, _)| e.languages.contains(lang)) {
            let language = if matches!(e.arch, Arch::Canary | Arch::Cohere) { lang } else { "auto" };
            let settings = DictationSettings { device, language: language.into(), ..Default::default() };
            let spec = super::spec(e, dir.to_path_buf(), &settings, "en", &runtime);
            if loaded.as_ref().is_none_or(|(l, _)| *l != spec.language) {
                let w = Arc::new(Worker::start(spec.clone(), super::live_tests::launch, || {}));
                match w.wait_ready() {
                    State::Ready(p) => report += &format!("\n  {device:?} loaded in {} ms, fallback {}", w.load_ms(), p.gpu_fallback),
                    s => return Err(format!("{report}\n  {device:?}: {s:?}")),
                }
                loaded = Some((spec.language.clone(), w));
            }
            let Some((_, w)) = &loaded else { continue };
            let audio = samples(wave);
            let run = |live: bool| {
                let mut s = HostStream::open(w.clone(), live);
                audio.chunks(1600).for_each(|c| s.accept(c));
                s.finish().map_err(|c| format!("{c:?}"))
            };
            let (whole, ms) = run(false)?;
            let (live, _) = run(true)?;
            report += &format!("\n    {lang} \u{d7}{:.1}: {whole}", audio.len() as f64 / 16.0 / ms.max(1) as f64);
            if live != whole {
                report += &format!("\n       live: {live}");
            }
            // Qwen3 layouts can answer with the language tag alone.
            if whole.chars().count() < 5 || live.chars().count() < 5 || whole.starts_with("language ") {
                return Err(format!("{report}\n    no speech in the {lang} answer"));
            }
            heard += 1;
        }
        if heard == 0 && e.arch != Arch::TinyAsr {
            return Err(format!("{report}\n    no clip for {:?}", e.languages));
        }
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
