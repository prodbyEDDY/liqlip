//! The app's side of the recognition process (`worker`): starting it, waiting for the model,
//! streams, and what happens when it dies. Knows nothing about Tauri.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

use super::catalog::Arch;
use super::inside;
use super::wire::{self, Frame, FromWorker, LoadSpec, Placement, ToWorker};
use super::StreamUpdate;
use crate::model::{DictationDevice, DictationErrorCode};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// A 3 GB model from a slow disk.
const LOAD_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Loading,
    Ready(Placement),
    /// Why, in one word, for the settings page: `corrupt`, `missing_file`, `out_of_memory`,
    /// `crashed`, `timeout`, `runtime`.
    Failed(&'static str),
    /// Ended on purpose.
    Closed,
}

struct Shared {
    state: Mutex<Inner>,
    changed: Condvar,
    /// Tells the engine that the status is different.
    notify: Box<dyn Fn() + Send + Sync>,
}

struct Inner {
    state: State,
    child: Option<Child>,
    /// The process is being ended; its files are still open.
    ending: bool,
    load_ms: i64,
    ended: Option<Instant>,
    updates: HashMap<u32, StreamUpdate>,
    results: HashMap<u32, Result<(String, i64), DictationErrorCode>>,
}

/// A worker process with its model. Dropping it ends the process.
pub struct Worker {
    pub spec: LoadSpec,
    pub started: Instant,
    shared: Arc<Shared>,
    outbox: Sender<Out>,
}

pub enum Out {
    Msg(ToWorker),
    Audio(u32, Vec<f32>),
    /// Nothing more will come: a model inside the app frees its memory.
    Quit,
}

/// How to start the process that serves a model (the tests start it differently).
pub type Launch = fn(&LoadSpec) -> std::io::Result<Command>;

/// The extension point for models served by another program: choose its exe by `spec.arch()`
/// here. Any program will do that speaks `wire` over stdin / stdout: prints `MAGIC`, reads
/// `Load`, answers `Loaded` or `LoadFailed`, then serves streams until stdin closes. Text for
/// the log goes to stderr.
pub fn launch(_spec: &LoadSpec) -> std::io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(super::worker::FLAG);
    Ok(c)
}

impl Worker {
    /// Returns at once; the model loads in the background.
    pub fn start(spec: LoadSpec, launch: Launch, notify: impl Fn() + Send + Sync + 'static) -> Worker {
        let shared = Arc::new(Shared::new(notify));
        let (outbox, inbox) = channel();
        let (s, first) = (shared.clone(), spec.clone());
        std::thread::spawn(move || match first.arch() {
            Some(Arch::TinyAsr) => s.run_inside(first, inbox),
            _ => s.run(first, launch, inbox),
        });
        Worker { spec, started: Instant::now(), shared, outbox }
    }

    pub fn state(&self) -> State {
        self.shared.state.lock().state.clone()
    }

    pub fn load_ms(&self) -> i64 {
        self.shared.state.lock().load_ms
    }

    /// The model has been loaded, whatever happened later.
    pub fn was_ready(&self) -> bool {
        self.load_ms() > 0
    }

    /// When it failed or was closed.
    pub fn ended(&self) -> Option<Instant> {
        self.shared.state.lock().ended
    }

    /// Ends the process now, whatever it is doing; everybody waiting gets an error.
    pub fn close(&self) {
        self.shared.end(State::Closed);
        self.send(Out::Quit);
    }

    /// Blocks until the model is loaded or cannot be.
    pub fn wait_ready(&self) -> State {
        let mut g = self.shared.state.lock();
        while g.state == State::Loading {
            if self.shared.changed.wait_until(&mut g, self.started + LOAD_TIMEOUT).timed_out() && g.state == State::Loading {
                drop(g);
                self.shared.end(State::Failed("timeout"));
                return self.state();
            }
        }
        g.state.clone()
    }

    /// After `close`: blocks until the process has let go of the model files.
    pub fn wait_gone(&self, limit: Duration) {
        let until = Instant::now() + limit;
        let mut g = self.shared.state.lock();
        while g.ending && !self.shared.changed.wait_until(&mut g, until).timed_out() {}
    }

    fn send(&self, m: Out) {
        // A closed channel means the process is gone: `wait` reports that.
        let _ = self.outbox.send(m);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
    }
}

impl Shared {
    fn new(notify: impl Fn() + Send + Sync + 'static) -> Shared {
        Shared {
            state: Mutex::new(Inner {
                state: State::Loading,
                child: None,
                ending: false,
                load_ms: 0,
                ended: None,
                updates: HashMap::new(),
                results: HashMap::new(),
            }),
            changed: Condvar::new(),
            notify: Box::new(notify),
        }
    }

    /// The supervisor thread: starts the process, then reads its messages until it ends.
    fn run(self: Arc<Self>, spec: LoadSpec, launch: Launch, inbox: Receiver<Out>) {
        let started = Instant::now();
        let mut child = match launch(&spec).and_then(|mut c| {
            c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            #[cfg(windows)]
            c.creation_flags(CREATE_NO_WINDOW);
            c.spawn()
        }) {
            Ok(c) => c,
            Err(e) => {
                log(&format!("the recognition process did not start: {e}"));
                return self.end(State::Failed("runtime"));
            }
        };
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        {
            let mut g = self.state.lock();
            if g.state != State::Loading {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            g.child = Some(child);
        }
        let (Some(stdin), Some(stdout), Some(stderr)) = (stdin, stdout, stderr) else {
            return self.end(State::Failed("runtime"));
        };
        // Its last words explain a crash. Neither sherpa-onnx nor the worker prints text there.
        let words = std::thread::spawn(move || {
            let mut last = Vec::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
                last.push(line);
                if last.len() > 6 {
                    last.remove(0);
                }
            }
            last.join(" | ")
        });
        std::thread::spawn(move || write(stdin, spec, inbox));

        let mut r = BufReader::new(stdout);
        let mut why = None;
        if wire::sync(&mut r).is_ok() {
            while let Ok(Frame::Msg(m)) = wire::read_frame::<FromWorker>(&mut r) {
                if let FromWorker::LoadFailed(e) = &m {
                    why = Some(e.clone());
                }
                self.receive(m, started);
            }
        }
        // The pipe closed: the process ended, or never answered.
        let loading = self.state.lock().state == State::Loading;
        let words = words.join().unwrap_or_default();
        if !matches!(self.state.lock().state, State::Closed | State::Failed(_)) {
            let text = why.as_deref().unwrap_or(&words);
            log(&format!("{}: {text}", if loading { "the model did not load" } else { "the recognition process died" }));
            self.end(State::Failed(reason(text, why.is_some())));
        }
    }

    /// TinyASR: the same life without a process, on this thread. A panic costs what a crash costs.
    fn run_inside(self: Arc<Self>, spec: LoadSpec, inbox: Receiver<Out>) {
        let started = Instant::now();
        self.guard(|| inside::serve(&spec, &inbox, &|m| self.receive(m, started), &|id| self.state.lock().updates.contains_key(&id)));
    }

    fn guard(self: &Arc<Self>, work: impl FnOnce() -> Result<(), String>) {
        let why = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
            // `Quit`: the state is `Closed` already.
            Ok(Ok(())) => return,
            Ok(Err(e)) => reason(&e, true),
            Err(_) => "crashed",
        };
        log(&format!("TinyASR stopped: {why}"));
        self.end(State::Failed(why));
    }

    fn receive(&self, m: FromWorker, started: Instant) {
        let mut g = self.state.lock();
        let status = match m {
            FromWorker::Loaded(p) => {
                g.load_ms = started.elapsed().as_millis() as i64;
                log(&format!("loaded on the {} in {} ms", if p.gpu { "GPU" } else { "CPU" }, g.load_ms));
                if g.state == State::Loading {
                    g.state = State::Ready(p);
                }
                true
            }
            FromWorker::Moved(p) => {
                log("the video card failed, going on with the CPU");
                g.state = State::Ready(p);
                true
            }
            // `run` ends the state when the process does.
            FromWorker::LoadFailed(_) => false,
            FromWorker::Update { id, committed, tentative } => {
                if let Some(u) = g.updates.get_mut(&id) {
                    *u = StreamUpdate { tentative: spaced(&committed, &tentative), committed };
                }
                false
            }
            FromWorker::Done { id, text, ms, error } => {
                if let Some(e) = &error {
                    log(&format!("recognition failed: {e}"));
                }
                if g.updates.contains_key(&id) {
                    g.results.insert(id, if error.is_some() { Err(DictationErrorCode::Failed) } else { Ok((text, ms)) });
                }
                false
            }
        };
        drop(g);
        self.changed.notify_all();
        if status {
            (self.notify)();
        }
    }

    fn end(self: &Arc<Self>, state: State) {
        let mut g = self.state.lock();
        if matches!(g.state, State::Closed | State::Failed(_)) {
            return;
        }
        g.state = state;
        g.ended = Some(Instant::now());
        if let Some(mut c) = g.child.take() {
            let _ = c.kill();
            g.ending = true;
            // Reaps it; a killed process ends at once unless a driver holds it.
            let shared = self.clone();
            std::thread::spawn(move || {
                let _ = c.wait();
                shared.state.lock().ending = false;
                shared.changed.notify_all();
            });
        }
        drop(g);
        self.changed.notify_all();
        (self.notify)();
    }
}

fn write(mut stdin: ChildStdin, spec: LoadSpec, inbox: Receiver<Out>) {
    if wire::write_msg(&mut stdin, &ToWorker::Load(spec)).is_err() {
        return;
    }
    while let Ok(m) = inbox.recv() {
        let ok = match m {
            Out::Msg(m) => wire::write_msg(&mut stdin, &m),
            Out::Audio(id, s) => wire::write_audio(&mut stdin, id, &s),
            Out::Quit => return,
        };
        if ok.is_err() {
            return;
        }
    }
    let _ = stdin.flush();
}

fn log(msg: &str) {
    // The messages of the libraries may be long (a whole ONNX Runtime stack).
    crate::logx::warn("dictation", &msg.chars().take(600).collect::<String>());
}

/// The status code of a failure. `explained`: the worker said it itself, it did not crash.
fn reason(text: &str, explained: bool) -> &'static str {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["bad allocation", "bad_alloc", "out of memory", "not enough memory", "8007000e", "887a0005", "failed to allocate"]) {
        "out_of_memory"
    } else if has(&["onnxruntime.dll", "directml.dll", "runtime:", "requested api version"]) {
        "runtime"
    } else if has(&["is missing", "does not exist"]) {
        "missing_file"
    } else if explained || has(&["protobuf", "invalid", "metadata", "token", "load model", "csrc"]) {
        "corrupt"
    } else {
        "crashed"
    }
}

/// One dictation. Keeps the audio, so that a crash of the worker does not lose the speech.
pub struct HostStream {
    pub worker: Arc<Worker>,
    id: u32,
    pub samples: Vec<f32>,
    done: bool,
}

impl HostStream {
    pub fn open(worker: Arc<Worker>, live: bool) -> HostStream {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        worker.shared.state.lock().updates.insert(id, StreamUpdate::default());
        worker.send(Out::Msg(ToWorker::Open { id, live }));
        HostStream { worker, id, samples: Vec::new(), done: false }
    }

    pub fn accept(&mut self, samples: &[f32]) {
        self.samples.extend_from_slice(samples);
        self.worker.send(Out::Audio(self.id, samples.to_vec()));
    }

    pub fn update(&self) -> StreamUpdate {
        self.worker.shared.state.lock().updates.get(&self.id).cloned().unwrap_or_default()
    }

    /// `(text, ms)`; `ms` is the time from the call to the text. `Err(ModelFailed)`: the process
    /// died or hung, another one may do better.
    pub fn finish(&mut self) -> Result<(String, i64), DictationErrorCode> {
        let started = Instant::now();
        // Generous: a large Whisper on an old CPU takes several times the length of the audio.
        let limit = Duration::from_secs(60) + Duration::from_secs_f64(self.samples.len() as f64 / 16_000.0 * 6.0);
        self.worker.send(Out::Msg(ToWorker::Finish { id: self.id }));
        let shared = &self.worker.shared;
        let mut g = shared.state.lock();
        let result = loop {
            if let Some(r) = g.results.remove(&self.id) {
                break r;
            }
            if !matches!(g.state, State::Ready(_)) {
                break Err(DictationErrorCode::ModelFailed);
            }
            if shared.changed.wait_until(&mut g, started + limit).timed_out() {
                drop(g);
                log("recognition hangs");
                shared.end(State::Failed("timeout"));
                return Err(DictationErrorCode::ModelFailed);
            }
        };
        drop(g);
        self.done = true;
        result.map(|(text, _)| (text, started.elapsed().as_millis() as i64))
    }
}

impl Drop for HostStream {
    fn drop(&mut self) {
        let mut g = self.worker.shared.state.lock();
        g.updates.remove(&self.id);
        g.results.remove(&self.id);
        drop(g);
        if !self.done {
            self.worker.send(Out::Msg(ToWorker::Drop { id: self.id }));
        }
    }
}

/// The same model without the video card.
pub fn on_cpu(spec: &LoadSpec) -> LoadSpec {
    LoadSpec { device: DictationDevice::Cpu, ..spec.clone() }
}

/// Models commit whole words, so the guess after them starts a new one: put the space there.
fn spaced(committed: &str, tentative: &str) -> String {
    let mut joined = committed.to_string();
    super::stream::append(&mut joined, tentative);
    joined[committed.len()..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guess_starts_with_the_space_before_it() {
        assert_eq!(spaced("Привет.", "Как"), " Как");
        assert_eq!(spaced("", "Как"), "Как");
        assert_eq!(spaced("你好。", "今天"), "今天");
        assert_eq!(spaced("Привет.", ""), "");
    }

    #[test]
    fn a_panic_inside_the_app_is_a_failed_model() {
        let shared = Arc::new(Shared::new(|| {}));
        shared.guard(|| panic!("index out of bounds"));
        assert_eq!(shared.state.lock().state, State::Failed("crashed"));
    }

    #[test]
    fn a_broken_tinyasr_model_says_why() {
        let dir = std::env::temp_dir().join(format!("liqlip-tiny-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let start = || {
            let spec = LoadSpec {
                arch: "TinyAsr".into(),
                dir: dir.clone(),
                language: String::new(),
                device: DictationDevice::Cpu,
                threads: 0,
                vocabulary: Vec::new(),
                directml_dir: Default::default(),
                vad: Default::default(),
            };
            let w = Arc::new(Worker::start(spec, |_| panic!("no process"), || {}));
            w.wait_ready();
            // Somebody who has a stream open is told, too.
            let mut s = HostStream::open(w.clone(), true);
            s.accept(&[0.0; 1600]);
            assert_eq!(s.finish(), Err(DictationErrorCode::ModelFailed));
            w.state()
        };
        assert_eq!(start(), State::Failed("missing_file"));
        for f in ["model.tzf.gz", "silero_vad.onnx.gz"] {
            std::fs::write(dir.join(f), b"<html>not found</html>").unwrap();
        }
        assert_eq!(start(), State::Failed("corrupt"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reasons_are_short_codes() {
        assert_eq!(reason("tokens.txt is missing", true), "missing_file");
        assert_eq!(reason("std::exception: bad allocation", false), "out_of_memory");
        assert_eq!(reason("Load model from encoder.onnx failed:Protobuf parsing failed.", false), "corrupt");
        assert_eq!(reason("failed to load from `C:\\x\\onnxruntime.dll`", true), "runtime");
        assert_eq!(reason("", false), "crashed");
    }
}
