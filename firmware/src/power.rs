//! The battery: the cell sits behind a divider of two on GPIO 10, which is channel 9 of ADC 1. The
//! reading is calibrated by the chip in millivolts, at 12 dB so that 2.1 V fits.

use esp_idf_svc::hal::adc::attenuation::DB_12;
use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::adc::ADC1;
use esp_idf_svc::hal::gpio::Gpio10;
use esp_idf_svc::sys::EspError;

/// Reads the pin of the battery.
pub struct Battery {
    read: Box<dyn FnMut() -> Option<u32> + Send>,
}

impl std::fmt::Debug for Battery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Battery")
    }
}

impl Battery {
    pub fn new(adc: ADC1<'static>, pin: Gpio10<'static>) -> Result<Self, EspError> {
        let adc = AdcDriver::new(adc)?;
        let config = AdcChannelConfig {
            attenuation: DB_12,
            calibration: Calibration::Curve,
            ..AdcChannelConfig::new()
        };
        let mut channel = AdcChannelDriver::new(adc, pin, &config)?;
        Ok(Self {
            read: Box::new(move || channel.read().ok().map(u32::from)),
        })
    }

    /// The millivolts at the pin, or nothing if the read failed.
    pub fn millivolts(&mut self) -> Option<u32> {
        (self.read)()
    }
}
