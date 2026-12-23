//! The battery through the ADC. The cell sits behind a divider of two on GPIO 10, and M5Unified
//! counts 3300 mV as empty and 4150 mV as full for this board. There is no charger chip to ask, so
//! whether it charges is not known.

use crate::pins::BATTERY_DIVIDER;

const EMPTY_MV: i32 = 3300;
const SPAN_MV: i32 = 4150 - 3350;
const WINDOW: usize = 8;

/// Percent of the cell for a voltage of the cell, as `Power_Class::getBatteryLevel` counts it.
pub fn percent(cell_millivolts: u32) -> u8 {
    let level = (cell_millivolts as i32 - EMPTY_MV) * 100 / SPAN_MV;
    level.clamp(0, 100) as u8
}

/// What the ADC read at the pin, turned into what the cell has.
pub fn cell(pin_millivolts: u32) -> u32 {
    pin_millivolts * BATTERY_DIVIDER
}

/// Averages the last readings and moves the shown percent only for a change of two or more, so
/// that the number does not flicker.
#[derive(Debug, Default)]
pub struct Gauge {
    window: Vec<u32>,
    shown: Option<u8>,
}

impl Gauge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes a reading of the pin in millivolts. It answers with the percent when that changed.
    pub fn push(&mut self, pin_millivolts: u32) -> Option<u8> {
        if self.window.len() == WINDOW {
            self.window.remove(0);
        }
        self.window.push(cell(pin_millivolts));
        let mean = self.window.iter().sum::<u32>() / self.window.len() as u32;
        let now = percent(mean);
        match self.shown {
            Some(shown) if now.abs_diff(shown) < 2 => None,
            _ => {
                self.shown = Some(now);
                Some(now)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_and_the_middle() {
        assert_eq!(percent(3000), 0);
        assert_eq!(percent(3300), 0);
        assert_eq!(percent(3700), 50);
        assert_eq!(percent(4100), 100);
        assert_eq!(percent(4300), 100);
    }

    #[test]
    fn the_pin_sees_half_of_the_cell() {
        assert_eq!(cell(1900), 3800);
    }

    #[test]
    fn the_first_reading_is_shown_and_small_wobbles_are_not() {
        let mut gauge = Gauge::new();
        assert_eq!(gauge.push(1900), Some(percent(3800)));
        assert_eq!(gauge.push(1901), None);
        assert_eq!(gauge.push(1899), None);
    }

    #[test]
    fn a_real_drop_is_shown_once_the_average_follows() {
        let mut gauge = Gauge::new();
        gauge.push(2000);
        let mut last = None;
        for _ in 0..20 {
            if let Some(now) = gauge.push(1800) {
                last = Some(now);
            }
        }
        assert_eq!(last, Some(percent(3600)));
    }

    #[test]
    fn one_wild_reading_moves_the_average_only_a_little() {
        let mut gauge = Gauge::new();
        for _ in 0..8 {
            gauge.push(1900);
        }
        assert_eq!(gauge.push(0), Some(percent(3325)));
    }
}
