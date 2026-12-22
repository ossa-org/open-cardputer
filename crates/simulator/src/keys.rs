//! From the keys of a computer to the keys of the Cardputer.

use minifb::Key as Computer;
use open_cardputer_face::Key;

/// The key of the face for a key of the computer, when it has one that is not a character.
pub fn of(key: Computer) -> Option<Key> {
    Some(match key {
        Computer::Up => Key::Up,
        Computer::Down => Key::Down,
        Computer::Left => Key::Left,
        Computer::Right => Key::Right,
        Computer::Enter | Computer::NumPadEnter => Key::Ok,
        Computer::Tab => Key::Tab,
        Computer::Escape => Key::Esc,
        Computer::Backspace => Key::Del,
        _ => return None,
    })
}

/// The key of the face for a character that was typed.
pub fn typed(c: char) -> Option<Key> {
    (!c.is_control()).then_some(Key::Char(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_and_edges_map() {
        assert_eq!(of(Computer::Up), Some(Key::Up));
        assert_eq!(of(Computer::Down), Some(Key::Down));
        assert_eq!(of(Computer::Left), Some(Key::Left));
        assert_eq!(of(Computer::Right), Some(Key::Right));
        assert_eq!(of(Computer::Enter), Some(Key::Ok));
        assert_eq!(of(Computer::NumPadEnter), Some(Key::Ok));
        assert_eq!(of(Computer::Tab), Some(Key::Tab));
        assert_eq!(of(Computer::Escape), Some(Key::Esc));
        assert_eq!(of(Computer::Backspace), Some(Key::Del));
        assert_eq!(of(Computer::A), None);
    }

    #[test]
    fn characters_skip_controls() {
        assert_eq!(typed('a'), Some(Key::Char('a')));
        assert_eq!(typed('ł'), Some(Key::Char('ł')));
        assert_eq!(typed('\r'), None);
        assert_eq!(typed('\u{8}'), None);
    }
}
