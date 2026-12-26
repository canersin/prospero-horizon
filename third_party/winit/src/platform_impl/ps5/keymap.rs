//! HID keyboard usages as winit's keys and the characters they type.
use smol_str::SmolStr;

use super::KeyEventExtra;
use crate::event::{ElementState, KeyEvent};
use crate::keyboard::{Key, KeyCode, KeyLocation, ModifiersState, NamedKey, NativeKey, PhysicalKey};

/// The keys held at one moment, by usage, and Caps Lock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Held {
    keys: [u64; 4],
    pub(super) caps: bool,
}

impl Held {
    pub(super) fn get(&self, usage: u16) -> bool {
        usage < 0x100 && self.keys[usize::from(usage / 64)] & (1 << (usage % 64)) != 0
    }

    pub(super) fn set(&mut self, usage: u16, down: bool) {
        if usage < 0x100 {
            let word = &mut self.keys[usize::from(usage / 64)];
            *word = *word & !(1 << (usage % 64)) | u64::from(down) << (usage % 64);
        }
    }

    pub(super) fn with(mut self, other: &Self) -> Self {
        self.keys.iter_mut().zip(other.keys).for_each(|(word, more)| *word |= more);
        self.caps |= other.caps;
        self
    }

    pub(super) fn modifiers(&self, layout: Layout) -> ModifiersState {
        let mut state = ModifiersState::empty();
        state.set(ModifiersState::CONTROL, self.get(0xe0) || self.get(0xe4));
        state.set(ModifiersState::SHIFT, self.get(0xe1) || self.get(0xe5));
        state.set(ModifiersState::ALT, self.get(0xe2) || self.get(0xe6) && layout == Layout::Us);
        state.set(ModifiersState::SUPER, self.get(0xe3) || self.get(0xe7));
        state
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Layout {
    Us,
    TurkishQ,
}

/// What usages 0x04 to 0x38 type, a character each, a space where none: alone, with Shift, with AltGr.
const FIRST: u16 = 0x04;
const US: [&str; 2] = [
    "abcdefghijklmnopqrstuvwxyz1234567890     -=[]\\\\;'`,./",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*()     _+{}||:\"~<>?",
];
const TURKISH: [&str; 3] = [
    "abcdefgh\u{131}jklmnopqrstuvwxyz1234567890     *-\u{11f}\u{fc},,\u{15f}i\"\u{f6}\u{e7}.",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ!'^+%&/()=     ?_\u{11e}\u{dc};;\u{15e}\u{130}\u{e9}\u{d6}\u{c7}:",
    "a   \u{20ac}           @  \u{20ba}      >\u{a3}#$\u{bd} {[]}     \\|\u{a8}~``\u{b4} <   ",
];

impl Layout {
    fn character(self, usage: u16, shift: bool, caps: bool, third: bool) -> Option<char> {
        let at = |rows: &[&str], row: usize| {
            let place = usize::from(usage.checked_sub(FIRST)?);
            rows[row].chars().nth(place).filter(|c| *c != ' ')
        };
        // The key between left Shift and Z, and the keypad, are past the rows.
        let past = |row: usize| match usage {
            0x2c => Some(' '),
            0x64 => ['<', '>', '|'].get(row).copied(),
            0x54..=0x57 => Some(['/', '*', '-', '+'][usize::from(usage - 0x54)]),
            0x59..=0x61 => char::from_digit(u32::from(usage - 0x58), 10),
            0x62 => Some('0'),
            0x63 => Some('.'),
            _ => None,
        };
        let rows: &[&str] = match self {
            Layout::Us => &US,
            Layout::TurkishQ => &TURKISH,
        };
        if third {
            return if self == Layout::Us { None } else { at(rows, 2).or_else(|| past(2)) };
        }
        let letter = at(rows, 0).is_some_and(char::is_alphabetic);
        let row = usize::from(shift != (caps && letter));
        at(rows, row).or_else(|| past(row))
    }
}

/// The key at a usage: its place, its meaning where it isn't a character, and which of two it is.
fn key(usage: u16) -> (PhysicalKey, Option<NamedKey>, KeyLocation) {
    use KeyCode as C;
    use NamedKey as N;
    const LETTERS_AND_DIGITS: [KeyCode; 36] = [
        C::KeyA, C::KeyB, C::KeyC, C::KeyD, C::KeyE, C::KeyF, C::KeyG, C::KeyH, C::KeyI, C::KeyJ,
        C::KeyK, C::KeyL, C::KeyM, C::KeyN, C::KeyO, C::KeyP, C::KeyQ, C::KeyR, C::KeyS, C::KeyT,
        C::KeyU, C::KeyV, C::KeyW, C::KeyX, C::KeyY, C::KeyZ, C::Digit1, C::Digit2, C::Digit3,
        C::Digit4, C::Digit5, C::Digit6, C::Digit7, C::Digit8, C::Digit9, C::Digit0,
    ];
    let (code, named, location) = match usage {
        0x04..=0x27 => {
            (LETTERS_AND_DIGITS[usize::from(usage - 4)], None, KeyLocation::Standard)
        },
        _ => {
            let (code, named) = match usage {
                0x28 => (C::Enter, Some(N::Enter)),
                0x29 => (C::Escape, Some(N::Escape)),
                0x2a => (C::Backspace, Some(N::Backspace)),
                0x2b => (C::Tab, Some(N::Tab)),
                0x2c => (C::Space, Some(N::Space)),
                0x2d => (C::Minus, None),
                0x2e => (C::Equal, None),
                0x2f => (C::BracketLeft, None),
                0x30 => (C::BracketRight, None),
                0x31 | 0x32 => (C::Backslash, None),
                0x33 => (C::Semicolon, None),
                0x34 => (C::Quote, None),
                0x35 => (C::Backquote, None),
                0x36 => (C::Comma, None),
                0x37 => (C::Period, None),
                0x38 => (C::Slash, None),
                0x39 => (C::CapsLock, Some(N::CapsLock)),
                0x3a => (C::F1, Some(N::F1)),
                0x3b => (C::F2, Some(N::F2)),
                0x3c => (C::F3, Some(N::F3)),
                0x3d => (C::F4, Some(N::F4)),
                0x3e => (C::F5, Some(N::F5)),
                0x3f => (C::F6, Some(N::F6)),
                0x40 => (C::F7, Some(N::F7)),
                0x41 => (C::F8, Some(N::F8)),
                0x42 => (C::F9, Some(N::F9)),
                0x43 => (C::F10, Some(N::F10)),
                0x44 => (C::F11, Some(N::F11)),
                0x45 => (C::F12, Some(N::F12)),
                0x46 => (C::PrintScreen, Some(N::PrintScreen)),
                0x47 => (C::ScrollLock, Some(N::ScrollLock)),
                0x48 => (C::Pause, Some(N::Pause)),
                0x49 => (C::Insert, Some(N::Insert)),
                0x4a => (C::Home, Some(N::Home)),
                0x4b => (C::PageUp, Some(N::PageUp)),
                0x4c => (C::Delete, Some(N::Delete)),
                0x4d => (C::End, Some(N::End)),
                0x4e => (C::PageDown, Some(N::PageDown)),
                0x4f => (C::ArrowRight, Some(N::ArrowRight)),
                0x50 => (C::ArrowLeft, Some(N::ArrowLeft)),
                0x51 => (C::ArrowDown, Some(N::ArrowDown)),
                0x52 => (C::ArrowUp, Some(N::ArrowUp)),
                0x53 => (C::NumLock, Some(N::NumLock)),
                0x54 => (C::NumpadDivide, None),
                0x55 => (C::NumpadMultiply, None),
                0x56 => (C::NumpadSubtract, None),
                0x57 => (C::NumpadAdd, None),
                0x58 => (C::NumpadEnter, Some(N::Enter)),
                0x59 => (C::Numpad1, None),
                0x5a => (C::Numpad2, None),
                0x5b => (C::Numpad3, None),
                0x5c => (C::Numpad4, None),
                0x5d => (C::Numpad5, None),
                0x5e => (C::Numpad6, None),
                0x5f => (C::Numpad7, None),
                0x60 => (C::Numpad8, None),
                0x61 => (C::Numpad9, None),
                0x62 => (C::Numpad0, None),
                0x63 => (C::NumpadDecimal, None),
                0x64 => (C::IntlBackslash, None),
                0x65 => (C::ContextMenu, Some(N::ContextMenu)),
                0xe0 => (C::ControlLeft, Some(N::Control)),
                0xe1 => (C::ShiftLeft, Some(N::Shift)),
                0xe2 => (C::AltLeft, Some(N::Alt)),
                0xe3 => (C::SuperLeft, Some(N::Super)),
                0xe4 => (C::ControlRight, Some(N::Control)),
                0xe5 => (C::ShiftRight, Some(N::Shift)),
                0xe6 => (C::AltRight, Some(N::Alt)),
                0xe7 => (C::SuperRight, Some(N::Super)),
                _ => {
                    let unknown = PhysicalKey::Unidentified(crate::keyboard::NativeKeyCode::Unidentified);
                    return (unknown, None, KeyLocation::Standard);
                },
            };
            let location = match usage {
                0x54..=0x63 => KeyLocation::Numpad,
                0xe0..=0xe3 => KeyLocation::Left,
                0xe4..=0xe7 => KeyLocation::Right,
                _ => KeyLocation::Standard,
            };
            (code, named, location)
        },
    };
    (PhysicalKey::Code(code), named, location)
}

pub(super) fn event(usage: u16, down: bool, repeat: bool, held: &Held, layout: Layout) -> KeyEvent {
    let (physical_key, named, location) = key(usage);
    let text_of = |c: char| SmolStr::new(c.encode_utf8(&mut [0; 4]));
    let meaning = |character: Option<char>| match (named, character) {
        (Some(named), _) => Key::Named(named),
        (None, Some(c)) => Key::Character(text_of(c)),
        (None, None) => Key::Unidentified(NativeKey::Unidentified),
    };
    let modifiers = held.modifiers(layout);
    let third = layout == Layout::TurkishQ && held.get(0xe6);
    let typed = layout.character(usage, modifiers.shift_key(), held.caps, third);
    // Enter, Tab and the like type a control character, as on the other platforms.
    let text = down
        .then(|| named.as_ref().and_then(|n| n.to_text()).map(SmolStr::new).or_else(|| typed.map(text_of)))
        .flatten()
        .filter(|_| !(modifiers.control_key() || modifiers.alt_key() || modifiers.super_key()));
    KeyEvent {
        physical_key,
        logical_key: meaning(typed),
        text: text.clone(),
        location,
        state: if down { ElementState::Pressed } else { ElementState::Released },
        repeat,
        platform_specific: KeyEventExtra {
            key_without_modifiers: meaning(layout.character(usage, false, false, false)),
            text_with_all_modifiers: text,
        },
    }
}
