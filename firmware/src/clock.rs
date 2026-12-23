//! The time of the program: milliseconds since it started, which is what the face counts in.

use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// Starts the clock. Call it first in `main`.
pub fn start() {
    START.get_or_init(Instant::now);
}

/// Milliseconds since [`start`].
pub fn now() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}
