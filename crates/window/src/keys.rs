//! From the names of winit and gilrs to those of the engine.

use openwarband_play::Key;
use winit::{
    event::MouseButton,
    keyboard::{KeyCode, PhysicalKey},
};

pub fn key(key: PhysicalKey) -> Option<Key> {
    let PhysicalKey::Code(code) = key else { return None };
    let name = match code {
        KeyCode::Space => "space",
        KeyCode::Enter => "enter",
        KeyCode::Escape => "escape",
        KeyCode::Tab => "tab",
        KeyCode::Backspace => "backspace",
        KeyCode::Insert => "insert",
        KeyCode::Delete => "delete",
        KeyCode::Home => "home",
        KeyCode::End => "end",
        KeyCode::PageUp => "page_up",
        KeyCode::PageDown => "page_down",
        KeyCode::ArrowLeft => "left",
        KeyCode::ArrowRight => "right",
        KeyCode::ArrowUp => "up",
        KeyCode::ArrowDown => "down",
        KeyCode::ShiftLeft => "left_shift",
        KeyCode::ShiftRight => "right_shift",
        KeyCode::ControlLeft => "left_ctrl",
        KeyCode::ControlRight => "right_ctrl",
        KeyCode::AltLeft => "left_alt",
        KeyCode::AltRight => "right_alt",
        KeyCode::SuperLeft => "left_meta",
        KeyCode::SuperRight => "right_meta",
        KeyCode::CapsLock => "caps_lock",
        KeyCode::Minus => "minus",
        KeyCode::Equal => "equals",
        KeyCode::BracketLeft => "left_bracket",
        KeyCode::BracketRight => "right_bracket",
        KeyCode::Backslash => "backslash",
        KeyCode::Semicolon => "semicolon",
        KeyCode::Quote => "quote",
        KeyCode::Backquote => "backquote",
        KeyCode::Comma => "comma",
        KeyCode::Period => "period",
        KeyCode::Slash => "slash",
        KeyCode::NumpadAdd => "num_add",
        KeyCode::NumpadSubtract => "num_subtract",
        KeyCode::NumpadMultiply => "num_multiply",
        KeyCode::NumpadDivide => "num_divide",
        KeyCode::NumpadDecimal => "num_decimal",
        KeyCode::NumpadEnter => "num_enter",
        // `KeyA`, `Digit1`, `Numpad1` and `F1`.
        _ => {
            let name = format!("{code:?}");
            let name = name.strip_prefix("Numpad").map(|n| format!("num_{n}")).unwrap_or(name);
            let name = name.trim_start_matches("Key").trim_start_matches("Digit");
            return Key::named(&name.to_lowercase());
        }
    };
    Key::named(name)
}

pub fn button(button: MouseButton) -> Option<Key> {
    Key::named(match button {
        MouseButton::Left => "mouse_left",
        MouseButton::Right => "mouse_right",
        MouseButton::Middle => "mouse_middle",
        MouseButton::Back => "mouse_4",
        MouseButton::Forward => "mouse_5",
        MouseButton::Other(_) => return None,
    })
}

pub fn pad(button: gilrs::Button) -> Option<Key> {
    use gilrs::Button;
    Key::named(match button {
        Button::South => "pad_a",
        Button::East => "pad_b",
        Button::West => "pad_x",
        Button::North => "pad_y",
        Button::LeftTrigger => "pad_left_shoulder",
        Button::RightTrigger => "pad_right_shoulder",
        Button::LeftTrigger2 => "pad_left_trigger",
        Button::RightTrigger2 => "pad_right_trigger",
        Button::Select => "pad_back",
        Button::Start => "pad_start",
        Button::Mode => "pad_guide",
        Button::LeftThumb => "pad_left_thumb",
        Button::RightThumb => "pad_right_thumb",
        Button::DPadUp => "pad_up",
        Button::DPadDown => "pad_down",
        Button::DPadLeft => "pad_left",
        Button::DPadRight => "pad_right",
        Button::C | Button::Z | Button::Unknown => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_names_that_plugins_use() {
        for (code, name) in [
            (KeyCode::KeyW, "w"),
            (KeyCode::Digit7, "7"),
            (KeyCode::Numpad7, "num_7"),
            (KeyCode::F12, "f12"),
            (KeyCode::Space, "space"),
            (KeyCode::ArrowUp, "up"),
        ] {
            assert_eq!(key(PhysicalKey::Code(code)).map(Key::name), Some(name), "{code:?}");
        }
        assert_eq!(key(PhysicalKey::Code(KeyCode::BrowserBack)), None);
    }
}
