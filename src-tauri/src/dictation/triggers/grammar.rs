//! `DictationTrigger.input` ⇄ [`Trigger`] — pure (docs/dictation.md §5.1). The key names are the
//! ones of the hotkey grammar (`hotkeys::combo`); what it does not bind is added here: sided
//! modifiers alone or together (`"RAlt"`, `"Ctrl + Alt + LShift"`) and mouse buttons.

use crate::hotkeys::combo::{self, Combo};

pub const VK_ESCAPE: u32 = combo::VK_ESCAPE;
pub const VK_LCONTROL: u32 = 0xA2;

/// The eight modifier keys; the position is the bit in a held-modifiers mask (left, right per
/// family, families in the order Ctrl · Alt · Shift · Win).
pub const MODIFIERS: [u32; 8] = [0xA2, 0xA3, 0xA4, 0xA5, 0xA0, 0xA1, 0x5B, 0x5C];
/// Alt and Win: released with nothing in between they open the window menu / Start.
pub const MENU_BITS: u8 = 0b1100_1100;

pub fn modifier_bit(vk: u32) -> Option<u8> {
    MODIFIERS.iter().position(|&m| m == vk).map(|i| 1 << i)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    None,
    Any,
    Left,
    Right,
}

/// What must be held, per family (Ctrl, Alt, Shift, Win). Exact: anything else held = no match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods(pub [Side; 4]);

impl Mods {
    pub fn matches(&self, held: u8) -> bool {
        self.0.iter().enumerate().all(|(family, side)| {
            let pair = held >> (family * 2) & 0b11;
            match side {
                Side::None => pair == 0,
                Side::Any => pair != 0,
                Side::Left => pair == 0b01,
                Side::Right => pair == 0b10,
            }
        })
    }

    /// Can one press satisfy both?
    fn overlaps(&self, other: &Mods) -> bool {
        self.0.iter().zip(other.0).all(|(&a, b)| match (a, b) {
            (Side::None, Side::None) => true,
            (Side::None, _) | (_, Side::None) => false,
            (Side::Any, _) | (_, Side::Any) => true,
            _ => a == b,
        })
    }

    fn any_of(held: u8) -> Mods {
        Mods(std::array::from_fn(|f| if held >> (f * 2) & 0b11 != 0 { Side::Any } else { Side::None }))
    }
}

/// A physical input that is not a modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Key(u32),
    /// 3 = middle, 4 / 5 = the side buttons (XBUTTON1 / XBUTTON2).
    Mouse(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trigger {
    /// `None` = modifiers only.
    pub main: Option<Code>,
    pub mods: Mods,
}

/// Family index and side of a modifier token.
fn modifier_token(t: &str) -> Option<(usize, Side)> {
    Some(match t {
        "ctrl" | "control" => (0, Side::Any),
        "alt" => (1, Side::Any),
        "shift" => (2, Side::Any),
        "win" | "super" | "meta" => (3, Side::Any),
        _ => {
            let bit = modifier_bit(combo::sided_modifier_vk(t)?)?.trailing_zeros() as usize;
            (bit / 2, if bit % 2 == 0 { Side::Left } else { Side::Right })
        }
    })
}

fn mouse_token(t: &str) -> Option<u8> {
    Some(match t {
        "mousemiddle" => 3,
        "mouse4" => 4,
        "mouse5" => 5,
        _ => return None,
    })
}

/// Keys people type or move with: alone (or with Shift) they would be lost to the trigger.
fn needs_modifier(vk: u32) -> bool {
    matches!(vk, 0x08 | 0x09 | 0x0D | 0x20..=0x28 | 0x2E | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDE)
}

impl Trigger {
    fn checked(self) -> Option<Trigger> {
        let [ctrl, alt, _, win] = self.mods.0;
        match self.main {
            Some(Code::Key(VK_ESCAPE)) => None, // cancels the dictation
            Some(Code::Key(vk)) if needs_modifier(vk) && [ctrl, alt, win] == [Side::None; 3] => None,
            _ => Some(self),
        }
    }

    /// `None` = not bindable.
    pub fn parse(input: &str) -> Option<Trigger> {
        let parts: Vec<String> = input.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
        let (last, before) = parts.split_last()?;
        let mut mods = Mods::default();
        let mut require = |token: &str| -> Option<Side> {
            let (family, side) = modifier_token(token)?;
            let slot = &mut mods.0[family];
            (*slot == Side::None).then(|| *slot = side)?;
            Some(side)
        };
        for t in before {
            require(t)?;
        }
        let main = match (mouse_token(last), combo::token_vk(last)) {
            (Some(b), _) => Some(Code::Mouse(b)),
            (_, Some(vk)) => Some(Code::Key(vk)),
            // The last modifier names its side ("Ctrl + Alt" alone is on the way to every
            // Ctrl+Alt+… shortcut).
            _ => match require(last)? {
                Side::Any => return None,
                _ => None,
            },
        };
        Trigger { main, mods }.checked()
    }

    /// Recorded: `code` pressed while `held` modifiers are down. `None` = keep waiting.
    pub fn recorded(code: Code, held: u8) -> Option<String> {
        let t = Trigger { main: Some(code), mods: Mods::any_of(held) }.checked()?;
        let token = match code {
            Code::Key(vk) => combo::vk_token(vk)?,
            Code::Mouse(3) => "MouseMiddle".into(),
            Code::Mouse(n) => format!("Mouse{n}"),
        };
        Some(combo::combo_string(generic(t.mods), &token))
    }

    /// Recorded: only modifiers, `last` pressed last ("RAlt", "Ctrl + Alt + LShift").
    pub fn recorded_modifiers(held: u8, last: u32) -> Option<String> {
        let token = combo::sided_modifier_token(last)?;
        Some(combo::combo_string(combo::mods_without_vk(generic(Mods::any_of(held)), last), token))
    }

    /// One press would start both.
    pub fn overlaps(&self, other: &Trigger) -> bool {
        self.main == other.main && self.mods.overlaps(&other.mods)
    }

    /// The same for a Liqlip hotkey.
    pub fn overlaps_hotkey(&self, c: &Combo) -> bool {
        let any = |on: bool| if on { Side::Any } else { Side::None };
        let mut mods = Mods([any(c.mods.ctrl), any(c.mods.alt), any(c.mods.shift), any(c.mods.win)]);
        let main = match modifier_bit(c.vk) {
            Some(bit) => {
                let i = bit.trailing_zeros() as usize;
                mods.0[i / 2] = if i % 2 == 0 { Side::Left } else { Side::Right };
                None
            }
            None => Some(Code::Key(c.vk)),
        };
        self.overlaps(&Trigger { main, mods })
    }
}

fn generic(m: Mods) -> combo::Mods {
    let on = |i: usize| m.0[i] != Side::None;
    combo::Mods { ctrl: on(0), alt: on(1), shift: on(2), win: on(3) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Trigger {
        Trigger::parse(s).unwrap_or_else(|| panic!("parse {s}"))
    }

    #[test]
    fn parses_every_kind_of_trigger() {
        assert_eq!(t("RAlt"), Trigger { main: None, mods: Mods([Side::None, Side::Right, Side::None, Side::None]) });
        assert_eq!(t(" ctrl+alt+lshift ").mods, Mods([Side::Any, Side::Any, Side::Left, Side::None]));
        assert_eq!(t("Alt + Space").main, Some(Code::Key(0x20)));
        assert_eq!(t("F13").main, Some(Code::Key(0x7C)));
        assert_eq!(t("F24").main, Some(Code::Key(0x87)));
        assert_eq!(t("CapsLock").main, Some(Code::Key(0x14)));
        assert_eq!(t("MouseMiddle").main, Some(Code::Mouse(3)));
        assert_eq!(t("Ctrl + Mouse5"), Trigger { main: Some(Code::Mouse(5)), mods: Mods([Side::Any, Side::None, Side::None, Side::None]) });
        for s in ["RAlt", "LAlt", "RCtrl", "LCtrl", "RShift", "LShift", "RWin", "LWin"] {
            assert_eq!(t(s).main, None, "{s}");
        }
    }

    #[test]
    fn refuses_what_would_break_typing_or_means_nothing() {
        for s in ["", "Ctrl", "Ctrl + Alt", "Ctrl +", "A", "Shift + A", "Space", "Enter", "Num5", "Left", "Esc", "Ctrl + Esc", "F25",
            "A + B", "Mouse1", "MouseLeft", "Mouse4 + A", "LCtrl + RCtrl", "Ctrl + Ctrl + F13", "?"] {
            assert_eq!(Trigger::parse(s), None, "{s:?}");
        }
    }

    #[test]
    fn sides_and_exactness() {
        let (lctrl, rctrl, lalt, ralt, lshift) = (1u8, 2, 4, 8, 16);
        assert!(t("RAlt").mods.matches(ralt));
        assert!(!t("RAlt").mods.matches(lalt));
        assert!(!t("RAlt").mods.matches(ralt | lalt));
        assert!(!t("RAlt").mods.matches(ralt | lctrl));
        assert!(t("Ctrl + Alt + LShift").mods.matches(rctrl | lalt | lshift));
        assert!(t("F13").mods.matches(0));
        assert!(!t("F13").mods.matches(lshift));
    }

    #[test]
    fn recorded_strings_parse_back() {
        assert_eq!(Trigger::recorded_modifiers(8, 0xA5).as_deref(), Some("RAlt"));
        assert_eq!(Trigger::recorded_modifiers(1 | 4 | 16, 0xA0).as_deref(), Some("Ctrl + Alt + LShift"));
        assert_eq!(Trigger::recorded(Code::Mouse(4), 0).as_deref(), Some("Mouse4"));
        assert_eq!(Trigger::recorded(Code::Mouse(3), 1).as_deref(), Some("Ctrl + MouseMiddle"));
        assert_eq!(Trigger::recorded(Code::Key(0x20), 4).as_deref(), Some("Alt + Space"));
        assert_eq!(Trigger::recorded(Code::Key(0x41), 0), None, "a bare letter keeps waiting");
        for vk in 1..=0xFEu32 {
            for held in [0u8, 1, 4 | 16, 0x55] {
                if let Some(s) = Trigger::recorded(Code::Key(vk), held) {
                    assert_eq!(t(&s).main, Some(Code::Key(vk)), "{s}");
                    assert!(t(&s).mods.matches(held), "{s}");
                }
            }
        }
    }

    #[test]
    fn overlap_with_triggers_and_hotkeys() {
        let hk = |s: &str| combo::parse(s).unwrap();
        assert!(t("Alt + Space").overlaps(&t("RAlt + Space")));
        assert!(!t("LAlt + Space").overlaps(&t("RAlt + Space")));
        assert!(!t("RAlt").overlaps(&t("RCtrl")));
        assert!(t("LAlt + V").overlaps_hotkey(&hk("Alt + V")));
        assert!(!t("Alt + Shift + V").overlaps_hotkey(&hk("Alt + V")));
        assert!(!t("RAlt").overlaps_hotkey(&hk("Alt + V")));
        assert!(t("Ctrl + LWin").overlaps_hotkey(&hk("Ctrl + LWin")));
        assert!(!t("Ctrl + RWin").overlaps_hotkey(&hk("Ctrl + LWin")));
    }
}
