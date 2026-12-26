//! One recording from the first picture to the finished file, on the thread that calls [`record`].

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};

use super::capture::{Capture, Device, Source};
use super::encode::Encoder;
use super::sound::{self, Input, Packet};
use super::{now, Com};
use crate::logx;
use crate::model::RecordPhase;
use crate::record::mix::Mixer;
use crate::record::timeline::{slot_time, Pacer, Timeline, SECOND};
use crate::record::{Control, Film, Still};

/// The sound is written this late: its packets come some time after their moment.
const LAG: i64 = SECOND * 3 / 10;
/// …and in pieces of this length.
const PIECE: i64 = SECOND / 10;
const STEP: Duration = Duration::from_millis(4);
const FIRST_PICTURE: Duration = Duration::from_secs(3);
/// Stop by ourselves while there is still room for the end of the file.
const SPARE_BYTES: u64 = 300 << 20;
/// An encoder of the video card that fails within its first second is replaced.
const TRIAL: u64 = 60;
/// Long side of the picture on the card in the corner, px.
const STILL: u32 = 640;

pub struct Plan {
    pub source: Source,
    /// Taken when the window does not let itself be recorded.
    pub instead: Option<Source>,
    pub path: PathBuf,
    pub mic: Option<String>,
    pub sound: bool,
    /// Use the encoder of the video card when there is one.
    pub card: bool,
    pub countdown: Duration,
}

/// The screen stays on while this lives.
struct Awake;

impl Awake {
    fn new() -> Awake {
        // SAFETY: a call without conditions; for this thread only.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
        Awake
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

struct Sound {
    rx: Receiver<Packet>,
    stop: Arc<AtomicBool>,
    mic: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Sound {
    fn start(plan: &Plan) -> Option<Sound> {
        let (tx, rx) = channel();
        let (stop, mic) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let inputs = [plan.sound.then_some((Input::System, Arc::default())), plan.mic.clone().map(|id| (Input::Mic(id), mic.clone()))];
        let threads: Vec<_> = inputs.into_iter().flatten().filter_map(|(input, heard)| sound::listen(input, tx.clone(), stop.clone(), heard).ok()).collect();
        (!threads.is_empty()).then_some(Sound { rx, stop, mic, threads })
    }

    fn end(&mut self) {
        self.stop.store(true, Ordering::Release);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.end();
    }
}

fn text(what: &str, e: windows::core::Error) -> String {
    format!("{what}: {:#010x}", e.code().0)
}

/// `Ok(None)` — stopped during the countdown: nothing was recorded.
pub fn record(plan: &Plan, ctl: &Control) -> Result<Option<Film>, String> {
    let _com = Com::start();
    let _awake = Awake::new();
    let starts = Instant::now() + plan.countdown;
    ctl.count(plan.countdown);
    let d = Device::open().map_err(|e| text("video card", e))?;
    let (tx, wake) = sync_channel(1);
    let opened = Capture::open(&d, plan.source, tx.clone());
    let mut capture = match (opened, plan.instead) {
        (Ok(c), _) => c,
        (Err(e), Some(instead)) => {
            logx::warn("record", &text("the window is recorded as a part of the screen", e));
            Capture::open(&d, instead, tx).map_err(|e| text("capture", e))?
        }
        (Err(e), None) => return Err(text("capture", e)),
    };
    if !capture.first(&d, &wake, FIRST_PICTURE) {
        return Err("no picture".into());
    }
    let mut size = size_of(&capture);
    let mut encoder = open(&d, plan, size, plan.card)?;
    let mut sound = Sound::start(plan);
    while Instant::now() < starts {
        if ctl.stopped() {
            return Ok(None);
        }
        ctl.count(starts.saturating_duration_since(Instant::now()));
        let _ = wake.recv_timeout(STEP);
        while let Some((frame, _)) = capture.next() {
            let resized = capture.keep(&d, &frame).map_err(|e| text("picture", e))?;
            encoder.changed(resized);
        }
    }
    if ctl.stopped() {
        return Ok(None);
    }
    if size_of(&capture) != size {
        // The window got another size meanwhile: the film has the one it starts with.
        size = size_of(&capture);
        let card = encoder.on_card();
        drop(encoder);
        encoder = open(&d, plan, size, card)?;
    }
    let still = capture.read(&d, still).map_err(|e| text("picture", e))?;

    let mut tape = Tape::new();
    ctl.set(RecordPhase::Recording, 0);
    let mut checked = Instant::now();
    let mut trouble = None;
    while !ctl.stopped() && !capture.closed() {
        let _ = wake.recv_timeout(STEP);
        tape.follow(ctl);
        if let Err(e) = tape.step(&d, &mut capture, &mut encoder, sound.as_ref()) {
            if !encoder.on_card() || tape.pacer.next() > TRIAL {
                trouble = Some(text("writing", e));
                break;
            }
            logx::warn("record", &text("the video card's encoder is not used", e));
            drop(encoder);
            encoder = open(&d, plan, size, false)?;
            tape = Tape::new();
            ctl.set(RecordPhase::Recording, 0);
        }
        if let Some(s) = &sound {
            ctl.heard(s.mic.load(Ordering::Acquire));
        }
        if checked.elapsed() > Duration::from_secs(5) {
            checked = Instant::now();
            if free_space(plan).is_some_and(|b| b < SPARE_BYTES) {
                logx::warn("record", "stopped: the disk is almost full");
                break;
            }
        }
    }
    let end = tape.time.elapsed(now()).max(slot_time(1));
    ctl.set(RecordPhase::Saving, end / (SECOND / 1000));
    if trouble.is_none() {
        trouble = tape.end(&d, &mut capture, &mut encoder, sound.as_mut(), end).err().map(|e| text("the end", e));
    }
    let (frames, film) = (tape.pacer.next(), encoder.film);
    // What was written before a failure is worth keeping, if the file can still be closed.
    encoder.finish().map_err(|e| text("closing the file", e))?;
    if let Some(t) = trouble {
        logx::warn("record", &format!("broke off after {frames} pictures: {t}"));
    }
    Ok(Some(Film { path: plan.path.clone(), duration_ms: slot_time(frames) / (SECOND / 1000), width: film.0, height: film.1, still }))
}

fn size_of(c: &Capture) -> (u32, u32) {
    c.picture.as_ref().map_or((0, 0), |p| (p.w, p.h))
}

/// The encoder of the video card, else the one of Windows. A file that was just let go may still
/// be held for a moment.
fn open(d: &Device, plan: &Plan, size: (u32, u32), card: bool) -> Result<Encoder, String> {
    let sound = plan.sound || plan.mic.is_some();
    if card {
        match Encoder::open(d, &plan.path, size, sound, true) {
            Ok(e) => return Ok(e),
            Err(e) => logx::warn("record", &text("the video card's encoder", e)),
        }
    }
    let mut tries = 0;
    loop {
        match Encoder::open(d, &plan.path, size, sound, false) {
            Ok(e) => return Ok(e),
            Err(e) if tries == 5 => return Err(text("encoder", e)),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
        tries += 1;
    }
}

fn free_space(plan: &Plan) -> Option<u64> {
    let mut free = 0;
    // SAFETY: the string and the out pointer live through the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(plan.path.parent()?), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

fn still(bytes: &[u8], stride: usize, w: u32, h: u32) -> Still {
    let k = (f64::from(STILL) / f64::from(w.max(h))).min(1.0);
    let size = |v: u32| ((f64::from(v) * k).round() as u32).max(1);
    let (sw, sh) = (size(w), size(h));
    let mut rgba = Vec::with_capacity((sw * sh * 4) as usize);
    // The mean of up to 4 × 4 points: enough for a small picture, and no whole screen is copied.
    let span = |i: u32, n: u32, len: u32| {
        let (a, b) = (u64::from(i) * u64::from(len) / u64::from(n), u64::from(i + 1) * u64::from(len) / u64::from(n));
        let (a, b) = (a as usize, (b as usize).max(a as usize + 1));
        (a..b).step_by(((b - a) / 4).max(1))
    };
    for y in 0..sh {
        for x in 0..sw {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for row in span(y, sh, h) {
                for col in span(x, sw, w) {
                    let p = &bytes[row * stride + col * 4..][..3];
                    sum.iter_mut().zip([p[2], p[1], p[0]]).for_each(|(s, v)| *s += u32::from(v));
                    n += 1;
                }
            }
            rgba.extend(sum.map(|s| (s / n) as u8));
            rgba.push(255);
        }
    }
    Still { width: sw, height: sh, rgba }
}

/// Where the film is.
struct Tape {
    time: Timeline,
    pacer: Pacer,
    mixer: Mixer,
    sound_until: i64,
}

impl Tape {
    fn new() -> Tape {
        Tape { time: Timeline::new(now()), pacer: Pacer::default(), mixer: Mixer::default(), sound_until: 0 }
    }

    /// The pause button.
    fn follow(&mut self, ctl: &Control) {
        let (want, t) = (ctl.wants_pause(), now());
        if want == self.time.paused() {
            return;
        }
        if want {
            self.time.pause(t);
        } else {
            self.time.resume(t);
        }
        ctl.set(if want { RecordPhase::Paused } else { RecordPhase::Recording }, self.time.elapsed(t) / (SECOND / 1000));
    }

    fn step(&mut self, d: &Device, capture: &mut Capture, encoder: &mut Encoder, sound: Option<&Sound>) -> windows::core::Result<()> {
        // At most what the system holds ready: an encoder that is too slow must not keep us here.
        for _ in 0..3 {
            let Some((frame, at)) = capture.next() else { break };
            let media = self.time.media(at);
            for slot in media.map_or(0..0, |m| self.pacer.before(m)) {
                encoder.picture(d, capture, slot)?;
            }
            // A picture of the pause is kept too: it stands when the film goes on.
            let resized = capture.keep(d, &frame)?;
            encoder.changed(resized);
            if let Some(slot) = media.and_then(|m| self.pacer.take(m)) {
                encoder.picture(d, capture, slot)?;
            }
        }
        let t = now();
        for slot in self.time.media(t).map_or(0..0, |m| self.pacer.idle(m)) {
            encoder.picture(d, capture, slot)?;
        }
        if let Some(s) = sound {
            self.collect(s);
            let until = self.time.elapsed(t) - LAG;
            if until - self.sound_until >= PIECE {
                self.write_sound(encoder, until)?;
            }
        }
        Ok(())
    }

    fn collect(&mut self, s: &Sound) {
        for p in s.rx.try_iter() {
            if let Some(m) = self.time.media(p.at) {
                self.mixer.push(p.source, m, &p.data);
            }
        }
    }

    fn write_sound(&mut self, encoder: &mut Encoder, until: i64) -> windows::core::Result<()> {
        self.sound_until = until;
        match self.mixer.take(until) {
            Some((at, pcm)) => encoder.sound(at, &pcm),
            None => Ok(()),
        }
    }

    fn end(&mut self, d: &Device, capture: &mut Capture, encoder: &mut Encoder, sound: Option<&mut Sound>, media: i64) -> windows::core::Result<()> {
        for slot in self.pacer.finish(media) {
            encoder.picture(d, capture, slot)?;
        }
        if let Some(s) = sound {
            // The last packets are still on their way; what belongs after the end is not taken.
            std::thread::sleep(Duration::from_millis(60));
            s.end();
            self.collect(s);
            self.write_sound(encoder, slot_time(self.pacer.next()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::MediaFoundation::*;

    struct Read {
        size: (u32, u32),
        /// Moments of the pictures, 100 ns units.
        pictures: Vec<i64>,
        sound_ms: i64,
    }

    fn read(path: &std::path::Path) -> Read {
        let _com = Com::start();
        // SAFETY: COM calls on objects made here; every pointer lives through its call.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).unwrap();
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(path), None).unwrap();
            let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let audio = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
            let size = r.GetNativeMediaType(video, 0).unwrap().GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
            let all = |stream: u32| {
                let mut out = Vec::new();
                loop {
                    let (mut flags, mut at, mut sample) = (0, 0, None);
                    r.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).unwrap();
                    if let Some(s) = sample {
                        out.push((at, s.GetSampleDuration().unwrap_or(0)));
                    }
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return out;
                    }
                }
            };
            let mut pictures: Vec<i64> = all(video).into_iter().map(|p| p.0).collect();
            pictures.sort_unstable();
            let sound_ms = all(audio).last().map_or(0, |(at, long)| (at + long) / 10_000);
            Read { size: ((size >> 32) as u32, size as u32), pictures, sound_ms }
        }
    }

    fn film(name: &str, card: bool, part: (u32, u32, u32, u32), run: impl FnOnce(&Control) + Send) -> (Film, Read) {
        let path = std::env::temp_dir().join(format!("liqlip-test-{}-{name}.mp4", std::process::id()));
        let plan = Plan {
            source: Source::Monitor { at: (0, 0), part },
            instead: None,
            path: path.clone(),
            mic: None,
            sound: true,
            card,
            countdown: Duration::from_millis(300),
        };
        let ctl = Control::new(false, true, |_| {});
        let film = std::thread::scope(|s| {
            s.spawn(|| {
                while ctl.state().phase != RecordPhase::Recording && !ctl.over.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                run(&ctl);
                ctl.stop.store(true, Ordering::Release);
            });
            let film = record(&plan, &ctl);
            ctl.over.store(true, Ordering::Release);
            film
        });
        let film = film.expect("a film").expect("not called off");
        let read = read(&path);
        let _ = std::fs::remove_file(&path);
        println!("{name}: {:?}, {} pictures, {} ms, sound {} ms", read.size, read.pictures.len(), film.duration_ms, read.sound_ms);
        (film, read)
    }

    /// 60 places a second, one picture on each, and a sound of the same length.
    fn whole(film: &Film, read: &Read) {
        assert_eq!(read.pictures.len() as i64, (film.duration_ms as f64 * 0.06).round() as i64);
        for w in read.pictures.windows(2) {
            assert!((w[1] - w[0] - SECOND / 60).abs() < 5_000, "{w:?}");
        }
        assert!((read.sound_ms - film.duration_ms).abs() < 100, "sound {} of {} ms", read.sound_ms, film.duration_ms);
    }

    /// The real thing on the screen of this computer, without its video card's encoder.
    #[test]
    fn an_area_is_recorded_with_a_pause() {
        let (film, read) = film("area", false, (10, 10, 640, 360), |ctl| {
            std::thread::sleep(Duration::from_millis(1000));
            ctl.pause.store(true, Ordering::Release);
            std::thread::sleep(Duration::from_millis(700));
            ctl.pause.store(false, Ordering::Release);
            std::thread::sleep(Duration::from_millis(1000));
        });
        assert_eq!((read.size, (film.width, film.height)), ((640, 360), (640, 360)));
        assert!((1900..2500).contains(&film.duration_ms), "{}", film.duration_ms);
        assert_eq!((film.still.width, film.still.height, film.still.rgba.len()), (640, 360, 640 * 360 * 4));
        whole(&film, &read);
    }

    /// The whole screen the way the app does it: the video card's encoder if there is one.
    #[test]
    fn the_screen_is_recorded_as_the_app_does_it() {
        let (film, read) = film("screen", true, (0, 0, u32::MAX, u32::MAX), |_| std::thread::sleep(Duration::from_millis(1500)));
        assert!((1400..2000).contains(&film.duration_ms), "{}", film.duration_ms);
        assert_eq!(read.size, (film.width, film.height));
        whole(&film, &read);
    }
}
