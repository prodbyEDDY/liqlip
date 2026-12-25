//! Microphone capture (WASAPI through cpal), 16 kHz mono f32, levels, device list.
//! See docs/dictation.md §3.
//!
//! Three threads per recording:
//! - cpal's own WASAPI thread runs the callback: mix to mono, store into the [`ring`], wake the
//!   worker — nothing else;
//! - `liqlip-mic` opens the device, owns the stream and watches it (error callback, a device that
//!   stopped delivering, a changed system default), so a hung driver hangs only this thread;
//! - `liqlip-mic-worker` resamples and hands the samples on.
//!
//! Shared mode only: the format is the device's mix format, whatever it is.

mod meter;
mod resample;
mod ring;

pub use meter::{is_silent, LevelMeter, SilenceTracker};
pub use resample::{Resampler, OUT_RATE};

use crate::events;
use crate::model::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamError};
use parking_lot::Mutex;
use ring::Ring;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Longest wait for a driver to open the device.
const OPEN_LIMIT: Duration = Duration::from_secs(3);
/// A Bluetooth headset switches profiles before the first sample.
const FIRST_DATA_LIMIT: Duration = Duration::from_secs(6);
/// An open microphone delivers all the time, silence included; a gap means it is gone.
const DATA_GAP_LIMIT: Duration = Duration::from_secs(3);
/// Another app may hold the device in exclusive mode for a moment.
const IN_USE_RETRY: Duration = Duration::from_millis(1200);
const CLOSE_LIMIT: Duration = Duration::from_millis(500);
const DRAIN_LIMIT: Duration = Duration::from_millis(1500);
/// Seconds of audio the ring holds while the worker is busy.
const RING_SECS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEvent {
    /// The device disappeared or the driver failed; no more samples follow.
    Lost,
}

/// State shared by the threads of one recording.
struct Shared {
    /// `stop()` was called (or nobody waits for the open any more).
    stop: AtomicBool,
    /// No more samples will be written: the stream is dropped or given up on.
    closed: AtomicBool,
    lost: AtomicBool,
    failed: AtomicBool,
    started: Instant,
    /// Milliseconds since `started` of the newest block; 0 = none yet.
    last_data: AtomicU64,
    worker: OnceLock<std::thread::Thread>,
    samples: Mutex<Vec<f32>>,
}

impl Shared {
    fn wake_worker(&self) {
        if let Some(t) = self.worker.get() {
            t.unpark();
        }
    }
}

/// A running recording. Samples reach `on_samples` as 16 kHz mono f32 in small blocks, on the
/// capture worker thread (never the WASAPI callback).
pub struct Recording {
    shared: Arc<Shared>,
    capture: Option<JoinHandle<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Recording {
    /// Open the device (`""` = system default). Returns within ~3 s even with a hung driver.
    pub fn start(
        mic: &str,
        on_samples: impl FnMut(&[f32]) + Send + 'static,
        on_event: impl FnMut(AudioEvent) + Send + 'static,
    ) -> Result<Recording, DictationErrorCode> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            started: Instant::now(),
            last_data: AtomicU64::new(0),
            worker: OnceLock::new(),
            samples: Mutex::new(Vec::new()),
        });
        let (ready_tx, ready_rx) = mpsc::channel();
        let capture = std::thread::Builder::new()
            .name("liqlip-mic".into())
            .spawn({
                let (shared, mic) = (shared.clone(), mic.to_string());
                move || capture_thread(&shared, &mic, &ready_tx)
            })
            .map_err(|e| {
                crate::logx::warn("dictation", &format!("microphone thread: {e}"));
                DictationErrorCode::Failed
            })?;
        let opened = match ready_rx.recv_timeout(OPEN_LIMIT) {
            Ok(r) => r?,
            Err(_) => {
                // Not joined: the open is stuck inside the driver, and so would we be. The thread
                // sees `stop` if the call ever returns.
                shared.stop.store(true, Ordering::Release);
                crate::logx::warn("dictation", "the microphone did not open in time");
                return Err(DictationErrorCode::NoMic);
            }
        };
        let worker = std::thread::Builder::new().name("liqlip-mic-worker".into()).spawn({
            let shared = shared.clone();
            move || worker_thread(&shared, &opened, on_samples, on_event)
        });
        match worker {
            Ok(w) => {
                let _ = shared.worker.set(w.thread().clone());
                Ok(Recording { shared, capture: Some(capture), worker: Some(w) })
            }
            Err(e) => {
                crate::logx::warn("dictation", &format!("microphone worker: {e}"));
                shared.stop.store(true, Ordering::Release);
                capture.thread().unpark();
                Err(DictationErrorCode::Failed)
            }
        }
    }

    /// Stop and return everything recorded (16 kHz mono). At most ~2 s, whatever the driver does.
    pub fn stop(mut self) -> Vec<f32> {
        self.close();
        std::mem::take(&mut *self.shared.samples.lock())
    }

    fn close(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(c) = self.capture.take() {
            c.thread().unpark();
            join_within(c, CLOSE_LIMIT, "stream");
        }
        // Normally set by the capture thread; a stuck one must not keep the worker waiting.
        self.shared.closed.store(true, Ordering::Release);
        if let Some(w) = self.worker.take() {
            w.thread().unpark();
            join_within(w, DRAIN_LIMIT, "worker");
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.close();
    }
}

/// Closing a stream of an unplugged device can block in the driver: leave the thread behind then.
fn join_within(h: JoinHandle<()>, limit: Duration, what: &str) {
    let deadline = Instant::now() + limit;
    while !h.is_finished() {
        if Instant::now() >= deadline {
            crate::logx::warn("dictation", &format!("microphone {what} did not close in time"));
            return;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    let _ = h.join();
}

struct Opened {
    ring: Arc<Ring>,
    rate: u32,
}

struct OpenStream {
    stream: cpal::Stream,
    opened: Opened,
    /// Id of the device when the recording follows the system default.
    default: Option<String>,
}

fn capture_thread(shared: &Arc<Shared>, mic: &str, ready: &mpsc::Sender<Result<Opened, DictationErrorCode>>) {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("LIQLIP_MIC_WAV") {
        return play_wav(shared, std::path::Path::new(&path), ready);
    }
    let host = cpal::default_host();
    let OpenStream { stream, opened, default } = match open(&host, mic, shared) {
        Ok(o) => o,
        Err(code) => {
            let _ = ready.send(Err(code));
            return;
        }
    };
    if ready.send(Ok(opened)).is_err() {
        return;
    }
    let mut ticks = 0u32;
    while !shared.stop.load(Ordering::Acquire) {
        std::thread::park_timeout(Duration::from_millis(250));
        ticks += 1;
        let now = shared.started.elapsed();
        let last = Duration::from_millis(shared.last_data.load(Ordering::Relaxed));
        let why = if shared.failed.load(Ordering::Acquire) {
            "the driver reported an error"
        } else if last.is_zero() && now > OPEN_LIMIT + FIRST_DATA_LIMIT {
            "no audio came"
        } else if !last.is_zero() && now.saturating_sub(last) > DATA_GAP_LIMIT {
            "audio stopped coming"
        } else if ticks % 4 == 0 && default.is_some() && host.default_input_device().as_ref().and_then(device_id) != default {
            "the default microphone changed"
        } else {
            continue;
        };
        if !shared.stop.load(Ordering::Acquire) {
            crate::logx::warn("dictation", &format!("microphone lost: {why}"));
            shared.lost.store(true, Ordering::Release);
        }
        break;
    }
    drop(stream); // joins the WASAPI thread: no callback after this
    shared.closed.store(true, Ordering::Release);
    shared.wake_worker();
}

/// Debug builds: a 16-bit PCM mono WAV (44-byte header) plays instead of the microphone, in real
/// time, then silence — the whole dictation can be exercised without recording anybody.
#[cfg(debug_assertions)]
fn play_wav(shared: &Arc<Shared>, path: &std::path::Path, ready: &mpsc::Sender<Result<Opened, DictationErrorCode>>) {
    let Some((head, pcm)) = std::fs::read(path).ok().filter(|b| b.len() > 44).map(|mut b| {
        let pcm = b.split_off(44);
        (b, pcm)
    }) else {
        let _ = ready.send(Err(DictationErrorCode::NoMic));
        return;
    };
    let rate = u32::from_le_bytes([head[24], head[25], head[26], head[27]]);
    let ring = Arc::new(Ring::new(rate as usize * RING_SECS));
    if ready.send(Ok(Opened { ring: ring.clone(), rate })).is_err() {
        return;
    }
    let block = rate as usize / 100;
    let mut samples = pcm.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0);
    let start = Instant::now();
    let mut blocks = 0u32;
    while !shared.stop.load(Ordering::Acquire) {
        ring.push((0..block).map(|_| samples.next().unwrap_or(0.0)));
        shared.wake_worker();
        blocks += 1;
        std::thread::sleep((Duration::from_millis(10) * blocks).saturating_sub(start.elapsed()));
    }
    shared.closed.store(true, Ordering::Release);
    shared.wake_worker();
}

fn worker_thread(
    shared: &Shared,
    opened: &Opened,
    mut on_samples: impl FnMut(&[f32]),
    mut on_event: impl FnMut(AudioEvent),
) {
    let mut resampler = Resampler::new(opened.rate);
    let (mut raw, mut out) = (Vec::new(), Vec::new());
    loop {
        // Read before the ring: samples stored before `closed` are then certainly seen.
        let closed = shared.closed.load(Ordering::Acquire);
        raw.clear();
        out.clear();
        opened.ring.pop_into(&mut raw);
        resampler.process(&raw, &mut out);
        if closed {
            resampler.flush(&mut out);
        }
        if !out.is_empty() {
            shared.samples.lock().extend_from_slice(&out);
            on_samples(&out);
        }
        if closed {
            break;
        }
        if raw.is_empty() {
            std::thread::park_timeout(Duration::from_millis(50));
        }
    }
    if opened.ring.dropped() > 0 {
        crate::logx::warn("dictation", &format!("{} samples dropped: the worker was too slow", opened.ring.dropped()));
    }
    if shared.lost.load(Ordering::Acquire) {
        on_event(AudioEvent::Lost);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenError {
    Denied,
    InUse,
    Gone,
    Other,
}

/// cpal reports WASAPI failures as text with the HRESULT inside: `(0x80070005)` from
/// `windows::core::Error`, `(os error -2147024891)` through `std::io::Error`.
/// - `E_ACCESSDENIED`: microphone access is off in Windows privacy settings;
/// - `AUDCLNT_E_DEVICE_IN_USE` 0x8889000A: another app has the device in exclusive mode
///   (learn.microsoft.com/windows/win32/api/audioclient/nf-audioclient-iaudioclient-initialize).
fn classify(text: &str) -> OpenError {
    let has = |hr: u32| text.contains(&format!("{hr:08X}")) || text.contains(&format!("{}", hr as i32));
    if has(0x8007_0005) {
        OpenError::Denied
    } else if has(0x8889_000A) {
        OpenError::InUse
    } else {
        OpenError::Other
    }
}

/// The chosen device, or the system default when it is not set, unplugged or cannot be opened.
fn open(host: &cpal::Host, mic: &str, shared: &Arc<Shared>) -> Result<OpenStream, DictationErrorCode> {
    // Without the permission CoreAudio opens the microphone all the same and gives silence.
    #[cfg(target_os = "macos")]
    {
        use crate::mac::permissions;
        let answer = permissions::microphone();
        if answer != MicPermission::Granted {
            if answer == MicPermission::Ask {
                permissions::ask_microphone();
            }
            return Err(DictationErrorCode::MicDenied);
        }
    }
    let mut denied = false;
    if !mic.is_empty() {
        let chosen = host.input_devices().ok().and_then(|mut all| all.find(|d| device_id(d).as_deref() == Some(mic)));
        match chosen.map(|d| open_retrying(&d, shared)) {
            Some(Ok((stream, opened))) => return Ok(OpenStream { stream, opened, default: None }),
            Some(Err(e)) => {
                denied = e == OpenError::Denied;
                crate::logx::warn("dictation", &format!("chosen microphone: {e:?}; trying the system default"));
            }
            None => crate::logx::warn("dictation", "chosen microphone is not connected; using the system default"),
        }
    }
    let result = match host.default_input_device() {
        Some(d) => open_retrying(&d, shared).map(|(stream, opened)| OpenStream { stream, opened, default: device_id(&d) }),
        None => Err(OpenError::Gone),
    };
    result.map_err(|e| {
        crate::logx::warn("dictation", &format!("default microphone: {e:?}"));
        if denied || e == OpenError::Denied {
            DictationErrorCode::MicDenied
        } else {
            DictationErrorCode::NoMic
        }
    })
}

fn open_retrying(device: &cpal::Device, shared: &Arc<Shared>) -> Result<(cpal::Stream, Opened), OpenError> {
    loop {
        match open_device(device, shared) {
            Err(OpenError::InUse) if shared.started.elapsed() < IN_USE_RETRY => std::thread::sleep(Duration::from_millis(150)),
            r => return r,
        }
    }
}

fn open_device(device: &cpal::Device, shared: &Arc<Shared>) -> Result<(cpal::Stream, Opened), OpenError> {
    let error = |step: &str, e: &dyn std::fmt::Display| {
        let text = e.to_string();
        crate::logx::warn("dictation", &format!("microphone {step}: {text}"));
        classify(&text)
    };
    let supported = device.default_input_config().map_err(|e| error("format", &e))?;
    let (rate, format) = (supported.sample_rate(), supported.sample_format());
    let ring = Arc::new(Ring::new(rate as usize * RING_SECS));
    let mut mixer = Mixer::new(supported.channels() as usize);
    let stream = device
        .build_input_stream_raw(
            &supported.config(),
            format,
            {
                let (ring, shared) = (ring.clone(), shared.clone());
                move |data: &cpal::Data, _: &cpal::InputCallbackInfo| {
                    mixer.push_data(data, &ring);
                    let ms = shared.started.elapsed().as_millis() as u64;
                    shared.last_data.store(ms.max(1), Ordering::Relaxed);
                    shared.wake_worker();
                }
            },
            {
                let shared = shared.clone();
                move |e: StreamError| {
                    // An overrun is a gap in the sound, not the end of it.
                    if !matches!(e, StreamError::BufferUnderrun) {
                        shared.failed.store(true, Ordering::Release);
                    }
                }
            },
            None,
        )
        .map_err(|e| error("open", &e))?;
    stream.play().map_err(|e| error("start", &e))?;
    Ok((stream, Opened { ring, rate }))
}

/// N channels → mono. Only channels that have carried a signal count: a microphone in the first
/// input of an eight-input interface must not come out eight times quieter.
struct Mixer {
    live: Vec<bool>,
}

/// −80 dBFS.
const CHANNEL_ALIVE: f32 = 1e-4;

impl Mixer {
    fn new(channels: usize) -> Mixer {
        Mixer { live: vec![false; channels.max(1)] }
    }

    fn push_data(&mut self, data: &cpal::Data, ring: &Ring) {
        match data.sample_format() {
            SampleFormat::F32 => self.push::<f32>(data, ring),
            SampleFormat::I16 => self.push::<i16>(data, ring),
            SampleFormat::I24 => self.push::<cpal::I24>(data, ring),
            SampleFormat::I32 => self.push::<i32>(data, ring),
            SampleFormat::U8 => self.push::<u8>(data, ring),
            SampleFormat::I8 => self.push::<i8>(data, ring),
            SampleFormat::U16 => self.push::<u16>(data, ring),
            SampleFormat::U32 => self.push::<u32>(data, ring),
            SampleFormat::I64 => self.push::<i64>(data, ring),
            SampleFormat::F64 => self.push::<f64>(data, ring),
            // Not produced by the WASAPI back-end: silence is reported as "no audio".
            _ => {}
        }
    }

    fn push<T: SizedSample>(&mut self, data: &cpal::Data, ring: &Ring)
    where
        f32: FromSample<T>,
    {
        if let Some(samples) = data.as_slice::<T>() {
            self.mix(samples, ring);
        }
    }

    fn mix<T: Sample>(&mut self, samples: &[T], ring: &Ring)
    where
        f32: FromSample<T>,
    {
        let live = &mut self.live;
        for (i, s) in samples.iter().enumerate() {
            let channel = i % live.len();
            if !live[channel] && f32::from_sample(*s).abs() > CHANNEL_ALIVE {
                live[channel] = true;
            }
        }
        let gain = 1.0 / live.iter().filter(|l| **l).count().max(1) as f32;
        ring.push(samples.chunks_exact(live.len()).map(|frame| {
            let sum: f32 = frame.iter().zip(live.iter()).filter(|(_, l)| **l).map(|(s, _)| f32::from_sample(*s)).sum();
            // A broken driver can deliver NaN, which would poison the resampler.
            let v = sum * gain;
            if v.is_finite() {
                v
            } else {
                0.0
            }
        }));
    }
}

/// The WASAPI endpoint id: survives reconnecting and renaming
/// (learn.microsoft.com/windows/win32/coreaudio/endpoint-id-strings).
fn device_id(d: &cpal::Device) -> Option<String> {
    d.id().ok().map(|id| id.1)
}

/// "Microphone (Realtek Audio)": the endpoint's friendly name; cpal keeps it as an extra line and
/// uses the short "Microphone" as the name.
fn device_name(d: &cpal::Device) -> Option<String> {
    let desc = d.description().ok()?;
    Some(desc.extended().first().cloned().unwrap_or_else(|| desc.name().to_string()))
}

fn list() -> Result<Vec<MicInfo>, String> {
    let host = cpal::default_host();
    let default = host.default_input_device().as_ref().and_then(device_id);
    let mut out: Vec<MicInfo> = host
        .input_devices()
        .map_err(|e| format!("failed: {e}"))?
        .filter_map(|d| {
            let id = device_id(&d)?;
            Some(MicInfo { name: device_name(&d)?, is_default: default.as_ref() == Some(&id), id })
        })
        .collect();
    out.sort_by_key(|m| !m.is_default);
    Ok(out)
}

// ── Microphone test (settings) ──────────────────────────────────────────────

static TEST: Mutex<Option<Recording>> = Mutex::new(None);
/// The generation of the running test; a newer one ends it.
static TEST_GEN: AtomicU64 = AtomicU64::new(0);
/// A forgotten test does not keep the microphone open.
const TEST_LIMIT: Duration = Duration::from_secs(120);

/// Close the microphone test, if one runs (a dictation starts, settings closed).
pub fn stop_test() {
    TEST_GEN.fetch_add(1, Ordering::SeqCst);
    let old = TEST.lock().take();
    if let Some(rec) = old {
        std::thread::spawn(move || drop(rec));
    }
}

pub(super) fn settings_visible(app: &AppHandle) -> bool {
    app.get_webview_window(events::SETTINGS).is_some_and(|w| w.is_visible().unwrap_or(false))
}

fn start_test(app: &AppHandle) -> Result<(), String> {
    stop_test();
    let gen = TEST_GEN.load(Ordering::SeqCst);
    let mic = crate::settings::get(app).dictation.mic;
    let emit = app.clone();
    let mut meter = LevelMeter::default();
    let rec = Recording::start(
        &mic,
        move |s| {
            if let Some(level) = meter.push(s) {
                events::dictation_level(&emit, &DictationLevel { session: 0, level });
            }
        },
        |_| stop_test(),
    )
    .map_err(super::session::error_text)?;
    {
        // Checked under the lock: `stop_test` counts up first and takes the recording after.
        let mut slot = TEST.lock();
        if TEST_GEN.load(Ordering::SeqCst) != gen {
            return Ok(()); // stopped while the device was opening
        }
        *slot = Some(rec);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let end = Instant::now() + TEST_LIMIT;
        while TEST_GEN.load(Ordering::SeqCst) == gen {
            if Instant::now() >= end || !settings_visible(&app) {
                stop_test();
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    Ok(())
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Input devices, the system default first.
#[tauri::command]
pub async fn dictation_mics() -> Result<Vec<MicInfo>, String> {
    // Its own thread with a limit: enumeration also goes through the drivers.
    super::blocking(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(list()));
        rx.recv_timeout(OPEN_LIMIT).unwrap_or_else(|_| Err("failed: the audio system does not answer".into()))
    })
    .await
}

/// Level meter in settings (`dictation:level`, session 0). Ends by itself with the settings window.
#[tauri::command]
pub async fn dictation_mic_test(app: AppHandle, on: bool) -> Result<(), String> {
    super::blocking(move || {
        if on {
            start_test(&app)
        } else {
            stop_test();
            Ok(())
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixed<T: Sample>(channels: usize, samples: &[T]) -> Vec<f32>
    where
        f32: FromSample<T>,
    {
        let ring = Ring::new(1024);
        Mixer::new(channels).mix(samples, &ring);
        let mut out = Vec::new();
        ring.pop_into(&mut out);
        out
    }

    #[test]
    fn every_format_becomes_the_same_float() {
        let near = |a: Vec<f32>, b: f32| assert!((a[0] - b).abs() < 0.01, "{a:?} ≠ {b}");
        near(mixed(1, &[0.5f32]), 0.5);
        near(mixed(1, &[16_384i16]), 0.5);
        near(mixed(1, &[1i32 << 30]), 0.5);
        near(mixed(1, &[192u8]), 0.5);
        near(mixed(1, &[64u8]), -0.5);
        near(mixed(1, &[cpal::I24::new(1 << 22).unwrap()]), 0.5);
        assert_eq!(mixed(1, &[f32::NAN]), [0.0]);
    }

    #[test]
    fn dead_channels_do_not_make_the_voice_quieter() {
        let mut frames = vec![0f32; 8 * 4];
        frames.iter_mut().step_by(8).for_each(|s| *s = 0.4);
        assert_eq!(mixed(8, &frames), [0.4; 4]);
        assert_eq!(mixed(2, &[0.2f32, 0.4, 0.2, 0.4]).len(), 2);
        assert!((mixed(2, &[0.2f32, 0.4])[0] - 0.3).abs() < 1e-6, "two live channels are averaged");
        assert_eq!(mixed(2, &[0f32; 6]), [0.0; 3]);
    }

    #[test]
    fn open_errors_are_told_apart_in_both_spellings() {
        assert_eq!(classify("Отказано в доступе. (0x80070005)"), OpenError::Denied);
        assert_eq!(classify("Access is denied. (os error -2147024891)"), OpenError::Denied);
        assert_eq!(classify("(0x8889000A)"), OpenError::InUse);
        assert_eq!(classify("(os error -2004287478)"), OpenError::InUse);
        assert_eq!(classify("something else (0x88890008)"), OpenError::Other);
    }

    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            stop: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            started: Instant::now(),
            last_data: AtomicU64::new(0),
            worker: OnceLock::new(),
            samples: Mutex::new(Vec::new()),
        })
    }

    /// The worker half without a device: everything stored before the close arrives, and `Lost`
    /// comes after the last sample.
    #[test]
    fn the_worker_delivers_all_samples_and_then_the_loss() {
        let s = shared();
        let ring = Arc::new(Ring::new(48_000));
        ring.push((0..4_800).map(|_| 0.1));
        s.lost.store(true, Ordering::Release);
        s.closed.store(true, Ordering::Release);
        let log = std::cell::RefCell::new(Vec::new());
        worker_thread(&s, &Opened { ring, rate: 48_000 }, |b| log.borrow_mut().push(b.len()), |_| log.borrow_mut().push(0));
        assert_eq!(*log.borrow(), [1_600, 0]);
        assert_eq!(s.samples.lock().len(), 1_600);
    }

    #[test]
    fn a_stuck_stream_thread_does_not_hold_the_stop() {
        let s = shared();
        s.samples.lock().extend([0.5; 10]);
        let stuck = std::thread::spawn(|| std::thread::sleep(Duration::from_secs(5)));
        let rec = Recording { shared: s, capture: Some(stuck), worker: None };
        let t = Instant::now();
        assert_eq!(rec.stop().len(), 10);
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    /// Enumeration only: opens no stream, records nothing.
    #[test]
    fn devices_have_unique_ids_and_one_default_at_most() {
        let Ok(all) = list() else { return };
        let ids: std::collections::HashSet<_> = all.iter().map(|m| &m.id).collect();
        assert_eq!(ids.len(), all.len());
        assert!(all.iter().filter(|m| m.is_default).count() <= 1);
        assert!(all.iter().all(|m| !m.name.is_empty()));
    }
}
