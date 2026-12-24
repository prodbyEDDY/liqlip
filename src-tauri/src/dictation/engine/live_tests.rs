//! Real models, run by hand (docs/dictation.md §4): folders come from `STT_MODELS`
//! (`<Arch>/` or `<Arch>@<name>/`, laid out as `models/<id>/`), `STT_WAVS` (`x.wav` 16 kHz mono
//! with `x.txt`) and `STT_RUNTIME` (`directml/`, `silero_vad.onnx`).
//!
//! `cargo test --lib live_ -- --ignored --nocapture --test-threads=1`

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::host::{HostStream, State, Worker};
use super::wire::LoadSpec;
use super::worker;
#[cfg(windows)]
use super::{gpu, ort_nemo, vad};
use crate::model::DictationDevice;

fn env(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from)
}

/// The worker process of these tests: this very binary, told to run only the test below.
#[test]
#[ignore = "the worker process of the live tests"]
fn worker_entry() {
    if std::env::var_os("STT_WORKER").is_some() {
        worker::main();
    }
}

/// `STT_EXE`: a built `liqlip.exe` serves instead (its DLLs are delay-loaded).
pub fn launch(_spec: &LoadSpec) -> std::io::Result<Command> {
    if let Some(exe) = env("STT_EXE") {
        let mut c = Command::new(exe);
        c.arg(worker::FLAG);
        return Ok(c);
    }
    let mut c = Command::new(std::env::current_exe()?);
    c.args(["dictation::engine::live_tests::worker_entry", "--exact", "--ignored", "--nocapture"]);
    c.env("STT_WORKER", "1");
    Ok(c)
}

fn wav(path: &std::path::Path) -> Vec<f32> {
    let w = sherpa_onnx::Wave::read(&path.to_string_lossy()).expect("wav");
    assert_eq!(w.sample_rate(), 16_000);
    w.samples().to_vec()
}

fn words(t: &str) -> Vec<String> {
    let t = t.to_lowercase().replace('ё', "е");
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Word errors: insertions, deletions and replacements.
fn errors(want: &str, got: &str) -> usize {
    let (a, b) = (words(want), words(got));
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = (diagonal + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    row[b.len()]
}

struct Case {
    name: String,
    spec: LoadSpec,
}

fn cases(device: DictationDevice) -> Vec<Case> {
    let (Some(models), Some(rt)) = (env("STT_MODELS"), env("STT_RUNTIME")) else {
        println!("STT_MODELS / STT_RUNTIME are not set, skipped");
        return Vec::new();
    };
    let only = std::env::var("STT_ONLY").unwrap_or_default();
    let mut out: Vec<Case> = std::fs::read_dir(models)
        .unwrap()
        .filter_map(|e| {
            let dir = e.unwrap().path();
            let name = dir.file_name()?.to_string_lossy().into_owned();
            let spec = LoadSpec {
                arch: name.split('@').next()?.into(),
                dir,
                language: String::new(),
                device,
                threads: 0,
                vocabulary: std::env::var("STT_VOCABULARY").iter().flat_map(|v| v.split(',')).map(String::from).collect(),
                directml_dir: rt.join("directml"),
                vad: rt.join("silero_vad.onnx"),
            };
            let arch = spec.arch()?;
            (name.contains(&only) && (device == DictationDevice::Cpu || arch.gpu())).then_some(Case { name, spec })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn start(spec: &LoadSpec) -> Option<Arc<Worker>> {
    let w = Arc::new(Worker::start(spec.clone(), launch, || {}));
    match w.wait_ready() {
        State::Ready(p) => {
            println!("   loaded in {} ms, gpu={} fallback={}", w.load_ms(), p.gpu, p.gpu_fallback);
            Some(w)
        }
        s => {
            println!("   {s:?}");
            None
        }
    }
}

fn samples() -> Vec<(String, Vec<f32>, String)> {
    let mut v: Vec<_> = std::fs::read_dir(env("STT_WAVS").expect("STT_WAVS"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "wav") && p.with_extension("txt").is_file())
        .map(|p| {
            let text = std::fs::read_to_string(p.with_extension("txt")).unwrap();
            (p.file_stem().unwrap().to_string_lossy().into_owned(), wav(&p), text)
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn whole(device: DictationDevice) {
    for case in cases(device) {
        println!("== {} on {device:?}", case.name);
        let Some(w) = start(&case.spec) else { continue };
        for (name, audio, text) in samples() {
            let mut s = HostStream::open(w.clone(), false);
            s.accept(&audio);
            let (got, ms) = s.finish().expect("recognised");
            let n = words(&text).len();
            println!("   {name:10} {:5.1} s {ms:5} ms  errors {}/{n}  {got}", audio.len() as f32 / 16e3, errors(&text, &got));
        }
    }
}

#[test]
#[ignore = "needs downloaded models"]
fn live_whole_cpu() {
    whole(DictationDevice::Cpu);
}

#[test]
#[ignore = "needs downloaded models and a video card"]
fn live_whole_gpu() {
    whole(DictationDevice::Gpu);
}

/// 100 ms blocks at the speed of speech; the time from the release of the key to the text.
fn streaming(device: DictationDevice) {
    for case in cases(device) {
        println!("== {} streaming on {device:?}", case.name);
        let Some(w) = start(&case.spec) else { continue };
        for (name, audio, text) in samples().into_iter().filter(|s| s.0.contains("long") || s.0.contains("pause")) {
            let mut s = HostStream::open(w.clone(), true);
            let started = Instant::now();
            let (mut updates, mut committed, mut first) = (0, String::new(), None);
            let mut last = Default::default();
            for (i, block) in audio.chunks(1600).enumerate() {
                s.accept(block);
                std::thread::sleep((started + Duration::from_millis(100 * (i as u64 + 1))).saturating_duration_since(Instant::now()));
                let u = s.update();
                if u != last {
                    updates += 1;
                    assert!(u.committed.starts_with(&committed), "committed changed: {committed:?} -> {:?}", u.committed);
                    committed = u.committed.clone();
                    first.get_or_insert(started.elapsed().as_millis());
                    last = u;
                }
            }
            let (got, ms) = s.finish().expect("recognised");
            assert!(got.starts_with(&committed), "final text drops {committed:?}");
            println!(
                "   {name:10} {:5.1} s  finish {ms:4} ms  first words at {:?} ms, {updates} updates, {} committed before the end, errors {}/{}  {got}",
                audio.len() as f32 / 16e3,
                first.unwrap_or(0),
                words(&committed).len(),
                errors(&text, &got),
                words(&text).len()
            );
        }
    }
}

#[test]
#[ignore = "needs downloaded models"]
fn live_stream_cpu() {
    streaming(DictationDevice::Cpu);
}

#[test]
#[ignore = "needs downloaded models and a video card"]
fn live_stream_gpu() {
    streaming(DictationDevice::Gpu);
}

/// Silence and noise give no text, whatever the model.
#[test]
#[ignore = "needs downloaded models"]
fn live_silence() {
    for case in cases(DictationDevice::Cpu) {
        println!("== {} silence", case.name);
        let Some(w) = start(&case.spec) else { continue };
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..16_000 * 5)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 65_536.0 * 0.02 - 0.01
            })
            .collect();
        for (name, audio) in [("zeros", vec![0.0; 16_000 * 5]), ("noise", noise), ("blink", vec![0.1; 300]), ("nothing", vec![])] {
            let mut s = HostStream::open(w.clone(), true);
            s.accept(&audio);
            let (got, ms) = s.finish().expect("recognised");
            println!("   {name}: {got:?} {ms} ms");
        }
    }
}

/// What a user can do to it: broken files, closing while loading, dropping a stream mid-way,
/// killing the process. The test process — the app — survives all of it.
#[test]
#[ignore = "needs downloaded models"]
fn live_failures() {
    let Some(case) = cases(DictationDevice::Cpu).into_iter().next() else { return };
    println!("== {} failures", case.name);
    let dir = std::env::temp_dir().join(format!("liqlip-broken-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (arch, files) in [
        ("Whisper", ["encoder.onnx", "decoder.onnx", "tokens.txt"]),
        ("NemoCtc", ["model.onnx", "tokens.txt", "x"]),
        ("OnlineTransducer", ["encoder.onnx", "decoder.onnx", "tokens.txt"]),
    ] {
        for (what, bytes) in [("empty", &b""[..]), ("garbage", &[7u8; 5000][..])] {
            for f in files {
                std::fs::write(dir.join(f), bytes).unwrap();
            }
            let started = Instant::now();
            let w = Worker::start(LoadSpec { arch: arch.into(), dir: dir.clone(), ..case.spec.clone() }, launch, || {});
            let state = w.wait_ready();
            println!("   {arch} {what}: {state:?} in {} ms", started.elapsed().as_millis());
            assert!(matches!(state, State::Failed(_)));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);

    if case.spec.dir.join("tokens.txt").is_file() {
        // A whole model with the vocabulary of another one: sherpa-onnx ends the process.
        std::fs::create_dir_all(&dir).unwrap();
        for f in std::fs::read_dir(&case.spec.dir).unwrap().map(|e| e.unwrap()) {
            std::fs::hard_link(f.path(), dir.join(f.file_name())).unwrap();
        }
        std::fs::remove_file(dir.join("tokens.txt")).unwrap();
        std::fs::write(dir.join("tokens.txt"), "a 0\nb 1\n<blk> 2\n").unwrap();
        let w = Worker::start(LoadSpec { dir: dir.clone(), ..case.spec.clone() }, launch, || {});
        println!("   foreign tokens.txt: {:?}", w.wait_ready());
        assert!(matches!(w.state(), State::Failed(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    let w = Arc::new(Worker::start(case.spec.clone(), launch, || {}));
    let waiting = w.clone();
    let waiter = std::thread::spawn(move || waiting.wait_ready());
    std::thread::sleep(Duration::from_millis(150));
    let started = Instant::now();
    w.close();
    w.wait_gone(Duration::from_secs(3));
    assert_eq!(waiter.join().unwrap(), State::Closed);
    println!("   closed while loading in {} ms", started.elapsed().as_millis());

    let w = start(&case.spec).unwrap();
    let audio: Vec<f32> = samples().into_iter().flat_map(|s| s.1).collect();
    let mut s = HostStream::open(w.clone(), true);
    s.accept(&audio);
    drop(s);
    let short = &samples()[0];
    let mut s = HostStream::open(w.clone(), false);
    s.accept(&short.1);
    println!("   after a dropped stream: {:?}", s.finish().unwrap());

    let mut s = HostStream::open(w.clone(), true);
    s.accept(&audio);
    let killer = w.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        killer.close();
    });
    println!("   killed while recognising: {:?}", s.finish());
}

/// Ten minutes in one piece.
#[test]
#[ignore = "needs downloaded models"]
fn live_ten_minutes() {
    let one: Vec<_> = samples().into_iter().filter(|s| s.0.starts_with("ru")).collect();
    let (mut audio, mut text) = (Vec::new(), String::new());
    while audio.len() < 16_000 * 600 {
        for (_, a, t) in &one {
            audio.extend_from_slice(a);
            text += " ";
            text += t;
        }
    }
    for device in [DictationDevice::Cpu, DictationDevice::Gpu] {
        for case in cases(device) {
            println!("== {} ten minutes on {device:?}", case.name);
            let Some(w) = start(&case.spec) else { continue };
            let mut s = HostStream::open(w, false);
            s.accept(&audio);
            let (got, ms) = s.finish().expect("recognised");
            println!("   {} s in {ms} ms, errors {}/{}", audio.len() / 16_000, errors(&text, &got), words(&text).len());
        }
    }
}

/// Both copies of `onnxruntime.dll` work in one process: sherpa-onnx's (1.28) next to the exe
/// and the DirectML build (1.24) from its own folder.
#[cfg(windows)]
#[test]
#[ignore = "needs the runtime files"]
fn live_two_runtimes() {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::ProcessStatus::{EnumProcessModules, GetModuleFileNameExW};
    use windows::Win32::System::Threading::GetCurrentProcess;

    let Some(rt) = env("STT_RUNTIME") else { return };
    let (mut gate, silero) = vad::gate(&rt.join("silero_vad.onnx"));
    assert!(silero);
    gpu::start_directml(&rt.join("directml")).unwrap();
    let case = cases(DictationDevice::Gpu).into_iter().next().expect("a NeMo model");
    let adapter = gpu::best().expect("a video card");
    println!("{adapter:?}");
    let mut asr =
        ort_nemo::OrtAsr::load(case.spec.arch().unwrap(), &case.spec.dir, ort_nemo::Target::Gpu(adapter.index), 4).unwrap();

    let (_, audio, _) = samples().swap_remove(0);
    let speech = audio.chunks_exact(512).filter(|w| gate.speech(w)).count();
    println!("sherpa-onnx VAD: {speech} windows of speech; DirectML: {}", asr.transcribe(&audio).unwrap());
    assert!(speech > 10);

    let mut modules = vec![HMODULE::default(); 1024];
    let mut size = 0;
    unsafe {
        EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), (modules.len() * 8) as u32, &mut size).unwrap();
    }
    let paths: Vec<String> = modules[..size as usize / 8]
        .iter()
        .map(|m| {
            let mut p = [0u16; 1024];
            let n = unsafe { GetModuleFileNameExW(Some(GetCurrentProcess()), Some(*m), &mut p) } as usize;
            String::from_utf16_lossy(&p[..n])
        })
        .filter(|p| p.to_lowercase().ends_with("\\onnxruntime.dll") || p.to_lowercase().ends_with("\\directml.dll"))
        .collect();
    println!("{paths:#?}");
    assert_eq!(paths.iter().filter(|p| p.ends_with("onnxruntime.dll")).count(), 2);
    assert_eq!(paths.iter().filter(|p| p.to_lowercase().ends_with("directml.dll")).count(), 1);
}
