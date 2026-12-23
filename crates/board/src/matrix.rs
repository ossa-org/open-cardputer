//! From the wiring of the keys to the grid of the printed keyboard, 14 columns by 4 rows.
//!
//! On the Cardputer ADV a TCA8418 numbers the keys by its own rows and columns, and `decode` is the
//! remap of M5Stack (`TCA8418KeyboardReader::get_key_event_raw` and `remap` in M5Cardputer). On the
//! Cardputer the keys are wired to the pins: a decoder pulls one of 8 lines low and 7 wires are
//! read, and `Scan` is the map of `IOMatrixKeyboardReader::update` with a wait for a steady key.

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

/// Reads one byte of the event register. 0 is an empty queue, 0x81..=0xD0 a press and 0x01..=0x50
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

pub const LINES: usize = 8;
pub const WIRES: usize = 7;

/// The key where a line of the decoder and a wire cross.
fn place(line: usize, wire: usize) -> Position {
    Position {
        x: (wire * 2) as u8 + u8::from(line < 4),
        y: 3 - (line % 4) as u8,
    }
}

/// The keys that are down on a keyboard that is wired to the pins. A key counts once two readings
/// in a row agree on it, so that a contact that bounces is one press.
#[derive(Debug, Default)]
pub struct Scan {
    before: [u8; LINES],
    down: [u8; LINES],
}

impl Scan {
    /// Whether the last reading saw a change that the next one has to agree on.
    pub fn waits(&self) -> bool {
        self.before != self.down
    }

    /// Takes one reading, a byte for each line with a bit for each wire that is pressed, and gives
    /// what changed.
    pub fn feed(&mut self, seen: [u8; LINES]) -> Vec<Event> {
        let mut events = Vec::new();
        for (line, now) in seen.into_iter().enumerate() {
            let steady = !(now ^ self.before[line]);
            let changed = (now ^ self.down[line]) & steady;
            for wire in (0..WIRES).filter(|wire| changed & (1 << wire) != 0) {
                let position = place(line, wire);
                events.push(if now & (1 << wire) != 0 {
                    Event::Press(position)
                } else {
                    Event::Release(position)
                });
            }
            self.down[line] ^= changed;
            self.before[line] = now;
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(line: usize, wire: usize) -> [u8; LINES] {
        let mut seen = [0; LINES];
        seen[line] = 1 << wire;
        seen
    }

    #[test]
    fn a_key_on_the_pins_goes_down_and_up_once() {
        let mut scan = Scan::default();
        let key = Position { x: 11, y: 3 };
        assert!(!scan.waits());
        assert_eq!(scan.feed(pressed(0, 5)), []);
        assert!(scan.waits());
        assert_eq!(scan.feed(pressed(0, 5)), [Event::Press(key)]);
        assert!(!scan.waits());
        assert_eq!(scan.feed(pressed(0, 5)), []);
        assert_eq!(scan.feed([0; LINES]), []);
        assert_eq!(scan.feed([0; LINES]), [Event::Release(key)]);
        assert_eq!(scan.feed([0; LINES]), []);
    }

    #[test]
    fn a_contact_that_bounces_is_one_press() {
        let mut scan = Scan::default();
        let mut events = Vec::new();
        for down in [true, false, true, true, false, true, true, true] {
            events.extend(scan.feed(if down { pressed(4, 0) } else { [0; LINES] }));
        }
        assert_eq!(events, [Event::Press(Position { x: 0, y: 3 })]);
    }

    #[test]
    fn two_keys_at_once_are_two_presses() {
        let mut scan = Scan::default();
        let mut seen = pressed(5, 0);
        seen[1] = 1;
        scan.feed(seen);
        assert_eq!(
            scan.feed(seen),
            [
                Event::Press(Position { x: 1, y: 2 }),
                Event::Press(Position { x: 0, y: 2 })
            ]
        );
    }

    #[test]
    fn every_crossing_of_the_pins_is_a_distinct_key_of_the_grid() {
        let mut seen = std::collections::HashSet::new();
        for line in 0..LINES {
            for wire in 0..WIRES {
                let position = place(line, wire);
                assert!(position.x < COLUMNS && position.y < ROWS);
                assert!(seen.insert(position), "{line} {wire}");
            }
        }
        assert_eq!(seen.len(), 56);
    }

    #[test]
    fn the_corners_of_the_pins_are_those_of_m5stack() {
        assert_eq!(place(7, 0), Position { x: 0, y: 0 });
        assert_eq!(place(3, 6), Position { x: 13, y: 0 });
        assert_eq!(place(4, 0), Position { x: 0, y: 3 });
        assert_eq!(place(0, 6), Position { x: 13, y: 3 });
    }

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
