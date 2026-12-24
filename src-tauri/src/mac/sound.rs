//! Short sounds from memory.

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_app_kit::NSSound;
use objc2_foundation::NSData;
use std::cell::RefCell;

thread_local! {
    /// Sounds that still play: a released one falls silent.
    static PLAYING: RefCell<Vec<Retained<NSSound>>> = const { RefCell::new(Vec::new()) };
}

/// Play a WAV file image without waiting.
pub fn play(wav: &'static [u8]) {
    super::post(|_| {
        let Some(sound) = NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(wav)) else { return };
        if !sound.play() {
            crate::logx::warn("sound", "refused (no audio device?)");
        }
        PLAYING.with(|p| {
            let mut p = p.borrow_mut();
            p.retain(|s| s.isPlaying());
            p.push(sound);
        });
    });
}
