//! From the matrix to the keys of the face. The labels are those of M5Stack's `Keyboard.h`: each
//! key has a first and a second layer (`Aa`), and the arrows and escape sit on the layer of `fn`.
//!
//! The face needs arrows and escape all the time and letters only to search or to type a
//! password, so the layer of `fn` is turned around while a field takes text: outside a field the
//! keys `; , . /` are the arrows and the key of the backtick is escape, and in a field they are
//! characters and `fn` brings the arrows and escape. `Aa` is a shift that is held; pressed alone
//! it locks the capitals of letters until it is pressed alone again. Held arrows, characters and
//! delete repeat; OK, Tab and escape never do.

use open_cardputer_face::Key;

use crate::matrix::{COLUMNS, Event, Position, ROWS};

pub const REPEAT_AFTER_MS: u64 = 400;
pub const REPEAT_EVERY_MS: u64 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Letter(char),
    Glyph(char, char),
    Fn,
    Shift,
    Tab,
    Enter,
    Backspace,
    Plain,
}

use Slot::{Backspace, Enter, Fn, Glyph, Letter, Plain, Shift, Tab};

const MAP: [[Slot; COLUMNS as usize]; ROWS as usize] = [
    [
        Glyph('`', '~'),
        Glyph('1', '!'),
        Glyph('2', '@'),
        Glyph('3', '#'),
        Glyph('4', '$'),
        Glyph('5', '%'),
        Glyph('6', '^'),
        Glyph('7', '&'),
        Glyph('8', '*'),
        Glyph('9', '('),
        Glyph('0', ')'),
        Glyph('-', '_'),
        Glyph('=', '+'),
        Backspace,
    ],
    [
        Tab,
        Letter('q'),
        Letter('w'),
        Letter('e'),
        Letter('r'),
        Letter('t'),
        Letter('y'),
        Letter('u'),
        Letter('i'),
        Letter('o'),
        Letter('p'),
        Glyph('[', '{'),
        Glyph(']', '}'),
        Glyph('\\', '|'),
    ],
    [
        Fn,
        Shift,
        Letter('a'),
        Letter('s'),
        Letter('d'),
        Letter('f'),
        Letter('g'),
        Letter('h'),
        Letter('j'),
        Letter('k'),
        Letter('l'),
        Glyph(';', ':'),
        Glyph('\'', '"'),
        Enter,
    ],
    [
        Plain,
        Plain,
        Plain,
        Letter('z'),
        Letter('x'),
        Letter('c'),
        Letter('v'),
        Letter('b'),
        Letter('n'),
        Letter('m'),
        Glyph(',', '<'),
        Glyph('.', '>'),
        Glyph('/', '?'),
        Glyph(' ', ' '),
    ],
];

const ESCAPE: Position = Position { x: 0, y: 0 };

fn slot(position: Position) -> Slot {
    MAP.get(usize::from(position.y))
        .and_then(|row| row.get(usize::from(position.x)))
        .copied()
        .unwrap_or(Plain)
}

fn arrow(position: Position) -> Option<Key> {
    match (position.x, position.y) {
        (11, 2) => Some(Key::Up),
        (10, 3) => Some(Key::Left),
        (11, 3) => Some(Key::Down),
        (12, 3) => Some(Key::Right),
        _ => None,
    }
}

fn repeats(key: Key) -> bool {
    matches!(
        key,
        Key::Up | Key::Down | Key::Left | Key::Right | Key::Del | Key::Char(_)
    )
}

#[derive(Debug, Clone, Copy)]
struct Held {
    key: Key,
    at: Position,
    next: u64,
}

/// The keys that are down, the lock of the capitals, and the key that repeats.
#[derive(Debug, Default)]
pub struct Keyboard {
    down: Vec<Position>,
    lock: bool,
    shift_alone: bool,
    held: Option<Held>,
}

impl Keyboard {
    pub fn new() -> Self {
        Self::default()
    }

    fn is_down(&self, wanted: Slot) -> bool {
        self.down.iter().any(|position| slot(*position) == wanted)
    }

    /// Whether capitals are locked, for a light on the screen if there is one.
    pub fn locked(&self) -> bool {
        self.lock
    }

    /// Takes one event of the matrix. A press gives the key it means, if it means one. `typing` is
    /// true while the face takes text, such as a password.
    pub fn feed(&mut self, event: Event, now: u64, typing: bool) -> Option<Key> {
        match event {
            Event::Release(position) => {
                self.release(position);
                None
            }
            Event::Press(position) => self.press(position, now, typing),
        }
    }

    fn release(&mut self, position: Position) {
        if !self.down.contains(&position) {
            return;
        }
        self.down.retain(|down| *down != position);
        if slot(position) == Shift && self.shift_alone {
            self.lock = !self.lock;
            self.shift_alone = false;
        }
        if self.held.is_some_and(|held| held.at == position) {
            self.held = None;
        }
    }

    fn press(&mut self, position: Position, now: u64, typing: bool) -> Option<Key> {
        if self.down.contains(&position) {
            return None;
        }
        let this = slot(position);
        self.shift_alone = this == Shift;
        self.down.push(position);
        if matches!(this, Fn | Shift) {
            return None;
        }
        let key = self.key(position, this, typing)?;
        self.held = repeats(key).then_some(Held {
            key,
            at: position,
            next: now + REPEAT_AFTER_MS,
        });
        Some(key)
    }

    fn key(&self, position: Position, this: Slot, typing: bool) -> Option<Key> {
        let fn_down = self.is_down(Fn);
        let layer = fn_down == typing;
        let shift = self.is_down(Shift);
        match this {
            Enter => Some(Key::Ok),
            Tab => Some(Key::Tab),
            Backspace => Some(Key::Del),
            Letter(c) => Some(Key::Char(if shift != self.lock {
                c.to_ascii_uppercase()
            } else {
                c
            })),
            Glyph(first, second) => {
                if layer {
                    if let Some(arrow) = arrow(position) {
                        return Some(arrow);
                    }
                    if position == ESCAPE {
                        return Some(Key::Esc);
                    }
                }
                Some(Key::Char(if shift { second } else { first }))
            }
            Fn | Shift | Plain => None,
        }
    }

    /// The key to repeat now, if one is held long enough.
    pub fn repeat(&mut self, now: u64) -> Option<Key> {
        let held = self.held.as_mut()?;
        if now < held.next {
            return None;
        }
        held.next = now + REPEAT_EVERY_MS;
        Some(held.key)
    }

    /// Forgets the repeat, for a key that only woke the screen. A lone tap of the shift key that
    /// woke the screen does not lock the capitals either.
    pub fn cancel(&mut self) {
        self.held = None;
        self.shift_alone = false;
    }

    /// Forgets every key that is down, for when events may have been lost: a release that never
    /// came must not leave a key repeating or the shift or `fn` key held for ever. The lock of the
    /// capitals stays.
    pub fn reset(&mut self) {
        self.down.clear();
        self.held = None;
        self.shift_alone = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(x: u8, y: u8) -> Position {
        Position { x, y }
    }

    const FN: Position = at(0, 2);
    const AA: Position = at(1, 2);
    const A: Position = at(2, 2);
    const ONE: Position = at(1, 0);
    const SEMICOLON: Position = at(11, 2);
    const COMMA: Position = at(10, 3);
    const DOT: Position = at(11, 3);
    const SLASH: Position = at(12, 3);
    const BACKTICK: Position = at(0, 0);
    const BACKSPACE: Position = at(13, 0);
    const ENTER: Position = at(13, 2);
    const TAB: Position = at(0, 1);
    const SPACE: Position = at(13, 3);
    const Z: Position = at(3, 3);
    const CTRL: Position = at(0, 3);

    fn tap(keyboard: &mut Keyboard, position: Position, now: u64, typing: bool) -> Option<Key> {
        let key = keyboard.feed(Event::Press(position), now, typing);
        keyboard.feed(Event::Release(position), now + 10, typing);
        key
    }

    #[test]
    fn letters_digits_and_the_named_keys() {
        let mut k = Keyboard::new();
        assert_eq!(tap(&mut k, A, 0, false), Some(Key::Char('a')));
        assert_eq!(tap(&mut k, Z, 0, true), Some(Key::Char('z')));
        assert_eq!(tap(&mut k, ONE, 0, false), Some(Key::Char('1')));
        assert_eq!(tap(&mut k, ENTER, 0, false), Some(Key::Ok));
        assert_eq!(tap(&mut k, BACKSPACE, 0, false), Some(Key::Del));
        assert_eq!(tap(&mut k, TAB, 0, false), Some(Key::Tab));
        assert_eq!(tap(&mut k, SPACE, 0, true), Some(Key::Char(' ')));
        assert_eq!(tap(&mut k, CTRL, 0, false), None);
    }

    #[test]
    fn arrows_and_escape_need_no_fn_outside_a_field() {
        let mut k = Keyboard::new();
        assert_eq!(tap(&mut k, SEMICOLON, 0, false), Some(Key::Up));
        assert_eq!(tap(&mut k, COMMA, 0, false), Some(Key::Left));
        assert_eq!(tap(&mut k, DOT, 0, false), Some(Key::Down));
        assert_eq!(tap(&mut k, SLASH, 0, false), Some(Key::Right));
        assert_eq!(tap(&mut k, BACKTICK, 0, false), Some(Key::Esc));
    }

    #[test]
    fn in_a_field_the_same_keys_are_characters_and_fn_brings_the_arrows() {
        let mut k = Keyboard::new();
        for (position, c) in [
            (SEMICOLON, ';'),
            (COMMA, ','),
            (DOT, '.'),
            (SLASH, '/'),
            (BACKTICK, '`'),
        ] {
            assert_eq!(tap(&mut k, position, 0, true), Some(Key::Char(c)));
        }
        k.feed(Event::Press(FN), 0, true);
        assert_eq!(k.feed(Event::Press(DOT), 1, true), Some(Key::Down));
        assert_eq!(k.feed(Event::Press(BACKTICK), 2, true), Some(Key::Esc));
    }

    #[test]
    fn fn_outside_a_field_gives_the_printed_characters() {
        let mut k = Keyboard::new();
        k.feed(Event::Press(FN), 0, false);
        assert_eq!(k.feed(Event::Press(DOT), 1, false), Some(Key::Char('.')));
        assert_eq!(
            k.feed(Event::Press(BACKTICK), 2, false),
            Some(Key::Char('`'))
        );
    }

    #[test]
    fn aa_held_gives_capitals_and_symbols() {
        let mut k = Keyboard::new();
        assert_eq!(k.feed(Event::Press(AA), 0, true), None);
        assert_eq!(k.feed(Event::Press(A), 1, true), Some(Key::Char('A')));
        assert_eq!(k.feed(Event::Press(ONE), 2, true), Some(Key::Char('!')));
        k.feed(Event::Release(A), 3, true);
        k.feed(Event::Release(ONE), 3, true);
        k.feed(Event::Release(AA), 4, true);
        assert!(!k.locked());
        assert_eq!(tap(&mut k, A, 10, true), Some(Key::Char('a')));
    }

    #[test]
    fn aa_pressed_alone_locks_the_capitals_of_letters_only() {
        let mut k = Keyboard::new();
        assert_eq!(tap(&mut k, AA, 0, true), None);
        assert!(k.locked());
        assert_eq!(tap(&mut k, A, 10, true), Some(Key::Char('A')));
        assert_eq!(tap(&mut k, ONE, 10, true), Some(Key::Char('1')));
        tap(&mut k, AA, 20, true);
        assert!(!k.locked());
        assert_eq!(tap(&mut k, A, 30, true), Some(Key::Char('a')));
    }

    #[test]
    fn held_capitals_with_the_lock_on_are_small_letters() {
        let mut k = Keyboard::new();
        tap(&mut k, AA, 0, true);
        k.feed(Event::Press(AA), 10, true);
        assert_eq!(k.feed(Event::Press(A), 11, true), Some(Key::Char('a')));
    }

    #[test]
    fn a_held_arrow_repeats_after_a_delay_and_then_steadily() {
        let mut k = Keyboard::new();
        assert_eq!(k.feed(Event::Press(DOT), 1000, false), Some(Key::Down));
        assert_eq!(k.repeat(1399), None);
        assert_eq!(k.repeat(1400), Some(Key::Down));
        assert_eq!(k.repeat(1450), None);
        assert_eq!(k.repeat(1480), Some(Key::Down));
        assert_eq!(k.repeat(1560), Some(Key::Down));
        k.feed(Event::Release(DOT), 1600, false);
        assert_eq!(k.repeat(5000), None);
    }

    #[test]
    fn characters_and_delete_repeat_but_ok_tab_and_escape_do_not() {
        let mut k = Keyboard::new();
        k.feed(Event::Press(A), 0, true);
        assert_eq!(k.repeat(400), Some(Key::Char('a')));
        k.feed(Event::Release(A), 500, true);
        k.feed(Event::Press(BACKSPACE), 600, true);
        assert_eq!(k.repeat(1000), Some(Key::Del));
        k.feed(Event::Release(BACKSPACE), 1001, true);
        for position in [ENTER, TAB, BACKTICK] {
            k.feed(Event::Press(position), 2000, false);
            assert_eq!(k.repeat(9000), None);
            k.feed(Event::Release(position), 9001, false);
        }
    }

    #[test]
    fn the_newest_key_repeats_and_letting_go_of_an_older_one_changes_nothing() {
        let mut k = Keyboard::new();
        k.feed(Event::Press(DOT), 0, false);
        k.feed(Event::Press(SLASH), 100, false);
        k.feed(Event::Release(DOT), 200, false);
        assert_eq!(k.repeat(500), Some(Key::Right));
        k.feed(Event::Release(SLASH), 600, false);
        assert_eq!(k.repeat(900), None);
    }

    #[test]
    fn a_key_that_only_woke_the_screen_does_not_repeat() {
        let mut k = Keyboard::new();
        k.feed(Event::Press(DOT), 0, false);
        k.cancel();
        assert_eq!(k.repeat(5000), None);
    }

    #[test]
    fn a_tap_of_shift_that_only_woke_the_screen_does_not_lock_the_capitals() {
        let mut k = Keyboard::new();
        k.feed(Event::Press(AA), 0, false);
        k.cancel();
        k.feed(Event::Release(AA), 50, false);
        assert!(!k.locked());
        assert_eq!(k.feed(Event::Press(A), 100, true), Some(Key::Char('a')));
    }

    #[test]
    fn after_lost_events_no_key_stays_held_and_the_lock_stays() {
        let mut k = Keyboard::new();
        k.feed(Event::Press(AA), 0, false);
        k.feed(Event::Release(AA), 10, false);
        assert!(k.locked());
        k.feed(Event::Press(FN), 20, false);
        k.feed(Event::Press(DOT), 30, false);
        k.reset();
        assert_eq!(k.repeat(5000), None);
        assert!(k.locked());
        assert_eq!(k.feed(Event::Press(DOT), 6000, false), Some(Key::Down));
        k.reset();
        assert_eq!(k.feed(Event::Press(A), 7000, true), Some(Key::Char('A')));
    }

    #[test]
    fn a_repeated_press_of_a_key_that_is_down_and_a_stray_release_are_ignored() {
        let mut k = Keyboard::new();
        assert_eq!(k.feed(Event::Press(A), 0, true), Some(Key::Char('a')));
        assert_eq!(k.feed(Event::Press(A), 5, true), None);
        k.feed(Event::Release(Z), 6, true);
        assert_eq!(k.repeat(400), Some(Key::Char('a')));
    }

    #[test]
    fn every_key_of_the_grid_is_known() {
        let mut k = Keyboard::new();
        let mut keys = 0;
        for y in 0..ROWS {
            for x in 0..COLUMNS {
                if tap(&mut k, at(x, y), 0, false).is_some() {
                    keys += 1;
                }
            }
        }
        assert_eq!(keys, 56 - 5);
        assert_eq!(slot(at(99, 99)), Plain);
    }
}
