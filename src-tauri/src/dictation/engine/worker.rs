//! The recognition process: `liqlip.exe --stt-worker`, started by `host`.
//!
//! Models run outside the app because the native code can take the process down: sherpa-onnx
//! calls `_Exit` on a broken model, C++ exceptions cannot cross into Rust, and a video driver
//! may crash. Here that costs one dictation, never the clipboard manager. Ending the process
//! also gives all the memory back, which freeing a session does not.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, BufWriter, Write};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sherpa_onnx::{OfflineRecognizer, OnlineRecognizer};

use super::catalog::Arch;
use super::ort_nemo::{self, OrtAsr, Target};
use super::sherpa::{self, Online};
use super::stream::{Decode, Gate, Segmented};
use super::wire::{self, Frame, FromWorker, LoadSpec, Placement, ToWorker, MAGIC};
use super::{gpu, vad};
use crate::model::DictationDevice;

pub const FLAG: &str = "--stt-worker";

/// `true` when this process is the worker and has done its work.
pub fn run_if_worker() -> bool {
    if std::env::args().nth(1).as_deref() != Some(FLAG) {
        return false;
    }
    main();
    true
}

/// Serves stdin until it closes (the app quit, unloaded the model or died).
pub fn main() {
    full_speed();
    let (tx, rx) = channel();
    let dropped: Dropped = Default::default();
    let gone = dropped.clone();
    std::thread::spawn(move || read(tx, &gone));
    let mut out = BufWriter::new(std::io::stdout().lock());
    if out.write_all(MAGIC).is_err() {
        return;
    }
    let Ok(Frame::Msg(ToWorker::Load(spec))) = rx.recv() else { return };
    #[cfg(not(test))]
    let engine = gpu::bind_runtime().and_then(|()| Engine::load(spec));
    // A test binary imports sherpa-onnx the ordinary way: it is bound before `main`.
    #[cfg(test)]
    let engine = Engine::load(spec);
    let mut engine = match engine {
        Ok(e) => e,
        Err(e) => {
            let _ = wire::write_msg(&mut out, &FromWorker::LoadFailed(e));
            return;
        }
    };
    if wire::write_msg(&mut out, &FromWorker::Loaded(engine.placement.clone())).is_ok() {
        serve(&mut engine, &rx, &mut out, &dropped);
    }
}

/// Windows runs processes without a window on the efficient cores at a low clock when it likes
/// to; somebody is waiting for this one.
/// https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation
#[cfg(windows)]
fn full_speed() {
    use windows::Win32::System::Threading::*;
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    let size = std::mem::size_of_val(&state) as u32;
    // SAFETY: `state` lives through the call and `size` is its size. A failure changes nothing.
    let _ = unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const state).cast(), size) };
}

/// A process that serves a visible app is not slowed down on a Mac.
#[cfg(not(windows))]
fn full_speed() {}

/// Streams the host gave up on: known at once, while the queue may hold minutes of audio.
type Dropped = Arc<Mutex<HashSet<u32>>>;

fn read(tx: Sender<Frame<ToWorker>>, dropped: &Dropped) {
    let mut stdin = BufReader::new(std::io::stdin());
    while let Ok(frame) = wire::read_frame::<ToWorker>(&mut stdin) {
        if let Frame::Msg(ToWorker::Drop { id }) = &frame {
            dropped.lock().insert(*id);
        }
        if tx.send(frame).is_err() {
            break;
        }
    }
    // Nobody is waiting for the answer: do not finish a long decode first.
    std::process::exit(0);
}

enum Live {
    Segmented(Segmented),
    Online(Online),
}

struct Stream {
    live: bool,
    kind: Live,
    sent: (String, String),
}

fn serve(engine: &mut Engine, rx: &Receiver<Frame<ToWorker>>, out: &mut impl Write, dropped: &Dropped) {
    let mut streams: HashMap<u32, Stream> = HashMap::new();
    let mut busy = false;
    loop {
        // Everything that has come goes in before the next decode, so audio never queues up:
        // a slow model skips guesses instead of falling behind.
        let next = if busy {
            match rx.try_recv() {
                Ok(f) => Some(f),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match rx.recv_timeout(Duration::from_secs(3600)) {
                Ok(f) => Some(f),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        let ok = match next {
            Some(Frame::Audio(id, samples)) => {
                if let Some(s) = streams.get_mut(&id) {
                    engine.push(s, &samples);
                }
                busy = true;
                continue;
            }
            Some(Frame::Msg(ToWorker::Open { id, live })) => {
                streams.insert(id, engine.open(live));
                continue;
            }
            Some(Frame::Msg(ToWorker::Drop { id })) => {
                streams.remove(&id);
                dropped.lock().remove(&id);
                continue;
            }
            Some(Frame::Msg(ToWorker::Finish { id })) => {
                let Some(s) = streams.remove(&id) else { continue };
                let started = Instant::now();
                let result = engine.finish(s, &|| dropped.lock().contains(&id));
                let (text, error) = match result {
                    Ok(t) => (t, None),
                    Err(e) => (String::new(), Some(e)),
                };
                report_move(engine, out).and_then(|()| {
                    wire::write_msg(out, &FromWorker::Done { id, text, ms: started.elapsed().as_millis() as i64, error })
                })
            }
            Some(Frame::Msg(ToWorker::Load(_))) => continue,
            None => {
                busy = false;
                let mut ok = Ok(());
                for (id, s) in &mut streams {
                    if dropped.lock().contains(id) {
                        continue;
                    }
                    // An error here is not the end: `finish` meets it again and reports it.
                    busy |= engine.step(s).unwrap_or(false);
                    let now = s.text(engine.lowercase);
                    if s.live && now != s.sent {
                        s.sent = now.clone();
                        let msg = FromWorker::Update { id: *id, committed: now.0, tentative: now.1 };
                        ok = ok.and_then(|()| wire::write_msg(out, &msg));
                    }
                }
                ok.and_then(|()| report_move(engine, out))
            }
        };
        if ok.is_err() {
            return;
        }
    }
}

fn report_move(engine: &mut Engine, out: &mut impl Write) -> std::io::Result<()> {
    match std::mem::take(&mut engine.moved) {
        true => wire::write_msg(out, &FromWorker::Moved(engine.placement.clone())),
        false => Ok(()),
    }
}

impl Stream {
    fn text(&self, lowercase: bool) -> (String, String) {
        let (committed, tentative) = match &self.kind {
            Live::Segmented(s) => (s.committed().to_string(), s.tentative().to_string()),
            Live::Online(o) => o.split(),
        };
        if lowercase {
            (committed.to_lowercase(), tentative.to_lowercase())
        } else {
            (committed, tentative)
        }
    }
}

enum Model {
    Offline { recognizer: OfflineRecognizer, arch: Arch, language: String },
    Online(OnlineRecognizer),
    Ort(Box<OrtAsr>),
}

impl Model {
    fn decode(&mut self, samples: &[f32]) -> Result<String, String> {
        match self {
            Model::Offline { recognizer, arch, language } => sherpa::decode(recognizer, *arch, language, samples),
            Model::Ort(m) => m.transcribe(samples),
            Model::Online(_) => Err("a streaming model".into()),
        }
    }
}

/// The loaded model and the voice detector.
pub struct Engine {
    spec: LoadSpec,
    arch: Arch,
    threads: usize,
    model: Model,
    gate: Box<dyn Gate>,
    placement: Placement,
    /// The GPU gave up: the host has to know.
    moved: bool,
    lowercase: bool,
    /// The GPU has recognised something, or was checked against the CPU.
    trusted: bool,
}

/// Performance cores do the work; more threads than this only fight for memory.
fn threads(setting: u32) -> usize {
    match setting {
        0 => std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 8)),
        n => (n as usize).min(64),
    }
}

impl Engine {
    pub fn load(spec: LoadSpec) -> Result<Engine, String> {
        let arch = spec.arch().ok_or("unknown architecture")?;
        let threads = threads(spec.threads);
        // First of all: this binds sherpa-onnx to its own onnxruntime.dll (see `gpu`).
        let (gate, silero) = vad::gate(&spec.vad);
        if !silero {
            eprintln!("voice detector is missing, using loudness");
        }
        let adapter = gpu::best();
        let wanted = match spec.device {
            DictationDevice::Cpu => false,
            DictationDevice::Gpu => true,
            DictationDevice::Auto => arch.gpu() && adapter.as_ref().is_some_and(|a| a.worth_it()),
        };
        let on_gpu = match &adapter {
            Some(a) if wanted && arch.gpu() => gpu::start_directml(&spec.directml_dir)
                .and_then(|()| OrtAsr::load(arch, &spec.dir, Target::Gpu(a.index), threads))
                .inspect_err(|e| eprintln!("video card: {e}"))
                .ok(),
            _ => None,
        };
        let placement = Placement {
            gpu: on_gpu.is_some(),
            gpu_name: adapter.map(|a| a.name),
            gpu_fallback: wanted && on_gpu.is_none(),
        };
        let model = match on_gpu {
            Some(m) => Model::Ort(Box::new(m)),
            None => cpu_model(arch, &spec, threads)?,
        };
        Ok(Engine { arch, threads, model, gate, placement, moved: false, trusted: false, lowercase: sherpa::shouts(&spec.dir), spec })
    }

    fn leave_gpu(&mut self, model: Model) {
        self.model = model;
        self.placement = Placement { gpu: false, gpu_fallback: true, ..self.placement.clone() };
        self.moved = true;
    }

    fn open(&mut self, live: bool) -> Stream {
        let kind = match &self.model {
            Model::Online(r) => Live::Online(Online::new(r, self.arch, &self.spec.language)),
            _ => {
                self.gate = vad::gate(&self.spec.vad).0;
                Live::Segmented(Segmented::new(live))
            }
        };
        Stream { live, kind, sent: Default::default() }
    }

    fn push(&mut self, s: &mut Stream, samples: &[f32]) {
        match (&mut s.kind, &self.model) {
            (Live::Online(o), Model::Online(r)) => o.push(r, samples),
            (Live::Segmented(x), _) => x.push(samples, &mut *self.gate),
            _ => {}
        }
    }

    fn step(&mut self, s: &mut Stream) -> Result<bool, String> {
        match &mut s.kind {
            Live::Segmented(x) => x.step(self),
            Live::Online(_) => Ok(false),
        }
    }

    fn finish(&mut self, s: Stream, stop: &dyn Fn() -> bool) -> Result<String, String> {
        let text = match (s.kind, &self.model) {
            (Live::Online(o), Model::Online(r)) => o.finish(r),
            (Live::Segmented(mut x), _) => x.finish(self, stop)?,
            _ => return Err("the stream does not fit the model".into()),
        };
        Ok(if self.lowercase { text.to_lowercase() } else { text })
    }
}

fn cpu_model(arch: Arch, spec: &LoadSpec, threads: usize) -> Result<Model, String> {
    if sherpa::is_streaming(arch) {
        return sherpa::online(arch, spec, threads).map(Model::Online);
    }
    if ort_nemo::required(arch, &spec.dir) {
        gpu::start_cpu()?;
        return OrtAsr::load(arch, &spec.dir, Target::Cpu, threads).map(|m| Model::Ort(Box::new(m)));
    }
    let recognizer = sherpa::offline(arch, spec, threads)?;
    Ok(Model::Offline { recognizer, arch, language: spec.language.clone() })
}

impl Decode for Engine {
    fn decode(&mut self, samples: &[f32]) -> Result<String, String> {
        let result = self.model.decode(samples);
        if !self.placement.gpu {
            return result;
        }
        match result {
            // The driver was updated or reset, or a game took the memory: go on without it.
            Err(e) => {
                eprintln!("video card: {e}");
                let model = cpu_model(self.arch, &self.spec, self.threads)?;
                self.leave_gpu(model);
                self.decode(samples)
            }
            // Some drivers return garbage instead of an error, and garbage decodes to nothing.
            // Speech without a single word from a card that has not recognised anything yet is
            // checked once on the CPU.
            Ok(t) if t.is_empty() && !self.trusted && samples.len() > 16_000 => {
                self.trusted = true;
                let mut cpu = cpu_model(self.arch, &self.spec, self.threads)?;
                let text = cpu.decode(samples)?;
                if !text.is_empty() {
                    eprintln!("video card: wrong results");
                    self.leave_gpu(cpu);
                }
                Ok(text)
            }
            Ok(t) => {
                self.trusted |= !t.is_empty();
                Ok(t)
            }
        }
    }

    fn invents_text(&self) -> bool {
        sherpa::invents_text(self.arch)
    }
}
