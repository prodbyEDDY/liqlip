//! The macOS half of `dictation/mute.rs`: the mute switch of the default output, by device UID.
//! A device without one (many HDMI screens) is left alone.

use crate::dictation::mute::Outputs;
use objc2_core_audio::{
    kAudioDevicePropertyDeviceUID, kAudioDevicePropertyMute, kAudioDevicePropertyScopeOutput, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioHardwarePropertyDevices, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
};
use objc2_core_foundation::{CFRetained, CFString};
use std::ptr::{null, NonNull};

pub struct Devices;

pub fn with_outputs(f: impl FnOnce(&Devices)) {
    f(&Devices);
}

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: kAudioObjectPropertyElementMain }
}

/// Read into `out`; `false` unless exactly that many bytes came.
fn get<T>(id: AudioObjectID, mut a: AudioObjectPropertyAddress, out: &mut [T]) -> bool {
    let want = std::mem::size_of_val(out) as u32;
    let mut size = want;
    let Some(data) = NonNull::new(out.as_mut_ptr()) else { return false };
    // SAFETY: the address and the buffer of `size` bytes outlive the call.
    unsafe { AudioObjectGetPropertyData(id, NonNull::from(&mut a), 0, null(), NonNull::from(&mut size), data.cast()) == 0 && size == want }
}

fn uid(id: AudioObjectID) -> Option<String> {
    let mut raw: [*mut CFString; 1] = [std::ptr::null_mut()];
    if !get(id, address(kAudioDevicePropertyDeviceUID, kAudioObjectPropertyScopeGlobal), &mut raw) {
        return None;
    }
    // SAFETY: "The caller is responsible for releasing the returned CFObject" (AudioHardware.h).
    NonNull::new(raw[0]).map(|p| unsafe { CFRetained::from_raw(p) }.to_string())
}

fn devices() -> Vec<AudioObjectID> {
    let mut a = address(kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal);
    let system = kAudioObjectSystemObject as AudioObjectID;
    let mut size = 0u32;
    // SAFETY: the address and the size outlive the call.
    if unsafe { AudioObjectGetPropertyDataSize(system, NonNull::from(&mut a), 0, null(), NonNull::from(&mut size)) } != 0 {
        return Vec::new();
    }
    let mut ids = vec![0; size as usize / std::mem::size_of::<AudioObjectID>()];
    if get(system, a, &mut ids) { ids } else { Vec::new() }
}

impl Outputs for Devices {
    fn audible(&self) -> Vec<String> {
        let (mut id, mut mute) = ([0 as AudioObjectID], [0u32]);
        if !get(kAudioObjectSystemObject as AudioObjectID, address(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal), &mut id)
            || !get(id[0], address(kAudioDevicePropertyMute, kAudioDevicePropertyScopeOutput), &mut mute)
            || mute[0] != 0
        {
            return Vec::new();
        }
        uid(id[0]).into_iter().collect()
    }

    fn set_mute(&self, id: &str, on: bool) -> bool {
        let Some(device) = devices().into_iter().find(|&d| uid(d).as_deref() == Some(id)) else { return false };
        let (mut a, mut value) = (address(kAudioDevicePropertyMute, kAudioDevicePropertyScopeOutput), u32::from(on));
        // SAFETY: the address and the four bytes of the value outlive the call.
        unsafe { AudioObjectSetPropertyData(device, NonNull::from(&mut a), 0, null(), 4, NonNull::from(&mut value).cast()) == 0 }
    }
}
