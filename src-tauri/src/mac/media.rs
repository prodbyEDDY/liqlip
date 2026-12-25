//! Transcribing files (`transcribe/`): sound of the files only macOS can read, no sleep in the
//! middle of one, and what was dropped on the page.
//! https://developer.apple.com/documentation/avfoundation/avassetreader

use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{NSPasteboard, NSPasteboardNameDrag};
use objc2_av_foundation::{AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVMediaTypeAudio, AVURLAsset};
use objc2_avf_audio::{
    AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsBigEndianKey, AVLinearPCMIsFloatKey, AVLinearPCMIsNonInterleaved, AVNumberOfChannelsKey,
    AVSampleRateKey,
};
use objc2_foundation::{ns_string, NSActivityOptions, NSDictionary, NSNumber, NSProcessInfo, NSString, NSURL};

use super::pasteboard::FILE_URL;
use crate::model::TranscriptError;
use crate::transcribe::Blocks;

/// macOS converts the sound itself, to what the models take.
const RATE: u32 = 16_000;
/// `kAudioFormatLinearPCM`.
const LPCM: u32 = u32::from_be_bytes(*b"lpcm");

struct Reader {
    reader: Retained<AVAssetReader>,
    output: Retained<AVAssetReaderTrackOutput>,
    duration_ms: i64,
}

pub fn open(path: &Path) -> Result<Box<dyn Blocks>, TranscriptError> {
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        // SAFETY: AVFoundation may be used from any thread; the settings hold numbers under the
        // keys of AVAudioSettings.h.
        unsafe {
            let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
            // The call without a completion handler waits for the file: this is a worker thread.
            #[allow(deprecated)]
            let track = asset.tracksWithMediaType(AVMediaTypeAudio.ok_or(TranscriptError::Unsupported)?).firstObject();
            let Some(track) = track else {
                // No tracks at all: not a file macOS knows.
                #[allow(deprecated)]
                let none = asset.tracks().is_empty();
                return Err(if none { TranscriptError::Unsupported } else { TranscriptError::NoAudio });
            };
            let settings = settings().ok_or(TranscriptError::Unsupported)?;
            let reader = AVAssetReader::assetReaderWithAsset_error(&asset).map_err(|e| failed("open", e.code()))?;
            let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(&track, Some(&settings));
            if !reader.canAddOutput(&output) {
                return Err(failed("no decoder", 0));
            }
            reader.addOutput(&output);
            if !reader.startReading() {
                return Err(failed("no decoder", reader.error().map_or(0, |e| e.code())));
            }
            #[allow(deprecated)]
            let seconds = asset.duration().seconds();
            let duration_ms = if seconds.is_finite() { (seconds * 1000.0) as i64 } else { 0 };
            Ok(Box::new(Reader { reader, output, duration_ms }) as Box<dyn Blocks>)
        }
    })
}

/// 16 kHz mono floats.
unsafe fn settings() -> Option<Retained<NSDictionary<NSString, AnyObject>>> {
    let (no, yes) = (NSNumber::new_bool(false), NSNumber::new_bool(true));
    // SAFETY: constants of the framework.
    let keys = unsafe {
        [
            AVFormatIDKey?,
            AVSampleRateKey?,
            AVNumberOfChannelsKey?,
            AVLinearPCMBitDepthKey?,
            AVLinearPCMIsFloatKey?,
            AVLinearPCMIsBigEndianKey?,
            AVLinearPCMIsNonInterleaved?,
        ]
    };
    let values: [&AnyObject; 7] =
        [&NSNumber::new_u32(LPCM), &NSNumber::new_f64(RATE.into()), &NSNumber::new_i32(1), &NSNumber::new_i32(32), &yes, &no, &no];
    Some(NSDictionary::from_slices(&keys, &values))
}

fn failed(what: &str, code: isize) -> TranscriptError {
    crate::logx::warn("transcribe", &format!("AVFoundation, {what}: {code}"));
    TranscriptError::Unsupported
}

impl Blocks for Reader {
    fn next(&mut self, mono: &mut Vec<f32>) -> Result<Option<u32>, String> {
        autoreleasepool(|_| loop {
            // SAFETY: the reader has started and stays on this thread.
            let Some(sample) = (unsafe { self.output.copyNextSampleBuffer() }) else {
                // SAFETY: as above.
                let (status, error) = unsafe { (self.reader.status(), self.reader.error()) };
                return if status == AVAssetReaderStatus::Failed { Err(format!("AVFoundation: {}", error.map_or(0, |e| e.code()))) } else { Ok(None) };
            };
            // SAFETY: the bytes are copied into a buffer of the length the block names.
            let bytes = unsafe {
                let Some(block) = sample.data_buffer() else { continue };
                let mut bytes = vec![0u8; block.data_length()];
                if bytes.is_empty() {
                    continue;
                }
                let status = block.copy_data_bytes(0, bytes.len(), NonNull::from(&mut bytes[..]).cast());
                if status != 0 {
                    return Err(format!("CMBlockBufferCopyDataBytes: {status}"));
                }
                bytes
            };
            mono.extend(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
            return Ok(Some(RATE));
        })
    }

    fn duration_ms(&self) -> i64 {
        self.duration_ms
    }
}

/// While it lives, the Mac does not fall asleep (the display may).
pub struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    pub fn new() -> Awake {
        let why = ns_string!("Transcribing a file");
        Awake(NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, why))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the token of `beginActivity`, ended once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
    }
}

/// The files of the drag that has just ended on our page: WKWebView shows a page their contents
/// but not their paths, and the drag pasteboard keeps them until the next drag.
/// https://developer.apple.com/documentation/appkit/nspasteboard/name-swift.struct/drag
pub fn dropped() -> Vec<PathBuf> {
    super::main(|_| {
        // SAFETY: a constant of the framework.
        let items = NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag }).pasteboardItems();
        let kind = NSString::from_str(FILE_URL);
        let path = |url: Retained<NSString>| Some(PathBuf::from(NSURL::URLWithString(&url)?.path()?.to_string()));
        items.map(|all| all.iter().filter_map(|i| path(i.stringForType(&kind)?)).collect()).unwrap_or_default()
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two seconds of 440 Hz (tests/media/README.md), read by macOS alone.
    #[test]
    fn macos_reads_a_file() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
        for name in ["a.m4a", "a.mp3", "a.wav"] {
            let mut reader = open(&dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!((1_900..2_200).contains(&reader.duration_ms()), "{name}: {} ms", reader.duration_ms());
            let mut out = Vec::new();
            while reader.next(&mut out).unwrap().is_some() {}
            assert!((1_900..2_200).contains(&(out.len() / 16)), "{name}: {} ms", out.len() / 16);
            let hz = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() * RATE as usize / out.len();
            assert!((425..455).contains(&hz), "{name}: {hz} Hz");
        }
        assert_eq!(open(&dir.join("mute.mp4")).err(), Some(TranscriptError::NoAudio));
        assert_eq!(open(&dir.join("README.md")).err(), Some(TranscriptError::Unsupported));
    }
}
