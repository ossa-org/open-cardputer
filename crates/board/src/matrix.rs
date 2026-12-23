//! The key matrix of the Cardputer ADV. The TCA8418 numbers its keys by its own rows and columns,
//! and M5Stack remaps them to the grid of the printed keyboard, 14 columns by 4 rows. This is that
//! remap (`TCA8418KeyboardReader::get_key_event_raw` and `remap` in M5Cardputer).

pub const COLUMNS: u8 = 14;
pub const ROWS: u8 = 4;

/// A key of the printed keyboard, from the top left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: u8,
    pub y: u8,
}

/// A key going down or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Press(Position),
    Release(Position),
}

/// Reads one byte of the event register. 0 is an empty queue, 0x01..=0x50 a press and 0x81..=0xD0
/// a release of the key `n - 1` counted by rows of ten. The chip is set to 7 rows by 8 columns, so
/// anything outside that, such as a GPIO event, is not a key.
pub fn decode(raw: u8) -> Option<Event> {
    let number = raw & 0x7F;
    if number == 0 || number > 80 {
        return None;
    }
    let index = number - 1;
    let (row, column) = (index / 10, index % 10);
    if row >= 7 || column >= 8 {
        return None;
    }
    let position = Position {
        x: row * 2 + u8::from(column > 3),
        y: column % 4,
    };
    Some(if raw & 0x80 != 0 {
        Event::Press(position)
    } else {
        Event::Release(position)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_nothing() {
        assert_eq!(decode(0), None);
        assert_eq!(decode(0x80), None);
    }

    #[test]
    fn the_first_key_of_the_chip_is_the_first_of_the_second_row_up() {
        assert_eq!(decode(0x81), Some(Event::Press(Position { x: 0, y: 0 })));
        assert_eq!(decode(0x01), Some(Event::Release(Position { x: 0, y: 0 })));
    }

    #[test]
    fn columns_of_the_chip_split_in_two_halves_of_the_printed_row() {
        assert_eq!(decode(0x84), Some(Event::Press(Position { x: 0, y: 3 })));
        assert_eq!(decode(0x85), Some(Event::Press(Position { x: 1, y: 0 })));
        assert_eq!(decode(0x88), Some(Event::Press(Position { x: 1, y: 3 })));
        assert_eq!(decode(0x8B), Some(Event::Press(Position { x: 2, y: 0 })));
    }

    #[test]
    fn the_last_key_is_the_bottom_right_one() {
        let last = 6 * 10 + 7 + 1;
        assert_eq!(
            decode(0x80 | last),
            Some(Event::Press(Position { x: 13, y: 3 }))
        );
    }

    #[test]
    fn every_valid_code_lands_on_a_distinct_key_of_the_grid() {
        let mut seen = std::collections::HashSet::new();
        for raw in 1..=80u8 {
            if let Some(Event::Release(position)) = decode(raw) {
                assert!(position.x < COLUMNS && position.y < ROWS);
                assert!(seen.insert(position), "{raw}");
            }
        }
        assert_eq!(seen.len(), 56);
    }

    #[test]
    fn events_of_gpio_pins_and_unused_matrix_cells_are_not_keys() {
        assert_eq!(decode(0x5B), None);
        assert_eq!(decode(0xDB), None);
        assert_eq!(decode(0x80 | 9), None);
        assert_eq!(decode(0x80 | 71), None);
    }
}
