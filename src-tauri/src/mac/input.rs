//! The macOS half of `paste/input.rs`: synthetic keys through `CGEventPost`.
//!
//! Windows applies the modifiers that are physically down to injected keys, so they have to be
//! released first and pressed again. Here every event carries its own modifier flags: a chord is
//! exactly the chord whatever the user holds, hence [`held_modifiers`] is empty and no key is
//! masked (a bare Option or Command release opens nothing on a Mac).

use super::keys;
use crate::paste::input::{Key, Typed, EXTRA_INFO_TAG};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Layout;

pub fn foreground_layout(_: isize) -> Layout {
    Layout
}

pub fn held_modifiers() -> Vec<u16> {
    Vec::new()
}

pub fn mask_tap() -> bool {
    true
}

/// Poll (10 ms) until none of `vks` is down; `false` on timeout.
pub fn wait_released(vks: &[u16], timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while vks.iter().any(|&vk| keys::is_down(vk)) {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// The general flag of a modifier and its device bit.
fn flag(vk: u16) -> Option<CGEventFlags> {
    let vk = match vk {
        0x10 => 0xA0,
        0x11 => 0xA2,
        0x12 => 0xA4,
        vk => vk,
    };
    let general = match vk {
        0xA0 | 0xA1 => CGEventFlags::MaskShift,
        0xA2 | 0xA3 => CGEventFlags::MaskControl,
        0xA4 | 0xA5 => CGEventFlags::MaskAlternate,
        0x5B | 0x5C => CGEventFlags::MaskCommand,
        _ => return None,
    };
    Some(general | CGEventFlags::from_bits_retain(keys::device_bit(vk).unwrap_or(0)))
}

/// `V` (and `C`) is the key that types "v" in the user's Latin layout: menus match Cmd+V by character, and
/// in Dvorak that is another key than on a US keyboard. A Cyrillic layout does not matter, macOS
/// reads shortcuts through the Latin one.
fn code_of(vk: u16) -> Option<u16> {
    let typed = match vk {
        crate::paste::input::VK_V => super::locale::key_typing('v'),
        crate::paste::input::VK_C => super::locale::key_typing('c'),
        _ => None,
    };
    typed.or_else(|| keys::from_vk(vk))
}

/// The source of our events. Without a state of its own (`Private`) the modifiers the user holds
/// would leak into what we send.
struct Poster {
    source: Option<CFRetained<CGEventSource>>,
    flags: CGEventFlags,
}

impl Poster {
    fn new() -> Poster {
        Poster { source: CGEventSource::new(CGEventSourceStateID::Private), flags: CGEventFlags::empty() }
    }

    fn post(&self, event: &CGEvent) {
        CGEvent::set_integer_value_field(Some(event), CGEventField::EventSourceUserData, EXTRA_INFO_TAG as i64);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
    }

    fn key(&mut self, k: Key) -> bool {
        let Some(code) = code_of(k.vk) else { return true }; // the mask key: nothing to press
        if let Some(f) = flag(k.vk) {
            self.flags.set(f, !k.up);
        }
        let Some(e) = CGEvent::new_keyboard_event(self.source.as_deref(), code, !k.up) else { return false };
        CGEvent::set_flags(Some(&e), self.flags);
        self.post(&e);
        true
    }

    fn text(&self, units: &[u16], down: bool) -> bool {
        let Some(e) = CGEvent::new_keyboard_event(self.source.as_deref(), 0, down) else { return false };
        // SAFETY: the pointer and the length of a live slice.
        unsafe { CGEvent::keyboard_set_unicode_string(Some(&e), units.len() as _, units.as_ptr()) };
        CGEvent::set_flags(Some(&e), CGEventFlags::empty());
        self.post(&e);
        true
    }
}

/// Longest text one key event carries: apps read no more than 20 units of it.
const EVENT_UNITS: usize = 20;
/// A pause between events of a long text: some apps lose keys that come in one burst.
const EVENT_PAUSE: Duration = Duration::from_millis(2);

/// Send the keys; returns how many went out (0 without the Accessibility permission).
pub fn send(keys: &[Key], _: Layout) -> usize {
    if keys.is_empty() || !super::app::trusted() {
        return 0;
    }
    autoreleasepool(|_| {
        let mut p = Poster::new();
        keys.iter().take_while(|k| p.key(**k)).count()
    })
}

/// Typed text: runs of characters go out as whole events, not one key per character.
pub fn send_typed(events: &[Typed], _: Layout) -> usize {
    if events.is_empty() || !super::app::trusted() {
        return 0;
    }
    autoreleasepool(|_| {
        let mut p = Poster::new();
        let mut sent = 0;
        while sent < events.len() {
            match events[sent] {
                Typed::Key(k) => {
                    if !p.key(k) {
                        return sent;
                    }
                    sent += 1;
                }
                Typed::Unit { .. } => {
                    let (units, taken) = run(&events[sent..]);
                    if !p.text(&units, true) || !p.text(&units, false) {
                        return sent;
                    }
                    sent += taken;
                }
            }
            std::thread::sleep(EVENT_PAUSE);
        }
        sent
    })
}

/// The characters at the start of `events` that fit one key event, and how many events they are
/// (each unit comes as a press and a release). Never ends inside a surrogate pair.
fn run(events: &[Typed]) -> (Vec<u16>, usize) {
    let (mut units, mut taken) = (Vec::new(), 0);
    for e in events {
        let Typed::Unit { unit, up } = *e else { break };
        if !up {
            let high = (0xD800..0xDC00).contains(&unit);
            if units.len() + 1 + usize::from(high) > EVENT_UNITS {
                break;
            }
            units.push(unit);
        }
        taken += 1;
    }
    (units, taken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paste::input::type_batches;

    #[test]
    fn typed_text_goes_out_whole_and_keeps_emoji_together() {
        let text = "Привет, это длинная строка с эмодзи 😀 посередине и концом";
        let mut got = Vec::new();
        for batch in type_batches(text) {
            let mut at = 0;
            while at < batch.len() {
                let (units, taken) = run(&batch[at..]);
                assert!(!units.is_empty() && units.len() <= EVENT_UNITS);
                assert!(String::from_utf16(&units).is_ok(), "a pair was split");
                got.extend(units);
                at += taken;
            }
        }
        assert_eq!(String::from_utf16(&got).unwrap(), text);
    }
}
