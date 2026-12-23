//! The backlight: dimmed after 20 seconds without a key, off after 60, and the first key after
//! that only wakes the screen and does nothing else, so that nobody changes a lamp blind.

use crate::pins::{BACKLIGHT_BITS, BACKLIGHT_OFFSET};

pub const DIM_AFTER_MS: u64 = 20_000;
pub const OFF_AFTER_MS: u64 = 60_000;
pub const DIM_PERCENT: u8 = 5;

/// How lit the screen is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Full,
    Dim,
    Off,
}

/// What a key did to the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    Awake,
    Woken,
}

/// Counts the time since the last key.
#[derive(Debug, Clone, Copy)]
pub struct Dimmer {
    last: u64,
    brightness: u8,
}

impl Dimmer {
    pub fn new(now: u64, brightness: u8) -> Self {
        Self {
            last: now,
            brightness: brightness.clamp(1, 100),
        }
    }

    /// The brightness that the person chose, in percent.
    pub fn set(&mut self, brightness: u8) {
        self.brightness = brightness.clamp(1, 100);
    }

    pub fn light(&self, now: u64) -> Light {
        match now.saturating_sub(self.last) {
            ms if ms >= OFF_AFTER_MS => Light::Off,
            ms if ms >= DIM_AFTER_MS => Light::Dim,
            _ => Light::Full,
        }
    }

    /// A key was pressed. It counts as a wake when the screen had dimmed or gone off.
    pub fn touch(&mut self, now: u64) -> Wake {
        let was = self.light(now);
        self.last = now;
        if was == Light::Full {
            Wake::Awake
        } else {
            Wake::Woken
        }
    }

    /// The percent of light to show now.
    pub fn percent(&self, now: u64) -> u8 {
        match self.light(now) {
            Light::Full => self.brightness,
            Light::Dim => DIM_PERCENT.min(self.brightness),
            Light::Off => 0,
        }
    }
}

/// The duty of the PWM for a percent, as `Light_PWM::setBrightness` of M5GFX counts it: the
/// lowest visible light is at `BACKLIGHT_OFFSET` of 255 and 0 is dark.
pub fn duty(percent: u8) -> u32 {
    if percent == 0 {
        return 0;
    }
    let brightness = u32::from(percent.min(100)) * 255 / 100;
    let offset = (BACKLIGHT_OFFSET * 259) >> 8;
    let bits = u32::from(BACKLIGHT_BITS);
    let duty = brightness * (257 - offset) + offset * 255 + (1 << (15 - bits));
    duty >> (16 - bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_full_for_twenty_seconds_then_dims_then_goes_off() {
        let dimmer = Dimmer::new(1000, 60);
        assert_eq!(dimmer.light(20_999), Light::Full);
        assert_eq!(dimmer.light(21_000), Light::Dim);
        assert_eq!(dimmer.light(60_999), Light::Dim);
        assert_eq!(dimmer.light(61_000), Light::Off);
        assert_eq!(dimmer.percent(5000), 60);
        assert_eq!(dimmer.percent(25_000), DIM_PERCENT);
        assert_eq!(dimmer.percent(70_000), 0);
    }

    #[test]
    fn the_first_key_after_dimming_only_wakes_and_the_next_acts() {
        let mut dimmer = Dimmer::new(0, 60);
        assert_eq!(dimmer.touch(30_000), Wake::Woken);
        assert_eq!(dimmer.percent(30_001), 60);
        assert_eq!(dimmer.touch(30_500), Wake::Awake);
        assert_eq!(dimmer.touch(100_000), Wake::Woken);
        assert_eq!(dimmer.touch(100_100), Wake::Awake);
    }

    #[test]
    fn a_key_before_the_time_runs_out_keeps_the_light() {
        let mut dimmer = Dimmer::new(0, 40);
        assert_eq!(dimmer.touch(19_000), Wake::Awake);
        assert_eq!(dimmer.light(38_999), Light::Full);
        assert_eq!(dimmer.light(39_000), Light::Dim);
    }

    #[test]
    fn dim_never_exceeds_the_chosen_brightness() {
        let mut dimmer = Dimmer::new(0, 3);
        assert_eq!(dimmer.percent(25_000), 3);
        dimmer.set(0);
        assert_eq!(dimmer.percent(0), 1);
        dimmer.set(250);
        assert_eq!(dimmer.percent(0), 100);
    }

    #[test]
    fn duty_follows_m5gfx() {
        assert_eq!(duty(0), 0);
        assert_eq!(duty(100), 512);
        assert_eq!(duty(1), 36);
        assert!(duty(50) > duty(10) && duty(10) > duty(1));
        assert!(duty(1) > 16);
    }

    #[test]
    fn duty_is_monotone() {
        let mut before = 0;
        for percent in 0..=100 {
            let now = duty(percent);
            assert!(now >= before);
            before = now;
        }
    }
}
