//! Keys of Shortcut Settings: the Windows virtual key codes of `hotkey.lub` (`KEYNAME`, `KEY1`, `KEY2`) as winit key
//! codes, and the bindings [`super::InputSystem::handle_keyboard_input`] dispatches.

use winit::keyboard::KeyCode;

use super::InputEvent;

/// Virtual key codes of the modifiers (`KEY2`).
pub const SHIFT: u16 = 16;
pub const CONTROL: u16 = 17;
pub const ALT: u16 = 18;

#[derive(Clone, Debug)]
pub enum KeyAction {
    /// A slot of the shortcut bar: `row` None is the active row (F1-F9), released keys stop the skill.
    Hotbar { row: Option<usize>, column: usize },
    Event(InputEvent),
}

#[derive(Clone, Debug)]
pub struct KeyBinding {
    pub key: KeyCode,
    /// [`SHIFT`], [`CONTROL`], [`ALT`] or 0.
    pub modifier: u16,
    pub action: KeyAction,
}

const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];
const NUMPAD: [KeyCode; 10] = [
    KeyCode::Numpad0,
    KeyCode::Numpad1,
    KeyCode::Numpad2,
    KeyCode::Numpad3,
    KeyCode::Numpad4,
    KeyCode::Numpad5,
    KeyCode::Numpad6,
    KeyCode::Numpad7,
    KeyCode::Numpad8,
    KeyCode::Numpad9,
];
const LETTERS: [KeyCode; 26] = [
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
];
const FUNCTION: [KeyCode; 24] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
    KeyCode::F13,
    KeyCode::F14,
    KeyCode::F15,
    KeyCode::F16,
    KeyCode::F17,
    KeyCode::F18,
    KeyCode::F19,
    KeyCode::F20,
    KeyCode::F21,
    KeyCode::F22,
    KeyCode::F23,
    KeyCode::F24,
];

/// The winit key of a virtual key code, `None` for codes without one (mouse buttons, modifiers, IME keys).
pub fn key_code(virtual_key: u16) -> Option<KeyCode> {
    let index = |base: u16| usize::from(virtual_key - base);
    Some(match virtual_key {
        8 => KeyCode::Backspace,
        9 => KeyCode::Tab,
        13 => KeyCode::Enter,
        19 => KeyCode::Pause,
        20 => KeyCode::CapsLock,
        32 => KeyCode::Space,
        33 => KeyCode::PageUp,
        34 => KeyCode::PageDown,
        35 => KeyCode::End,
        36 => KeyCode::Home,
        37 => KeyCode::ArrowLeft,
        38 => KeyCode::ArrowUp,
        39 => KeyCode::ArrowRight,
        40 => KeyCode::ArrowDown,
        44 => KeyCode::PrintScreen,
        45 => KeyCode::Insert,
        46 => KeyCode::Delete,
        48..=57 => DIGITS[index(48)],
        65..=90 => LETTERS[index(65)],
        96..=105 => NUMPAD[index(96)],
        106 => KeyCode::NumpadMultiply,
        107 => KeyCode::NumpadAdd,
        109 => KeyCode::NumpadSubtract,
        110 => KeyCode::NumpadDecimal,
        111 => KeyCode::NumpadDivide,
        112..=135 => FUNCTION[index(112)],
        144 => KeyCode::NumLock,
        145 => KeyCode::ScrollLock,
        186 => KeyCode::Semicolon,
        187 => KeyCode::Equal,
        188 => KeyCode::Comma,
        189 => KeyCode::Minus,
        190 => KeyCode::Period,
        191 => KeyCode::Slash,
        192 => KeyCode::Backquote,
        219 => KeyCode::BracketLeft,
        220 => KeyCode::Backslash,
        221 => KeyCode::BracketRight,
        222 => KeyCode::Quote,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn virtual_keys() {
        use super::*;
        assert_eq!(key_code(112), Some(KeyCode::F1));
        assert_eq!(key_code(48), Some(KeyCode::Digit0));
        assert_eq!(key_code(90), Some(KeyCode::KeyZ));
        assert_eq!(key_code(192), Some(KeyCode::Backquote));
        assert_eq!(key_code(ALT), None);
        assert_eq!((0..=255).filter_map(key_code).count(), 108);
    }
}
