//! TinyASR behind the messages of the recognition process (`wire`), without the process: safe
//! Rust that cannot take the app down, and no pipes between a word and the screen.

use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use parking_lot::Mutex;

use super::host::Out;
use super::tiny::{Live, Tiny};
use super::wire::{FromWorker, LoadSpec, Placement, ToWorker};
use crate::i18n_native;
use crate::model::Language;

/// More threads do not make these small models faster (docs/dictation.md §4.2).
const THREADS: usize = 4;

/// Languages of the last dictations, the newest first.
static LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());

enum Stream<'m> {
    Live(Box<Live<'m>>, (String, String)),
    Whole(Vec<f32>),
}

/// Serves one loaded model until `Quit`. `wanted`: somebody still waits for this stream.
pub fn serve(spec: &LoadSpec, inbox: &Receiver<Out>, send: &dyn Fn(FromWorker), wanted: &dyn Fn(u32) -> bool) -> Result<(), String> {
    let threads = match spec.threads {
        0 => std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, THREADS)),
        n => (n as usize).min(64),
    };
    let tiny = Tiny::load(&spec.dir, threads, &spec.vocabulary)?;
    send(FromWorker::Loaded(Placement { gpu: false, gpu_name: None, gpu_fallback: false }));
    let mut streams: HashMap<u32, Stream> = HashMap::new();
    while let Ok(m) = inbox.recv() {
        match m {
            Out::Quit => break,
            Out::Msg(ToWorker::Open { id, live: true }) => {
                let live = Live::new(&tiny, &spec.language, &likely())?;
                streams.insert(id, Stream::Live(Box::new(live), Default::default()));
            }
            Out::Msg(ToWorker::Open { id, live: false }) => drop(streams.insert(id, Stream::Whole(Vec::new()))),
            Out::Msg(ToWorker::Drop { id }) => drop(streams.remove(&id)),
            Out::Msg(ToWorker::Load(_)) => {}
            Out::Audio(id, samples) if wanted(id) => match streams.get_mut(&id) {
                Some(Stream::Live(live, sent)) => {
                    live.push(&samples)?;
                    let now = live.text();
                    if now != *sent {
                        *sent = now;
                        send(FromWorker::Update { id, committed: sent.0.clone(), tentative: sent.1.clone() });
                    }
                }
                Some(Stream::Whole(audio)) => audio.extend(samples),
                None => {}
            },
            Out::Audio(..) => {}
            Out::Msg(ToWorker::Finish { id }) => {
                let Some(stream) = streams.remove(&id) else { continue };
                let started = Instant::now();
                let (text, lang) = match stream {
                    Stream::Live(live, _) => live.finish()?,
                    Stream::Whole(audio) => tiny.transcribe(&audio, &spec.language, &likely(), &|| !wanted(id))?,
                };
                if !text.is_empty() {
                    let mut last = LAST.lock();
                    last.retain(|l| *l != lang);
                    last.insert(0, lang);
                }
                send(FromWorker::Done { id, text, ms: started.elapsed().as_millis() as i64, error: None });
            }
        }
    }
    Ok(())
}

/// What the user probably speaks: the last dictations, then the keyboard, then Windows.
pub fn likely() -> Vec<String> {
    let mut all = LAST.lock().clone();
    all.extend(keyboards());
    all.push(match i18n_native::resolve(Language::System) {
        i18n_native::Lang::Ru => "ru".to_string(),
        i18n_native::Lang::En => "en".to_string(),
    });
    all
}

#[cfg(target_os = "macos")]
use crate::mac::locale::keyboards;

/// Languages of the keyboard layouts, the one in use first.
#[cfg(windows)]
fn keyboards() -> Vec<String> {
    use windows::Win32::Globalization::LCIDToLocaleName;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut layouts = [HKL::default(); 32];
    // SAFETY: plain queries; the list is written into the array of the length the slice carries.
    let (current, n) = unsafe {
        (GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)), GetKeyboardLayoutList(Some(&mut layouts)))
    };
    let known = &layouts[..usize::try_from(n).unwrap_or(0).min(layouts.len())];
    std::iter::once(&current)
        .chain(known)
        .filter_map(|l| {
            // The low word of a layout handle is its language.
            let mut name = [0u16; 85];
            // SAFETY: the buffer is a valid slice of LOCALE_NAME_MAX_LENGTH.
            let n = unsafe { LCIDToLocaleName(l.0 as usize as u32 & 0xffff, Some(&mut name), 0) };
            let name = String::from_utf16_lossy(&name[..usize::try_from(n).ok()?.checked_sub(1)?]);
            Some(name.split('-').next()?.to_string())
        })
        .collect()
}
