//! The screen: an ST7789V2 behind SPI at 40 MHz. The commands and the numbers are those that M5GFX
//! sends to the Cardputer ADV (see `docs/hardware.md`). A frame goes out in bands of 15 rows
//! through one buffer of 7,200 bytes that is also what the DMA reads, because the chip wants the
//! high byte of a pixel first and the canvas holds pixels in the order of the processor.

use std::thread::sleep;
use std::time::Duration;

use esp_idf_svc::hal::gpio::{AnyIOPin, Gpio33, Gpio34, Gpio35, Gpio36, Gpio37, Output, PinDriver};
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
use esp_idf_svc::hal::spi::{Dma, SPI3, SpiDeviceDriver, SpiDriver};
use esp_idf_svc::sys::EspError;

use open_cardputer_board::pins::{LCD_COLUMN_START, LCD_HZ, LCD_MADCTL, LCD_ROW_START};
use open_cardputer_face::{HEIGHT, WIDTH};

const BAND_ROWS: usize = 15;
const BAND_BYTES: usize = WIDTH * BAND_ROWS * 2;

const POSITIVE_GAMMA: [u8; 14] = [
    0xD0, 0x00, 0x02, 0x07, 0x0A, 0x28, 0x32, 0x44, 0x42, 0x06, 0x0E, 0x12, 0x14, 0x17,
];
const NEGATIVE_GAMMA: [u8; 14] = [
    0xD0, 0x00, 0x02, 0x07, 0x0A, 0x28, 0x31, 0x54, 0x47, 0x0E, 0x1C, 0x17, 0x1B, 0x1E,
];

/// The panel.
pub struct Lcd {
    spi: SpiDeviceDriver<'static, SpiDriver<'static>>,
    dc: PinDriver<'static, Output>,
    _rst: PinDriver<'static, Output>,
    band: Vec<u8>,
}

impl Lcd {
    /// Resets the panel, sets it up and leaves it showing black.
    pub fn new(
        spi: SPI3<'static>,
        sclk: Gpio36<'static>,
        mosi: Gpio35<'static>,
        cs: Gpio37<'static>,
        dc: Gpio34<'static>,
        rst: Gpio33<'static>,
    ) -> Result<Self, EspError> {
        let spi = SpiDeviceDriver::new_single(
            spi,
            sclk,
            mosi,
            None::<AnyIOPin>,
            Some(cs),
            &DriverConfig::new().dma(Dma::Auto(BAND_BYTES)),
            &Config::new().baudrate(LCD_HZ.Hz()),
        )?;
        let mut lcd = Self {
            spi,
            dc: PinDriver::output(dc)?,
            _rst: PinDriver::output(rst)?,
            band: vec![0; BAND_BYTES],
        };
        lcd._rst.set_low()?;
        sleep(Duration::from_millis(8));
        lcd._rst.set_high()?;
        sleep(Duration::from_millis(64));
        lcd.setup()?;
        lcd.clear()?;
        Ok(lcd)
    }

    fn command(&mut self, command: u8, data: &[u8]) -> Result<(), EspError> {
        self.dc.set_low()?;
        self.spi.write(&[command])?;
        if !data.is_empty() {
            self.dc.set_high()?;
            self.spi.write(data)?;
        }
        Ok(())
    }

    fn setup(&mut self) -> Result<(), EspError> {
        self.command(0xB7, &[0x35])?;
        self.command(0xBB, &[0x28])?;
        self.command(0xC0, &[0x0C])?;
        self.command(0xC2, &[0x01, 0xFF])?;
        self.command(0xC3, &[0x10])?;
        self.command(0xC4, &[0x20])?;
        self.command(0xD0, &[0xA4, 0xA1])?;
        self.command(0xB0, &[0x00, 0xC0])?;
        self.command(0xE0, &POSITIVE_GAMMA)?;
        self.command(0xE1, &NEGATIVE_GAMMA)?;
        self.command(0x11, &[])?;
        sleep(Duration::from_millis(130));
        self.command(0x38, &[])?;
        self.command(0x29, &[])?;
        self.command(0x3A, &[0x55])?;
        self.command(0x36, &[LCD_MADCTL])?;
        self.command(0x21, &[])
    }

    fn window(&mut self) -> Result<(), EspError> {
        let left = LCD_COLUMN_START;
        let right = left + WIDTH as u16 - 1;
        let top = LCD_ROW_START;
        let bottom = top + HEIGHT as u16 - 1;
        self.command(
            0x2A,
            &[
                (left >> 8) as u8,
                left as u8,
                (right >> 8) as u8,
                right as u8,
            ],
        )?;
        self.command(
            0x2B,
            &[
                (top >> 8) as u8,
                top as u8,
                (bottom >> 8) as u8,
                bottom as u8,
            ],
        )?;
        self.command(0x2C, &[])?;
        self.dc.set_high()
    }

    /// Paints the panel black with the band that a frame goes through, so that no second screen
    /// buffer is needed.
    pub fn clear(&mut self) -> Result<(), EspError> {
        self.window()?;
        self.band.fill(0);
        for _ in 0..HEIGHT.div_ceil(BAND_ROWS) {
            self.spi.write(&self.band)?;
        }
        Ok(())
    }

    /// Sends a whole frame of `WIDTH * HEIGHT` pixels in RGB565.
    pub fn flush(&mut self, pixels: &[u16]) -> Result<(), EspError> {
        self.window()?;
        for rows in pixels.chunks(WIDTH * BAND_ROWS) {
            let used = rows.len() * 2;
            for (bytes, pixel) in self.band.chunks_exact_mut(2).zip(rows) {
                bytes.copy_from_slice(&pixel.to_be_bytes());
            }
            self.spi.write(&self.band[..used])?;
        }
        Ok(())
    }
}
