//! Random bytes for keys and nonces. The generator of the chip is random only while the radio of
//! Wi-Fi is on, because it takes its noise from there. The gate of the radio makes a bad byte
//! impossible: [`raw::fill_random`] is the only way to the generator and it takes the gate, which
//! the Wi-Fi thread opens after the radio started and shuts when the radio is dropped. A caller
//! that comes while it is shut waits, so a key is never made of the bad source and the port
//! never fails.

use open_cardputer_board::entropy::Gate;
use open_cardputer_home::ports::Random;

use crate::raw;

static RADIO: Gate = Gate::new();

/// Tells that the radio is on, or off again.
pub fn radio(on: bool) {
    RADIO.set(on);
}

/// The hardware generator, behind the gate of the radio.
#[derive(Debug, Clone, Copy)]
pub struct Hardware;

impl Random for Hardware {
    fn fill(&self, bytes: &mut [u8]) {
        raw::fill_random(&RADIO, bytes);
    }
}
