//! The press automaton — pure, no Win32 (docs/dictation.md §5.2). `native.rs` feeds it hook events
//! and timer ticks on one thread; it answers "swallow or pass" and queues [`Act`]s.
//!
//! - A key or button trigger is swallowed (press, repeats, release) and fires at once.
//! - A modifier trigger is only watched, never swallowed. It may be the start of an ordinary
//!   shortcut, so it fires after [`HOLD_DELAY_MS`] or on a clean release, whichever is first;
//!   another key drops it, or cancels what it has just started ([`CHORD_WINDOW_MS`]).

use super::grammar::{modifier_bit, Code, Trigger, MENU_BITS, MODIFIERS, VK_ESCAPE, VK_LCONTROL};
use crate::model::TriggerMode;

/// Ctrl+C with the right Ctrl puts the C well within this time.
pub const HOLD_DELAY_MS: u64 = 120;
/// A key this soon after the press still makes it a shortcut; later the user is speaking.
pub const CHORD_WINDOW_MS: u64 = 700;
/// Keyboard repeats come at most 1 s apart, so a later "press" is a new one (its release was lost).
const REPEAT_GAP_MS: u64 = 1100;
/// How often a held trigger is compared with the real key state.
const RECONCILE_MS: u64 = 250;
pub const CAPTURE_TIMEOUT_MS: u64 = 30_000;

/// With AltGr layouts Windows puts a fake left Ctrl before the right Alt, with this scan code.
const FAKE_LCTRL_SCAN: u32 = 0x21D;
const VK_SNAPSHOT: u32 = 0x2C;
/// `VK_PACKET` (injected Unicode text) and "no key": not something the user pressed.
const NOT_A_KEY: [u32; 2] = [0xE7, 0xFF];

/// What a trigger starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
    pub mode: TriggerMode,
    /// The speech is a request about the selected text, not a text.
    pub edit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// `held_ms`: how long the trigger was down (on release).
    Fire { start: Start, pressed: bool, held_ms: u64 },
    Cancel,
    /// Alt / Win will be released with nothing in between: tap the mask key.
    Mask,
    /// The recorder finished (`""` = cancelled).
    Captured(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub vk: u32,
    pub scan: u32,
    pub down: bool,
    /// Liqlip's own `SendInput`.
    pub ours: bool,
}

/// What the timer sees around it.
#[derive(Debug, Clone, Copy)]
pub struct World {
    /// Any mouse button is down (Ctrl+click).
    pub clicking: bool,
    /// False while UAC, the lock screen or another session has the input.
    pub desktop: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Pending,
    /// This press would stop a running dictation: decided on the release.
    Deferred,
    Fired,
}

/// A modifier trigger being held.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    start: Start,
    bits: u8,
    since: u64,
    stage: Stage,
    misses: u8,
}

/// A key / button trigger being held.
#[derive(Debug, Clone, Copy)]
struct Pressed {
    code: Code,
    start: Start,
    held: u8,
    since: u64,
}

#[derive(Debug, Clone, Copy)]
struct Capture {
    until: u64,
    bits: u8,
    last: u32,
}

#[derive(Default)]
pub struct Engine {
    triggers: Vec<(Trigger, Start)>,
    /// A dictation runs: Escape cancels it.
    pub session: bool,
    /// Its microphone is on: a press of a modifier trigger would stop it.
    pub recording: bool,
    /// Another recorder (Liqlip hotkeys) is listening: nothing fires.
    pub muted: bool,
    candidate: Option<Candidate>,
    pressed: Option<Pressed>,
    /// Swallowed presses whose release is swallowed too, with the time of the last event.
    latched: Vec<(Code, u64)>,
    /// The fake left Ctrl of AltGr is down.
    fake_ctrl: bool,
    /// Physically held modifiers that our own paste has lifted for a moment.
    veiled: u8,
    /// Modifiers that our own paste holds down now (the Ctrl of Ctrl+V): letting go of them is
    /// not lifting a key of the user.
    borrowed: u8,
    /// PrtSc often arrives as a release only.
    snapshot_down: bool,
    capture: Option<Capture>,
    acts: Vec<Act>,
}

type IsDown<'a> = &'a dyn Fn(u32) -> bool;

impl Engine {
    pub fn drain(&mut self) -> std::vec::Drain<'_, Act> {
        self.acts.drain(..)
    }

    pub fn set_triggers(&mut self, triggers: Vec<(Trigger, Start)>, now: u64) {
        if triggers != self.triggers {
            self.let_go(now);
            self.triggers = triggers;
        }
    }

    pub fn start_capture(&mut self, now: u64) {
        self.let_go(now);
        self.capture = Some(Capture { until: now + CAPTURE_TIMEOUT_MS, bits: 0, last: 0 });
    }

    pub fn stop_capture(&mut self) {
        self.capture = None;
    }

    /// End whatever is held, telling the session.
    fn let_go(&mut self, now: u64) {
        if let Some(c) = self.candidate.take() {
            if c.stage == Stage::Fired {
                self.fire(c.start, false, now - c.since);
            }
        }
        if let Some(p) = self.pressed.take() {
            self.fire(p.start, false, now - p.since);
        }
    }

    fn fire(&mut self, start: Start, pressed: bool, held_ms: u64) {
        self.acts.push(Act::Fire { start, pressed, held_ms });
    }

    fn held(&self, is_down: IsDown) -> u8 {
        let mut bits = self.veiled;
        for (i, vk) in MODIFIERS.iter().enumerate() {
            if is_down(*vk) && !(*vk == VK_LCONTROL && self.fake_ctrl) {
                bits |= 1 << i;
            }
        }
        bits
    }

    fn find(&self, main: Option<Code>, held: u8) -> Option<Start> {
        if self.muted {
            return None;
        }
        self.triggers.iter().find(|(t, _)| t.main == main && t.mods.matches(held)).map(|(_, s)| *s)
    }

    /// A keyboard event; `is_down` answers for the state BEFORE it. True = swallow.
    pub fn key(&mut self, k: Key, now: u64, is_down: IsDown) -> bool {
        let bit = modifier_bit(k.vk);
        if k.ours {
            match bit {
                Some(b) if k.down => self.borrowed |= if is_down(k.vk) { 0 } else { b },
                Some(b) if self.borrowed & b != 0 => self.borrowed &= !b,
                Some(b) if is_down(k.vk) => self.veiled |= b,
                _ => {}
            }
            return false;
        }
        if k.vk == VK_LCONTROL && k.scan == FAKE_LCTRL_SCAN {
            self.fake_ctrl = k.down;
            return false;
        }
        if NOT_A_KEY.contains(&k.vk) {
            return false;
        }
        match bit {
            Some(b) => {
                self.modifier(k, b, now, is_down);
                false
            }
            None => self.code(Code::Key(k.vk), k.down, now, is_down),
        }
    }

    /// Middle and side buttons. True = swallow.
    pub fn mouse(&mut self, button: u8, down: bool, now: u64, is_down: IsDown) -> bool {
        self.code(Code::Mouse(button), down, now, is_down)
    }

    /// Left / right button or wheel: never swallowed, but Ctrl+click is a shortcut too.
    pub fn mouse_used(&mut self, now: u64) {
        self.spoil(now);
    }

    fn modifier(&mut self, k: Key, bit: u8, now: u64, is_down: IsDown) {
        let before = self.held(is_down);
        if !k.down {
            self.veiled &= !bit;
            self.borrowed &= !bit;
            if let Some(c) = self.capture {
                if c.bits & bit != 0 {
                    self.captured(Trigger::recorded_modifiers(c.bits, c.last).unwrap_or_default());
                }
            } else if self.candidate.is_some_and(|c| c.bits & bit != 0) {
                self.release_candidate(now, true);
            }
            return;
        }
        if before & bit != 0 {
            return; // auto-repeat
        }
        let held = before | bit;
        if let Some(c) = &mut self.capture {
            (c.bits, c.last) = (c.bits | bit, k.vk);
            if bit & MENU_BITS != 0 {
                self.acts.push(Act::Mask);
            }
            return;
        }
        self.spoil(now);
        if self.candidate.is_some() || self.pressed.is_some() {
            return;
        }
        if let Some(start) = self.find(None, held) {
            let stage = if self.recording && start.mode != TriggerMode::Hold { Stage::Deferred } else { Stage::Pending };
            self.candidate = Some(Candidate { start, bits: held, since: now, stage, misses: 0 });
            if held & MENU_BITS != 0 {
                // Now, not on release: the tap has to land before the key goes up.
                self.acts.push(Act::Mask);
            }
        }
    }

    /// The trigger's modifiers went up. `clean`: really seen, not guessed.
    fn release_candidate(&mut self, now: u64, clean: bool) {
        let Some(c) = self.candidate.take() else { return };
        let held_ms = now - c.since;
        match c.stage {
            Stage::Fired => self.fire(c.start, false, held_ms),
            // Too short to say anything in "hold" mode.
            _ if !clean || c.start.mode == TriggerMode::Hold => {}
            _ => {
                self.fire(c.start, true, 0);
                self.fire(c.start, false, held_ms);
            }
        }
    }

    /// Something else was pressed while a modifier trigger is held.
    fn spoil(&mut self, now: u64) {
        let Some(c) = self.candidate else { return };
        if c.stage != Stage::Fired {
            self.candidate = None;
        } else if now - c.since <= CHORD_WINDOW_MS {
            self.candidate = None;
            self.acts.push(Act::Cancel);
        }
    }

    fn code(&mut self, code: Code, down: bool, now: u64, is_down: IsDown) -> bool {
        let latched = self.latched.iter().position(|(c, _)| *c == code);
        if !down {
            let seen = std::mem::take(&mut self.snapshot_down);
            if let Some(i) = latched {
                self.latched.swap_remove(i);
                if self.pressed.is_some_and(|p| p.code == code) {
                    self.let_go_pressed(now);
                }
                return true;
            }
            // PrtSc without a press: treat the release as both.
            if code == Code::Key(VK_SNAPSHOT) && !seen {
                if self.capture.is_some() {
                    self.capture_code(code, self.held(is_down));
                    return true;
                }
                if let Some(start) = self.find(Some(code), self.held(is_down)) {
                    self.fire(start, true, 0);
                    self.fire(start, false, 0);
                    return true;
                }
            }
            return false;
        }
        if let Some(i) = latched {
            let repeat = matches!(code, Code::Key(_)) && now - self.latched[i].1 < REPEAT_GAP_MS;
            if repeat {
                self.latched[i].1 = now;
                return true;
            }
            self.latched.swap_remove(i);
            if self.pressed.is_some_and(|p| p.code == code) {
                self.let_go_pressed(now);
            }
        }
        let held = self.held(is_down);
        if self.capture.is_some() {
            self.capture_code(code, held);
            self.latched.push((code, now));
            return true;
        }
        let own = self.candidate.map_or(0, |c| c.bits) | self.pressed.map_or(0, |p| p.held);
        if code == Code::Key(VK_ESCAPE) && self.session && held & !own == 0 {
            (self.candidate, self.pressed) = (None, None);
            self.acts.push(Act::Cancel);
            if held & MENU_BITS != 0 {
                self.acts.push(Act::Mask);
            }
            self.latched.push((code, now));
            return true;
        }
        self.spoil(now);
        let Some(start) = self.find(Some(code), held) else {
            self.snapshot_down = code == Code::Key(VK_SNAPSHOT);
            return false;
        };
        self.latched.push((code, now));
        // One trigger at a time: a second one is swallowed without effect.
        if self.pressed.is_none() && self.candidate.is_none() {
            self.pressed = Some(Pressed { code, start, held, since: now });
            self.fire(start, true, 0);
        }
        if held & MENU_BITS != 0 {
            self.acts.push(Act::Mask);
        }
        true
    }

    fn let_go_pressed(&mut self, now: u64) {
        if let Some(p) = self.pressed.take() {
            self.fire(p.start, false, now - p.since);
        }
    }

    fn capture_code(&mut self, code: Code, held: u8) {
        let none_held = self.capture.is_some_and(|c| c.bits == 0) && held == 0;
        if code == Code::Key(VK_ESCAPE) && none_held {
            self.captured(String::new());
        } else if let Some(s) = Trigger::recorded(code, held) {
            self.captured(s);
            if held & MENU_BITS != 0 {
                self.acts.push(Act::Mask);
            }
        } else if let Some(c) = &mut self.capture {
            c.bits = 0; // not a trigger: its modifiers are not one either
        }
    }

    fn captured(&mut self, input: String) {
        self.capture = None;
        self.acts.push(Act::Captured(input));
    }

    /// When [`Engine::tick`] is due; `None` = nothing to wait for (no timer runs).
    pub fn next_tick(&self, now: u64) -> Option<u64> {
        let candidate = self.candidate.map(|c| match c.stage {
            Stage::Pending => (c.since + HOLD_DELAY_MS).saturating_sub(now),
            _ => RECONCILE_MS,
        });
        let capture = self.capture.map(|c| c.until.saturating_sub(now));
        [candidate, self.pressed.map(|_| RECONCILE_MS), capture].into_iter().flatten().min()
    }

    pub fn tick(&mut self, now: u64, world: World, is_down: IsDown) {
        if self.capture.is_some_and(|c| now >= c.until) {
            self.captured(String::new());
        }
        // A swallowed key never reaches the key state, so only the lost desktop tells.
        if !world.desktop {
            self.let_go_pressed(now);
        }
        let held = self.held(is_down);
        let Some(c) = &mut self.candidate else { return };
        if c.bits & !held == 0 {
            c.misses = 0;
        } else {
            c.misses += 1;
        }
        if !world.desktop || c.misses >= 2 {
            self.release_candidate(now, false);
            return;
        }
        if c.stage == Stage::Pending && c.misses == 0 && now >= c.since + HOLD_DELAY_MS {
            if world.clicking {
                self.candidate = None;
            } else {
                c.stage = Stage::Fired;
                let start = c.start;
                self.fire(start, true, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use TriggerMode::{Auto, Hold, Toggle};

    const LCTRL: u32 = 0xA2;
    const RCTRL: u32 = 0xA3;
    const LALT: u32 = 0xA4;
    const RALT: u32 = 0xA5;
    const LSHIFT: u32 = 0xA0;
    const RWIN: u32 = 0x5C;
    const F13: u32 = 0x7C;
    const C: u32 = 0x43;
    const OK: World = World { clicking: false, desktop: true };

    /// The engine plus the system's asynchronous key state (updated only by passed events).
    struct Rig {
        e: Engine,
        down: RefCell<HashSet<u32>>,
        now: u64,
    }

    impl Rig {
        fn new(triggers: &[(&str, TriggerMode)]) -> Rig {
            let mut e = Engine::default();
            e.set_triggers(triggers.iter().map(|(s, m)| (Trigger::parse(s).unwrap(), Start { mode: *m, edit: false })).collect(), 0);
            Rig { e, down: RefCell::default(), now: 10_000 }
        }
        fn raw(&mut self, vk: u32, scan: u32, down: bool, ours: bool) -> bool {
            let swallowed = self.e.key(Key { vk, scan, down, ours }, self.now, &|vk| self.down.borrow().contains(&vk));
            if !swallowed {
                if down {
                    self.down.borrow_mut().insert(vk);
                } else {
                    self.down.borrow_mut().remove(&vk);
                }
            }
            swallowed
        }
        fn press(&mut self, vk: u32) -> bool {
            self.raw(vk, 0, true, false)
        }
        fn release(&mut self, vk: u32) -> bool {
            self.raw(vk, 0, false, false)
        }
        fn mouse(&mut self, b: u8, down: bool) -> bool {
            self.e.mouse(b, down, self.now, &|vk| self.down.borrow().contains(&vk))
        }
        /// Let time pass, running the timer as `native.rs` does.
        fn wait(&mut self, ms: u64, world: World) {
            let end = self.now + ms;
            while let Some(d) = self.e.next_tick(self.now) {
                if self.now + d.max(10) > end {
                    break;
                }
                self.now += d.max(10);
                self.e.tick(self.now, world, &|vk| self.down.borrow().contains(&vk));
            }
            self.now = end;
        }
        /// "+auto" pressed, "-auto" released, "x" cancel, "m" mask, "=…" captured.
        fn acts(&mut self) -> String {
            let v: Vec<String> = self
                .e
                .drain()
                .map(|a| match a {
                    Act::Fire { start: Start { mode, .. }, pressed, .. } => format!("{}{}", if pressed { '+' } else { '-' }, format!("{mode:?}").to_lowercase()),
                    Act::Cancel => "x".into(),
                    Act::Mask => "m".into(),
                    Act::Captured(s) => format!("={s}"),
                })
                .collect();
            v.join(" ")
        }
    }

    #[test]
    fn a_held_modifier_fires_after_the_delay_and_ends_on_release() {
        let mut r = Rig::new(&[("RCtrl", Hold)]);
        assert!(!r.press(RCTRL), "a modifier is never swallowed");
        r.wait(100, OK);
        assert_eq!(r.acts(), "");
        r.wait(30, OK);
        assert_eq!(r.acts(), "+hold");
        for _ in 0..20 {
            r.wait(30, OK);
            assert!(!r.press(RCTRL)); // auto-repeat
        }
        r.wait(900, OK);
        assert!(!r.release(RCTRL));
        assert_eq!(r.acts(), "-hold");
        assert_eq!(r.e.next_tick(r.now), None, "no timer while idle");
    }

    #[test]
    fn a_quick_tap_toggles_but_does_not_hold() {
        for (mode, want) in [(Auto, "+auto -auto"), (Toggle, "+toggle -toggle"), (Hold, "")] {
            let mut r = Rig::new(&[("RCtrl", mode)]);
            r.press(RCTRL);
            r.wait(60, OK);
            r.release(RCTRL);
            assert_eq!(r.acts(), want);
        }
    }

    #[test]
    fn a_shortcut_with_the_trigger_modifier_stays_a_shortcut() {
        // Quick Ctrl+C: nothing starts, both keys pass.
        let mut r = Rig::new(&[("RCtrl", Auto)]);
        r.press(RCTRL);
        r.wait(50, OK);
        assert!(!r.press(C));
        assert!(!r.release(C));
        r.wait(500, OK);
        r.release(RCTRL);
        assert_eq!(r.acts(), "");
        // Slow Ctrl+C: started, then cancelled; the release says nothing more.
        r.press(RCTRL);
        r.wait(300, OK);
        assert!(!r.press(C));
        r.release(RCTRL);
        assert_eq!(r.acts(), "+auto x");
        // A key long after the start does not throw the speech away.
        r.press(RCTRL);
        r.wait(2000, OK);
        assert!(!r.press(C));
        r.release(RCTRL);
        assert_eq!(r.acts(), "+auto -auto");
        // Ctrl+click, seen by the timer or by the mouse hook.
        r.press(RCTRL);
        r.wait(200, World { clicking: true, desktop: true });
        r.release(RCTRL);
        r.press(RCTRL);
        r.e.mouse_used(r.now);
        r.release(RCTRL);
        assert_eq!(r.acts(), "");
        // Ctrl+Shift is not "Ctrl".
        r.press(LSHIFT);
        r.press(RCTRL);
        r.release(RCTRL);
        assert_eq!(r.acts(), "");
    }

    #[test]
    fn the_second_press_waits_for_the_release_while_dictating() {
        let mut r = Rig::new(&[("RAlt", Auto)]);
        (r.e.session, r.e.recording) = (true, true);
        r.press(RALT);
        r.wait(300, OK);
        assert_eq!(r.acts(), "m");
        r.press(C);
        r.release(C);
        r.release(RALT);
        assert_eq!(r.acts(), "", "Alt+C while dictating does not stop it");
        r.press(RALT);
        r.wait(90, OK);
        r.release(RALT);
        assert_eq!(r.acts(), "m +auto -auto");
        // The microphone is off and the text is still being worked on: a new dictation, at once.
        r.e.recording = false;
        r.press(RALT);
        r.wait(300, OK);
        assert_eq!(r.acts(), "m +auto");
    }

    #[test]
    fn alt_and_win_are_masked_ctrl_is_not() {
        for (name, vk, want) in [("RAlt", RALT, "m"), ("RWin", RWIN, "m"), ("RCtrl", RCTRL, "")] {
            let mut r = Rig::new(&[(name, Hold)]);
            r.press(vk);
            assert_eq!(r.acts(), want, "{name}");
        }
    }

    #[test]
    fn altgr_is_the_right_alt_without_its_fake_ctrl() {
        let mut r = Rig::new(&[("RAlt", Hold)]);
        r.raw(LCTRL, FAKE_LCTRL_SCAN, true, false);
        r.press(RALT);
        r.wait(150, OK);
        assert_eq!(r.acts(), "m +hold");
        r.raw(LCTRL, FAKE_LCTRL_SCAN, false, false);
        r.release(RALT);
        assert_eq!(r.acts(), "-hold");
        // AltGr+Q types "@": no dictation, the key passes.
        r.raw(LCTRL, FAKE_LCTRL_SCAN, true, false);
        r.press(RALT);
        assert!(!r.press(0x51));
        r.wait(300, OK);
        assert_eq!(r.acts(), "m");
        // A real left Ctrl is not ignored.
        let mut r = Rig::new(&[("RAlt", Hold)]);
        r.raw(LCTRL, 0x1D, true, false);
        r.press(RALT);
        r.wait(300, OK);
        assert_eq!(r.acts(), "");
    }

    #[test]
    fn modifier_chords_fire_in_any_order() {
        for order in [[LCTRL, LALT, LSHIFT], [LSHIFT, RCTRL, LALT]] {
            let mut r = Rig::new(&[("Ctrl + Alt + LShift", Hold)]);
            order.iter().for_each(|&vk| assert!(!r.press(vk)));
            r.wait(150, OK);
            assert_eq!(r.acts(), "m +hold");
            r.release(order[0]);
            assert_eq!(r.acts(), "-hold");
            // The rest going up starts nothing.
            r.release(order[1]);
            r.release(order[2]);
            assert_eq!(r.acts(), "");
        }
        // Ctrl+Alt+Shift+C belongs to somebody else.
        let mut r = Rig::new(&[("Ctrl + Alt + LShift", Hold)]);
        [LCTRL, LALT, LSHIFT, C].iter().for_each(|&vk| assert!(!r.press(vk)));
        r.wait(300, OK);
        assert_eq!(r.acts(), "m");
    }

    #[test]
    fn a_bare_trigger_gives_way_to_a_chord_that_contains_it() {
        let mut r = Rig::new(&[("LCtrl", Hold), ("Ctrl + LAlt", Toggle)]);
        r.press(LCTRL);
        r.wait(40, OK);
        r.press(LALT);
        r.wait(150, OK);
        r.release(LALT);
        assert_eq!(r.acts(), "m +toggle -toggle");
    }

    #[test]
    fn keys_are_swallowed_whole_and_fire_at_once() {
        let mut r = Rig::new(&[("F13", Hold), ("Alt + Space", Toggle), ("CapsLock", Auto)]);
        assert!(r.press(F13));
        assert_eq!(r.acts(), "+hold");
        for _ in 0..30 {
            r.wait(33, OK);
            assert!(r.press(F13), "repeat");
        }
        assert!(r.release(F13));
        assert_eq!(r.acts(), "-hold");
        // Modifiers must match exactly.
        r.press(LSHIFT);
        assert!(!r.press(F13));
        assert!(!r.release(F13));
        r.release(LSHIFT);
        // Alt+Space: the system menu never sees Space, Alt is masked, and Space stays swallowed
        // even when Alt goes up first.
        r.press(LALT);
        assert!(r.press(0x20));
        r.release(LALT);
        assert!(r.press(0x20));
        assert!(r.release(0x20));
        assert_eq!(r.acts(), "+toggle m -toggle");
        assert!(!r.press(0x20), "plain Space types");
        r.release(0x20);
        assert!(r.press(0x14) && r.release(0x14), "Caps Lock does not switch");
        assert_eq!(r.acts(), "+auto -auto");
    }

    #[test]
    fn mouse_buttons_with_and_without_modifiers() {
        let mut r = Rig::new(&[("Mouse4", Hold), ("Ctrl + MouseMiddle", Toggle)]);
        assert!(r.mouse(4, true));
        r.wait(3000, OK);
        assert!(r.mouse(4, false), "no Back in the browser");
        assert_eq!(r.acts(), "+hold -hold");
        assert!(!r.mouse(5, true) && !r.mouse(5, false) && !r.mouse(3, true) && !r.mouse(3, false));
        r.press(LCTRL);
        assert!(r.mouse(3, true) && r.mouse(3, false));
        assert_eq!(r.acts(), "+toggle -toggle");
        // A second press without a release in between is a new one.
        r.release(LCTRL);
        r.mouse(4, true);
        r.mouse(4, true);
        assert_eq!(r.acts(), "+hold -hold +hold");
    }

    #[test]
    fn a_lost_release_is_noticed() {
        // Win+L / UAC: the modifier is up for the system, the event never came.
        let mut r = Rig::new(&[("RCtrl", Hold)]);
        r.press(RCTRL);
        r.wait(200, OK);
        r.down.borrow_mut().clear();
        r.wait(600, OK);
        assert_eq!(r.acts(), "+hold -hold");
        // A pending or deferred one is just dropped.
        let mut r = Rig::new(&[("RCtrl", Toggle)]);
        r.e.recording = true;
        r.press(RCTRL);
        r.down.borrow_mut().clear();
        r.wait(800, OK);
        assert_eq!(r.acts(), "");
        // A swallowed key: the desktop is gone.
        let mut r = Rig::new(&[("F13", Hold)]);
        r.press(F13);
        r.wait(600, OK);
        assert_eq!(r.acts(), "+hold");
        r.wait(300, World { clicking: false, desktop: false });
        assert_eq!(r.acts(), "-hold");
        // … and the next press works although the release never came.
        r.wait(5000, OK);
        assert!(r.press(F13));
        assert_eq!(r.acts(), "+hold");
    }

    #[test]
    fn our_own_input_is_ignored_and_does_not_look_like_a_release() {
        let mut r = Rig::new(&[("RCtrl", Hold)]);
        r.press(RCTRL);
        r.wait(200, OK);
        // Live typing while the key is held: the paste lifts Ctrl, types, puts it back.
        r.raw(RCTRL, 0, false, true);
        r.raw(0x56, 0, true, true);
        r.raw(0x56, 0, false, true);
        r.wait(900, OK);
        r.raw(RCTRL, 0, true, true);
        r.wait(900, OK);
        assert_eq!(r.acts(), "+hold");
        r.release(RCTRL);
        assert_eq!(r.acts(), "-hold");
        assert!(!r.raw(F13, 0, true, true));
        // Injected Unicode text (another program) is not "another key".
        r.press(RCTRL);
        r.press(0xE7);
        r.wait(200, OK);
        assert_eq!(r.acts(), "+hold");
    }

    #[test]
    fn our_paste_does_not_leave_its_ctrl_held() {
        let mut r = Rig::new(&[("RAlt", Hold), ("RCtrl", Hold)]);
        let paste = |r: &mut Rig| {
            for (vk, down) in [(LCTRL, true), (0x56, true), (0x56, false), (LCTRL, false)] {
                r.raw(vk, 0, down, true);
            }
        };
        paste(&mut r);
        r.press(RALT);
        r.wait(200, OK);
        r.release(RALT);
        assert_eq!(r.acts(), "m +hold -hold");
        // The same while the user holds that very Ctrl: still held until they let go.
        r.press(LCTRL);
        r.raw(LCTRL, 0, false, true);
        paste(&mut r);
        r.raw(LCTRL, 0, true, true);
        r.press(RALT);
        r.wait(200, OK);
        r.release(RALT);
        assert_eq!(r.acts(), "");
        r.release(LCTRL);
        r.press(RCTRL);
        r.wait(200, OK);
        assert_eq!(r.acts(), "+hold");
    }

    #[test]
    fn escape_belongs_to_us_only_while_dictating() {
        let mut r = Rig::new(&[("RAlt", Hold)]);
        assert!(!r.press(VK_ESCAPE) && !r.release(VK_ESCAPE));
        r.press(RALT);
        r.wait(200, OK);
        r.e.session = true;
        r.acts();
        assert!(r.press(VK_ESCAPE), "also with the trigger still held");
        r.e.session = false;
        assert!(r.press(VK_ESCAPE) && r.release(VK_ESCAPE), "the rest of the same press");
        r.release(RALT);
        assert_eq!(r.acts(), "x m", "no release after a cancel");
        // Ctrl+Esc / Ctrl+Shift+Esc stay with Windows.
        r.e.session = true;
        r.press(LCTRL);
        assert!(!r.press(VK_ESCAPE));
        assert_eq!(r.acts(), "");
    }

    #[test]
    fn only_one_trigger_at_a_time() {
        let mut r = Rig::new(&[("F13", Hold), ("Mouse5", Toggle)]);
        r.press(F13);
        assert!(r.mouse(5, true) && r.mouse(5, false));
        r.release(F13);
        assert_eq!(r.acts(), "+hold -hold");
    }

    #[test]
    fn print_screen_that_only_comes_up() {
        let mut r = Rig::new(&[("PrtSc", Toggle)]);
        assert!(r.release(VK_SNAPSHOT));
        assert_eq!(r.acts(), "+toggle -toggle");
        assert!(r.press(VK_SNAPSHOT) && r.release(VK_SNAPSHOT));
        assert_eq!(r.acts(), "+toggle -toggle");
    }

    #[test]
    fn new_settings_end_a_held_trigger() {
        let mut r = Rig::new(&[("F13", Hold)]);
        r.press(F13);
        r.e.set_triggers(Vec::new(), r.now);
        assert_eq!(r.acts(), "+hold -hold");
        assert!(r.release(F13), "the release still belongs to the swallowed press");
        assert_eq!(r.acts(), "");
        assert!(!r.press(F13));
    }

    #[test]
    fn muted_while_a_hotkey_is_being_recorded() {
        let mut r = Rig::new(&[("F13", Hold), ("RCtrl", Hold)]);
        r.e.muted = true;
        assert!(!r.press(F13) && !r.release(F13));
        r.press(RCTRL);
        r.wait(300, OK);
        assert_eq!(r.acts(), "");
    }

    fn recorder() -> Rig {
        let mut r = Rig::new(&[("RAlt", Hold), ("F13", Hold)]);
        r.e.start_capture(r.now);
        r
    }

    #[test]
    fn records_modifiers_on_release() {
        let mut r = recorder();
        r.raw(LCTRL, FAKE_LCTRL_SCAN, true, false);
        r.press(RALT);
        r.wait(500, OK);
        r.raw(LCTRL, FAKE_LCTRL_SCAN, false, false);
        r.release(RALT);
        assert_eq!(r.acts(), "m =RAlt", "nothing fires while recording");
        let mut r = recorder();
        [LCTRL, LALT, LSHIFT].iter().for_each(|&vk| assert!(!r.press(vk)));
        r.release(LCTRL);
        assert_eq!(r.acts(), "m =Ctrl + Alt + LShift");
        r.release(LALT);
        r.release(LSHIFT);
        assert_eq!(r.acts(), "");
    }

    #[test]
    fn records_keys_chords_and_buttons() {
        let mut r = recorder();
        assert!(r.press(F13) && r.release(F13));
        assert_eq!(r.acts(), "=F13");
        let mut r = recorder();
        r.press(LALT);
        assert!(r.press(0x20) && r.release(0x20));
        assert_eq!(r.acts(), "m =Alt + Space m");
        let mut r = recorder();
        assert!(r.mouse(4, true) && r.mouse(4, false));
        assert_eq!(r.acts(), "=Mouse4");
        // A letter is not a trigger: keep waiting, but do not type it into the window.
        let mut r = recorder();
        assert!(r.press(C) && r.release(C));
        assert_eq!(r.acts(), "");
        r.press(RCTRL);
        r.release(RCTRL);
        assert_eq!(r.acts(), "=RCtrl");
    }

    #[test]
    fn recording_ends_with_escape_or_after_half_a_minute() {
        let mut r = recorder();
        assert!(r.press(VK_ESCAPE) && r.release(VK_ESCAPE));
        assert_eq!(r.acts(), "=");
        let mut r = recorder();
        r.wait(29_000, OK);
        assert_eq!(r.acts(), "");
        r.wait(2_000, OK);
        assert_eq!(r.acts(), "=");
        assert_eq!(r.e.next_tick(r.now), None);
    }
}
