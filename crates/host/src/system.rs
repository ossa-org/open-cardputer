//! Random bytes and time from the system.

use std::time::Instant;

use open_cardputer_home::ports::{Clock, Random};

/// Random bytes from the system generator.
#[derive(Debug, Clone, Copy)]
pub struct Os;

impl Random for Os {
    fn fill(&self, bytes: &mut [u8]) {
        getrandom::fill(bytes).expect("the system gives random bytes");
    }
}

/// The monotonic clock of the system.
#[derive(Debug, Clone, Copy)]
pub struct System {
    start: Instant,
}

impl System {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for System {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for System {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn sleep(&self, milliseconds: u64) {
        std::thread::sleep(std::time::Duration::from_millis(milliseconds));
    }
}

/// A clock that runs `speed` times faster than the real one, so that tests of waits take less time.
#[derive(Debug, Clone, Copy)]
pub struct Scaled {
    start: Instant,
    speed: u64,
}

impl Scaled {
    pub fn new(speed: u64) -> Self {
        Self {
            start: Instant::now(),
            speed: speed.max(1),
        }
    }
}

impl Clock for Scaled {
    fn now(&self) -> u64 {
        self.start.elapsed().as_micros() as u64 * self.speed / 1000
    }

    fn sleep(&self, milliseconds: u64) {
        std::thread::sleep(std::time::Duration::from_micros(
            milliseconds * 1000 / self.speed,
        ));
    }

    fn speed(&self) -> u64 {
        self.speed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_gives_different_random_bytes_and_a_clock_that_moves() {
        let (mut one, mut two) = ([0u8; 32], [0u8; 32]);
        Os.fill(&mut one);
        Os.fill(&mut two);
        assert_ne!(one, two);
        let clock = System::default();
        let before = clock.now();
        clock.sleep(5);
        assert!(clock.now() >= before + 5);
        assert_eq!(clock.speed(), 1);
    }

    #[test]
    fn a_scaled_clock_runs_faster_and_sleeps_less() {
        let clock = Scaled::new(100);
        assert_eq!(clock.speed(), 100);
        let started = Instant::now();
        clock.sleep(500);
        assert!(started.elapsed().as_millis() < 100);
        assert!(clock.now() >= 400);
        assert_eq!(Scaled::new(0).speed(), 1);
    }
}
