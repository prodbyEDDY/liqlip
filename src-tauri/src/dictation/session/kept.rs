//! The recording of a dictation that ended without its text: Escape pressed by mistake, a model
//! that failed. One, the latest, in memory only; it goes after [`KEEP`], with the next inserted
//! text, or when dictation is switched off.

use super::audio::OUT_RATE;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

const KEEP: Duration = Duration::from_secs(10 * 60);
/// Shorter ones are quicker to say again than to bring back, and are often accidental.
const MIN_MS: u64 = 2_000;

static KEPT: Mutex<Option<Arc<Vec<f32>>>> = Mutex::new(None);
/// Counts recordings: the timer of an old one must not drop its successor.
static GEN: AtomicU64 = AtomicU64::new(0);

fn ms(samples: &[f32]) -> u64 {
    samples.len() as u64 * 1000 / u64::from(OUT_RATE)
}

/// `false`: too short to keep; what was kept before stays.
pub fn keep(samples: Arc<Vec<f32>>) -> bool {
    if ms(&samples) < MIN_MS {
        return false;
    }
    let gen = {
        let mut kept = KEPT.lock();
        *kept = Some(samples);
        GEN.fetch_add(1, Ordering::SeqCst) + 1
    };
    let timer = std::thread::Builder::new().name("liqlip-dict-kept".into()).spawn(move || {
        std::thread::sleep(KEEP);
        expire(gen);
    });
    if timer.is_err() {
        clear(); // never longer than promised
        return false;
    }
    true
}

fn expire(gen: u64) {
    let mut kept = KEPT.lock();
    if GEN.load(Ordering::SeqCst) == gen {
        *kept = None;
    }
}

pub fn length_ms() -> Option<u64> {
    KEPT.lock().as_ref().map(|s| ms(s))
}

pub fn take() -> Option<Arc<Vec<f32>>> {
    KEPT.lock().take()
}

pub fn clear() {
    *KEPT.lock() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test: the store is shared.
    #[test]
    fn the_latest_long_recording_until_its_time_is_up() {
        let sound = |ms: usize| Arc::new(vec![0.1; ms * OUT_RATE as usize / 1000]);
        assert!(!keep(sound(1_900)));
        assert_eq!(length_ms(), None);
        assert!(keep(sound(3_000)));
        let first = GEN.load(Ordering::SeqCst);
        assert!(!keep(sound(500)), "an accidental press");
        assert_eq!(length_ms(), Some(3_000));
        assert!(keep(sound(5_000)));
        expire(first);
        assert_eq!(length_ms(), Some(5_000), "the timer of the first one");
        assert_eq!(take().map(|s| ms(&s)), Some(5_000));
        assert_eq!(length_ms(), None);
        assert!(keep(sound(2_000)));
        expire(GEN.load(Ordering::SeqCst));
        assert_eq!(length_ms(), None);
    }
}
