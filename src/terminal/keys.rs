//! Keys to the bytes a terminal expects (xterm conventions).
//! Printable text arrives separately, as `egui::Event::Text`.

use eframe::egui::{Key, Modifiers};

/// The xterm modifier parameter: 1 + Shift (1) + Alt (2) + Ctrl (4).
fn modifier_param(m: Modifiers) -> u8 {
    1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl)
}

/// Bytes for a pressed key, or `None` when the key sends nothing by itself.
/// `app_cursor`: the program asked for application cursor keys (`ESC O A`…).
pub fn key_bytes(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let param = modifier_param(m);
    let csi = |end: char| {
        if param > 1 {
            format!("\x1b[1;{param}{end}")
        } else if app_cursor {
            format!("\x1bO{end}")
        } else {
            format!("\x1b[{end}")
        }
        .into_bytes()
    };
    let tilde = |code: u8| {
        if param > 1 {
            format!("\x1b[{code};{param}~")
        } else {
            format!("\x1b[{code}~")
        }
        .into_bytes()
    };
    let bytes = match key {
        Key::Enter => b"\r".to_vec(),
        Key::Backspace if m.ctrl => vec![0x08],
        Key::Backspace if m.alt => vec![0x1b, 0x7f],
        Key::Backspace => vec![0x7f],
        Key::Tab if m.shift => b"\x1b[Z".to_vec(),
        Key::Tab => b"\t".to_vec(),
        Key::Escape => vec![0x1b],
        Key::ArrowUp => csi('A'),
        Key::ArrowDown => csi('B'),
        Key::ArrowRight => csi('C'),
        Key::ArrowLeft => csi('D'),
        Key::Home => csi('H'),
        Key::End => csi('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => b"\x1bOP".to_vec(),
        Key::F2 => b"\x1bOQ".to_vec(),
        Key::F3 => b"\x1bOR".to_vec(),
        Key::F4 => b"\x1bOS".to_vec(),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        Key::Space if m.ctrl => vec![0],
        _ if m.ctrl && !m.alt => return control_byte(key).map(|b| vec![b]),
        // Alt+letter: ESC prefix (readline's Meta). Letters with Alt send no text event.
        _ if m.alt && !m.ctrl => {
            let letter = letter(key)?;
            let letter = if m.shift {
                letter.to_ascii_uppercase()
            } else {
                letter
            };
            vec![0x1b, letter]
        }
        _ => return None,
    };
    Some(bytes)
}

/// Ctrl+A … Ctrl+Z → 0x01 … 0x1A, and the few punctuation controls.
fn control_byte(key: Key) -> Option<u8> {
    if let Some(l) = letter(key) {
        return Some(l - b'a' + 1);
    }
    Some(match key {
        Key::OpenBracket => 0x1b,
        Key::Backslash => 0x1c,
        Key::CloseBracket => 0x1d,
        Key::Num6 => 0x1e,
        Key::Minus => 0x1f,
        Key::Slash => 0x1f,
        _ => return None,
    })
}

fn letter(key: Key) -> Option<u8> {
    let name = key.name();
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_lowercase() as u8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Modifiers = Modifiers {
        alt: false,
        ctrl: true,
        shift: false,
        mac_cmd: false,
        command: true,
    };

    #[test]
    fn control_letters() {
        assert_eq!(key_bytes(Key::C, CTRL, false), Some(vec![3]));
        assert_eq!(key_bytes(Key::D, CTRL, false), Some(vec![4]));
        assert_eq!(key_bytes(Key::Z, CTRL, false), Some(vec![26]));
        assert_eq!(key_bytes(Key::A, Modifiers::NONE, false), None);
    }

    #[test]
    fn cursor_keys_follow_the_mode_and_modifiers() {
        assert_eq!(
            key_bytes(Key::ArrowUp, Modifiers::NONE, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            key_bytes(Key::ArrowUp, Modifiers::NONE, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            key_bytes(Key::ArrowLeft, CTRL, false),
            Some(b"\x1b[1;5D".to_vec())
        );
        assert_eq!(
            key_bytes(Key::Delete, Modifiers::NONE, false),
            Some(b"\x1b[3~".to_vec())
        );
    }

    #[test]
    fn alt_letters_send_escape_prefix() {
        let alt = Modifiers {
            alt: true,
            ..Modifiers::NONE
        };
        assert_eq!(key_bytes(Key::B, alt, false), Some(vec![0x1b, b'b']));
    }
}
