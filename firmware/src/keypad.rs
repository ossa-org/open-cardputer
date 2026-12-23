//! The keyboard, which is the one difference between the two devices that this program knows.
//!
//! On the Cardputer ADV it is a TCA8418 at 0x34 on the internal I2C bus, set to a matrix of 7 rows
//! and 8 columns, with its interrupt line on GPIO 11. The registers and the order of setting them
//! are those of `Adafruit_TCA8418` and `TCA8418KeyboardReader` in M5Cardputer. The line is read,
//! not waited for: it is low while events are queued.
//!
//! On the Cardputer the same three pins choose one of the 8 lines of a decoder, and 7 more pins
//! read the keys of that line, as in `IOMatrixKeyboardReader`. No chip answers on the bus there,
//! and that is how the two are told apart.

use std::thread::sleep;
use std::time::Duration;

use esp_idf_svc::hal::delay::{Ets, TickType};
use esp_idf_svc::hal::gpio::{AnyInputPin, Gpio8, Gpio9, Gpio11, Input, Output, PinDriver, Pull};
use esp_idf_svc::hal::i2c::config::Config;
use esp_idf_svc::hal::i2c::{I2C0, I2cDriver};
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys::EspError;

use open_cardputer_board::matrix::{self, Event, LINES, Scan, WIRES};
use open_cardputer_board::pins::{I2C_HZ, KEYBOARD_ADDRESS};

use crate::raw;

const REG_CFG: u8 = 0x01;
const REG_INT_STAT: u8 = 0x02;
const REG_KEY_EVENT_A: u8 = 0x04;
const REG_GPIO_INT_STAT_1: u8 = 0x11;
const REG_KP_GPIO_1: u8 = 0x1D;
const REG_GPI_EM_1: u8 = 0x20;
const REG_GPIO_DIR_1: u8 = 0x23;
const REG_GPIO_INT_LVL_1: u8 = 0x26;
const REG_GPIO_INT_EN_1: u8 = 0x1A;
const CFG_KEY_AND_GPI_INTERRUPTS: u8 = 0x01 | 0x02;
const MOST_EVENTS: usize = 16;
const INT_OVERFLOW: u8 = 0x08;
const SETTLE_US: u32 = 5;
const BOUNCE_MS: u64 = 5;

/// The keyboard of the device that this program runs on.
pub enum Keypad {
    Chip(Chip),
    Wires(Wires),
}

impl Keypad {
    /// Finds out which keyboard this is and starts it.
    pub fn new(
        mut i2c: I2C0<'static>,
        mut sda: Gpio8<'static>,
        mut scl: Gpio9<'static>,
        interrupt: Gpio11<'static>,
        wires: [AnyInputPin<'static>; WIRES],
    ) -> Result<Self, EspError> {
        if raw::bus_answers(&mut i2c, &mut sda, &mut scl)? {
            Chip::new(i2c, sda, scl, interrupt).map(Self::Chip)
        } else {
            Wires::new(sda, scl, interrupt, wires).map(Self::Wires)
        }
    }

    /// The events of the keys since the last call, oldest first. When something may have been
    /// lost, `lost` is true and the caller forgets the keys that it thinks are down.
    pub fn poll(&mut self) -> Polled {
        match self {
            Self::Chip(chip) => chip.poll(),
            Self::Wires(wires) => wires.poll(),
        }
    }
}

/// The keyboard of the Cardputer.
pub struct Wires {
    select: [PinDriver<'static, Output>; 3],
    wires: [PinDriver<'static, Input>; WIRES],
    scan: Scan,
}

impl Wires {
    fn new(
        first: Gpio8<'static>,
        second: Gpio9<'static>,
        third: Gpio11<'static>,
        wires: [AnyInputPin<'static>; WIRES],
    ) -> Result<Self, EspError> {
        let [a, b, c, d, e, f, g] = wires.map(|pin| PinDriver::input(pin, Pull::Up));
        Ok(Self {
            select: [
                PinDriver::output(first)?,
                PinDriver::output(second)?,
                PinDriver::output(third)?,
            ],
            wires: [a?, b?, c?, d?, e?, f?, g?],
            scan: Scan::default(),
        })
    }

    fn read(&mut self) -> Result<[u8; LINES], EspError> {
        let mut seen = [0; LINES];
        for (line, pressed) in seen.iter_mut().enumerate() {
            for (bit, pin) in self.select.iter_mut().enumerate() {
                pin.set_level((line & (1 << bit) != 0).into())?;
            }
            Ets::delay_us(SETTLE_US);
            for (wire, pin) in self.wires.iter().enumerate() {
                *pressed |= u8::from(pin.is_low()) << wire;
            }
        }
        Ok(seen)
    }

    /// A change is read again at once and not in the next round of the loop, which may come only
    /// after a screen was drawn, when a short press is over.
    fn poll(&mut self) -> Polled {
        let mut polled = Polled::default();
        for _ in 0..2 {
            match self.read() {
                Ok(seen) => polled.events.extend(self.scan.feed(seen)),
                Err(_) => polled.lost = true,
            }
            if polled.lost || !self.scan.waits() {
                break;
            }
            sleep(Duration::from_millis(BOUNCE_MS));
        }
        polled
    }
}

/// The keyboard of the Cardputer ADV.
pub struct Chip {
    i2c: I2cDriver<'static>,
    interrupt: PinDriver<'static, Input>,
}

fn ticks() -> u32 {
    TickType::new_millis(50).ticks()
}

impl Chip {
    fn new(
        i2c: I2C0<'static>,
        sda: Gpio8<'static>,
        scl: Gpio9<'static>,
        interrupt: Gpio11<'static>,
    ) -> Result<Self, EspError> {
        let i2c = I2cDriver::new(i2c, sda, scl, &Config::new().baudrate(I2C_HZ.Hz()))?;
        let mut keypad = Self {
            i2c,
            interrupt: PinDriver::input(interrupt, Pull::Floating)?,
        };
        keypad.setup()?;
        Ok(keypad)
    }

    fn write(&mut self, register: u8, value: u8) -> Result<(), EspError> {
        self.i2c.write(KEYBOARD_ADDRESS, &[register, value], ticks())
    }

    fn read(&mut self, register: u8) -> Result<u8, EspError> {
        let mut value = [0u8];
        self.i2c
            .write_read(KEYBOARD_ADDRESS, &[register], &mut value, ticks())?;
        Ok(value[0])
    }

    fn setup(&mut self) -> Result<(), EspError> {
        for bank in 0..3 {
            self.write(REG_GPIO_DIR_1 + bank, 0x00)?;
        }
        for bank in 0..3 {
            self.write(REG_GPI_EM_1 + bank, 0xFF)?;
        }
        for bank in 0..3 {
            self.write(REG_GPIO_INT_LVL_1 + bank, 0x00)?;
        }
        for bank in 0..3 {
            self.write(REG_GPIO_INT_EN_1 + bank, 0xFF)?;
        }
        self.write(REG_KP_GPIO_1, 0x7F)?;
        self.write(REG_KP_GPIO_1 + 1, 0xFF)?;
        self.flush()?;
        let config = self.read(REG_CFG)?;
        self.write(REG_CFG, config | CFG_KEY_AND_GPI_INTERRUPTS)
    }

    fn flush(&mut self) -> Result<(), EspError> {
        for _ in 0..MOST_EVENTS * 4 {
            if self.read(REG_KEY_EVENT_A)? == 0 {
                break;
            }
        }
        for bank in 0..3 {
            self.read(REG_GPIO_INT_STAT_1 + bank)?;
        }
        self.write(REG_INT_STAT, 3)
    }

    /// `lost` is true after an error of the bus, a full queue or an overflow that the chip reports.
    /// The events read before an error are never thrown away.
    fn poll(&mut self) -> Polled {
        let mut polled = Polled::default();
        if self.interrupt.is_high() {
            return polled;
        }
        let mut emptied = false;
        for _ in 0..MOST_EVENTS {
            match self.read(REG_KEY_EVENT_A) {
                Ok(0) => {
                    emptied = true;
                    break;
                }
                Ok(raw) => polled.events.extend(matrix::decode(raw)),
                Err(_) => {
                    polled.lost = true;
                    return polled;
                }
            }
        }
        match self.read(REG_INT_STAT) {
            Ok(status) => polled.lost |= !emptied || status & INT_OVERFLOW != 0,
            Err(_) => polled.lost = true,
        }
        polled.lost |= self.write(REG_INT_STAT, 1 | INT_OVERFLOW).is_err();
        polled
    }
}

/// What a poll of the keyboard found.
#[derive(Debug, Default)]
pub struct Polled {
    pub events: Vec<Event>,
    pub lost: bool,
}
