//! The backlight on a PWM output, 256 Hz and 9 bits as M5GFX drives it.

use esp_idf_svc::hal::gpio::Gpio38;
use esp_idf_svc::hal::ledc::config::TimerConfig;
use esp_idf_svc::hal::ledc::{LEDC, LedcDriver, LedcTimerDriver, Resolution};
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys::EspError;

use open_cardputer_board::backlight;
use open_cardputer_board::pins::BACKLIGHT_HZ;

/// The backlight.
pub struct Light {
    driver: LedcDriver<'static>,
    shown: Option<u8>,
}

impl Light {
    /// Starts dark.
    pub fn new(ledc: LEDC, pin: Gpio38<'static>) -> Result<Self, EspError> {
        let timer = LedcTimerDriver::new(
            ledc.timer0,
            &TimerConfig::new()
                .frequency(BACKLIGHT_HZ.Hz())
                .resolution(Resolution::Bits9),
        )?;
        let driver = LedcDriver::new(ledc.channel0, timer, pin)?;
        Ok(Self {
            driver,
            shown: None,
        })
    }

    /// Sets the light in percent. Nothing is done when it is the same as before.
    pub fn set(&mut self, percent: u8) -> Result<(), EspError> {
        if self.shown == Some(percent) {
            return Ok(());
        }
        let duty = backlight::duty(percent).min(self.driver.get_max_duty());
        self.driver.set_duty(duty)?;
        self.shown = Some(percent);
        Ok(())
    }
}
