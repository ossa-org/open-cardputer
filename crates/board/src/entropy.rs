//! Random bytes for keys and nonces. The generator of the chip is random only while the radio of
//! Wi-Fi is on, because it takes its noise from there. A [`Gate`] makes a bad byte impossible
//! and not merely unlikely: the source is called only while the gate is open, and what it gave is
//! kept only if the gate was open the whole time, so a radio that goes off in the middle takes
//! the bytes back. A caller that arrives while the gate is shut waits, so it never fails and never
//! gets a byte from the other source.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Whether the radio is on, and how often it went off.
#[derive(Debug, Default)]
pub struct Gate {
    open: AtomicBool,
    shut: AtomicU32,
}

impl Gate {
    pub const fn new() -> Self {
        Self {
            open: AtomicBool::new(false),
            shut: AtomicU32::new(0),
        }
    }

    /// The radio is on, or off again.
    pub fn set(&self, open: bool) {
        if !open {
            self.shut.fetch_add(1, Ordering::SeqCst);
        }
        self.open.store(open, Ordering::SeqCst);
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    /// Fills `bytes` from `source`, and waits with `wait` while the radio is off. `source` runs
    /// only while the gate is open. If the gate closed while it ran, the bytes are wiped and drawn
    /// again once it opens.
    pub fn fill(
        &self,
        bytes: &mut [u8],
        mut source: impl FnMut(&mut [u8]),
        mut wait: impl FnMut(),
    ) {
        loop {
            let shut = self.shut.load(Ordering::SeqCst);
            if self.is_open() {
                source(bytes);
                if self.is_open() && self.shut.load(Ordering::SeqCst) == shut {
                    return;
                }
                bytes.fill(0);
            }
            wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn the_source_is_not_called_while_the_radio_is_off() {
        let gate = Gate::new();
        let calls = Cell::new(0);
        let waits = Cell::new(0);
        let mut bytes = [0u8; 4];
        gate.fill(
            &mut bytes,
            |bytes| {
                calls.set(calls.get() + 1);
                bytes.fill(7);
            },
            || {
                waits.set(waits.get() + 1);
                if waits.get() == 3 {
                    gate.set(true);
                }
            },
        );
        assert_eq!(waits.get(), 3);
        assert_eq!(calls.get(), 1);
        assert_eq!(bytes, [7; 4]);
    }

    #[test]
    fn bytes_drawn_while_the_radio_went_off_are_wiped_and_drawn_again() {
        let gate = Gate::new();
        gate.set(true);
        let round = Cell::new(0u8);
        let before = Cell::new([9u8; 2]);
        let mut bytes = [0u8; 4];
        gate.fill(
            &mut bytes,
            |bytes| {
                round.set(round.get() + 1);
                if round.get() == 2 {
                    before.set([bytes[0], bytes[3]]);
                }
                bytes.fill(round.get());
                if round.get() == 1 {
                    gate.set(false);
                }
            },
            || gate.set(true),
        );
        assert_eq!(round.get(), 2);
        assert_eq!(before.get(), [0, 0], "the first draw was wiped");
        assert_eq!(bytes, [2; 4], "only the second draw is kept");
    }

    #[test]
    fn bytes_drawn_while_the_radio_went_off_and_on_again_are_drawn_again() {
        let gate = Gate::new();
        gate.set(true);
        let round = Cell::new(0u8);
        let mut bytes = [0u8; 4];
        gate.fill(
            &mut bytes,
            |bytes| {
                round.set(round.get() + 1);
                bytes.fill(round.get());
                if round.get() == 1 {
                    gate.set(false);
                    gate.set(true);
                }
            },
            || {},
        );
        assert_eq!(bytes, [2; 4], "only the second draw is kept");
    }

    #[test]
    fn a_gate_starts_shut() {
        assert!(!Gate::new().is_open());
    }
}
