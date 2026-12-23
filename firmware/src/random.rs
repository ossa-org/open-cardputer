//! Random bytes for keys. The generator of the chip is random only while the radio of Wi-Fi is on,
//! because it takes its noise from there, so a key is made only after the radio started.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::raw;

static RADIO: AtomicBool = AtomicBool::new(false);

/// Tells that the radio is on, or off again.
pub fn radio(on: bool) {
    RADIO.store(on, Ordering::SeqCst);
}

/// `N` random bytes, or nothing while the radio is off.
#[allow(dead_code)]
pub fn bytes<const N: usize>() -> Option<[u8; N]> {
    if !RADIO.load(Ordering::SeqCst) {
        return None;
    }
    let mut bytes = [0u8; N];
    raw::fill_random(&mut bytes);
    Some(bytes)
}
