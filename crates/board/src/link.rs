//! When to try the Wi-Fi again. A link that was lost, or a join that failed, is tried again after
//! 1, 2, 4, 8 and 16 seconds and then every 30 seconds, for as long as it takes. A join with a
//! saved password that fails three times in a row at the start is given up, so that the person can
//! type the password again.

pub const STEPS_MS: [u64; 6] = [1000, 2000, 4000, 8000, 16_000, 30_000];
pub const GIVE_UP_AFTER: u32 = 3;

/// The wait before the next try.
#[derive(Debug, Default, Clone, Copy)]
pub struct Backoff {
    failures: u32,
}

impl Backoff {
    pub fn new() -> Self {
        Self::default()
    }

    /// How long to wait after the failures so far, in milliseconds.
    pub fn wait(&self) -> u64 {
        let at = (self.failures.saturating_sub(1) as usize).min(STEPS_MS.len() - 1);
        STEPS_MS[at]
    }

    pub fn failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
    }

    pub fn reset(&mut self) {
        self.failures = 0;
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }
}

/// What the supervisor of the link does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Nothing,
    Try,
    GiveUp,
}

/// Keeps the time of the next try of the saved network.
#[derive(Debug, Default)]
pub struct Rejoin {
    backoff: Backoff,
    at: Option<u64>,
    started: bool,
}

impl Rejoin {
    /// A link that has not been up yet, which gives up after a few tries.
    pub fn at_start(now: u64) -> Self {
        Self {
            backoff: Backoff::new(),
            at: Some(now),
            started: false,
        }
    }

    /// A link that was up and went away, which is tried again for ever.
    pub fn lost(now: u64) -> Self {
        Self {
            backoff: Backoff::new(),
            at: Some(now + STEPS_MS[0]),
            started: true,
        }
    }

    pub fn joined(&mut self) {
        self.backoff.reset();
        self.at = None;
        self.started = true;
    }

    /// A try failed.
    pub fn failed(&mut self, now: u64) -> Next {
        self.backoff.failed();
        if !self.started && self.backoff.failures() >= GIVE_UP_AFTER {
            self.at = None;
            return Next::GiveUp;
        }
        self.at = Some(now + self.backoff.wait());
        Next::Nothing
    }

    /// Whether it is time to try.
    pub fn due(&self, now: u64) -> Next {
        match self.at {
            Some(at) if now >= at => Next::Try,
            _ => Next::Nothing,
        }
    }

    /// When the next try is, if one is planned.
    pub fn planned(&self) -> Option<u64> {
        self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_one_two_four_eight_sixteen_and_then_thirty_seconds() {
        let mut backoff = Backoff::new();
        let mut waits = Vec::new();
        for _ in 0..9 {
            backoff.failed();
            waits.push(backoff.wait());
        }
        assert_eq!(
            waits,
            [
                1000, 2000, 4000, 8000, 16_000, 30_000, 30_000, 30_000, 30_000
            ]
        );
        backoff.reset();
        backoff.failed();
        assert_eq!(backoff.wait(), 1000);
    }

    #[test]
    fn a_lost_link_is_tried_after_a_second_and_never_given_up() {
        let mut rejoin = Rejoin::lost(10_000);
        assert_eq!(rejoin.due(10_999), Next::Nothing);
        assert_eq!(rejoin.due(11_000), Next::Try);
        let mut now = 11_000;
        for _ in 0..20 {
            assert_eq!(rejoin.failed(now), Next::Nothing);
            now += 30_000;
            assert_eq!(rejoin.due(now), Next::Try);
        }
        assert_eq!(rejoin.planned(), Some(now - 30_000 + 30_000));
    }

    #[test]
    fn at_the_start_the_first_try_is_at_once_and_the_third_failure_gives_up() {
        let mut rejoin = Rejoin::at_start(500);
        assert_eq!(rejoin.due(500), Next::Try);
        assert_eq!(rejoin.failed(600), Next::Nothing);
        assert_eq!(rejoin.due(1599), Next::Nothing);
        assert_eq!(rejoin.due(1600), Next::Try);
        assert_eq!(rejoin.failed(1700), Next::Nothing);
        assert_eq!(rejoin.due(3700), Next::Try);
        assert_eq!(rejoin.failed(3800), Next::GiveUp);
        assert_eq!(rejoin.due(1_000_000), Next::Nothing);
        assert_eq!(rejoin.planned(), None);
    }

    #[test]
    fn once_joined_the_count_starts_again_and_nothing_is_planned() {
        let mut rejoin = Rejoin::at_start(0);
        rejoin.failed(0);
        rejoin.failed(0);
        rejoin.joined();
        assert_eq!(rejoin.due(u64::MAX), Next::Nothing);
        rejoin = Rejoin::lost(0);
        rejoin.failed(0);
        rejoin.joined();
        assert_eq!(rejoin.failed(100), Next::Nothing);
        assert_eq!(rejoin.planned(), Some(1100));
    }
}
