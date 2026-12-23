//! The test build, on the device. It reads commands from the USB serial line and answers on it;
//! the format is in `open_cardputer_board::probe`. A password, a key or a token is never written:
//! the picture of the screen where a password is typed is a grey one, and `tls` answers with the
//! hash of a public certificate only.

use std::time::Duration;

use esp_idf_svc::hal::gpio::{Gpio19, Gpio20};
use esp_idf_svc::hal::usb_serial::{UsbSerialConfig, UsbSerialDriver, USB_SERIAL};

use open_cardputer_board::probe::{self, Command, Health};
use open_cardputer_face::Canvas;
use open_cardputer_home::ports::Within;

use crate::raw;

const LONGEST_LINE: usize = 160;
const SEND_TICKS: u32 = 100;
const SEND_AT_ONCE: usize = 64;
const TLS_TIMEOUT: Within = Within {
    reach: Duration::from_secs(8),
    all: Duration::from_secs(8),
};

/// The serial line of the test build.
pub struct Probe {
    serial: UsbSerialDriver<'static>,
    line: Vec<u8>,
}

impl Probe {
    pub fn new(
        usb: USB_SERIAL<'static>,
        minus: Gpio19<'static>,
        plus: Gpio20<'static>,
    ) -> Option<Self> {
        let serial = UsbSerialDriver::new(usb, minus, plus, &UsbSerialConfig::new()).ok()?;
        Some(Self {
            serial,
            line: Vec::new(),
        })
    }

    /// Sends the bytes in small pieces: the driver takes a piece whole or not at all, and never one
    /// that is larger than its buffer of 256 bytes. False if the computer stopped reading.
    fn send(&mut self, bytes: &[u8]) -> bool {
        let mut rest = bytes;
        let mut stalled = 0;
        while !rest.is_empty() && stalled < 20 {
            raw::feed_watchdog();
            match self.serial.write(&rest[..rest.len().min(SEND_AT_ONCE)], SEND_TICKS) {
                Ok(0) | Err(_) => stalled += 1,
                Ok(sent) => {
                    rest = &rest[sent..];
                    stalled = 0;
                }
            }
        }
        rest.is_empty()
    }

    /// The next whole command, if the line has one. A line that is too long is dropped.
    pub fn next(&mut self) -> Option<Result<Command, &'static str>> {
        let mut byte = [0u8; 1];
        while let Ok(1) = self.serial.read(&mut byte, 0) {
            if byte[0] == b'\n' {
                let line = String::from_utf8_lossy(&self.line).into_owned();
                self.line.clear();
                return Some(probe::parse(&line));
            }
            if self.line.len() >= LONGEST_LINE {
                self.line.clear();
                return Some(Err("long"));
            }
            self.line.push(byte[0]);
        }
        None
    }

    pub fn error(&mut self, word: &str) {
        self.send(format!("err {word}\n").as_bytes());
    }

    pub fn pong(&mut self, failed: &[&str]) {
        self.send(probe::hello(failed).as_bytes());
    }

    /// Sends the picture of the canvas, or a grey one when the screen may not leave. The canvas has
    /// to be drawn right before, so that it shows `screen` and nothing older.
    pub fn shot(&mut self, canvas: &Canvas, screen: &str, failed: &[&str]) {
        let mut heard = self.send(probe::hello(failed).as_bytes());
        let sink = |piece: &[u8]| heard = heard && self.send(piece);
        if probe::may_show(screen) {
            probe::encode(canvas.pixels(), sink);
        } else {
            probe::locked(sink);
        }
    }

    /// Tells the memory, whether Wi-Fi is up, the battery and the longest round of the loop.
    pub fn mem(&mut self, health: Health, failed: &[&str]) {
        let text = probe::memory(&crate::memory().line(), crate::wifi_up(), health, failed);
        self.send(text.as_bytes());
    }

    /// Opens a TLS connection and tells the hash of the leaf certificate, the trust and the memory
    /// while the connection is open.
    pub fn tls(&mut self, host: &str, port: u16) {
        raw::leave_watchdog();
        let result = raw::Tls::connect(host, port, TLS_TIMEOUT);
        raw::watch_this_thread();
        match result {
            Ok((_connection, peer)) => {
                let text = probe::certificate(
                    &peer.leaf_sha256,
                    peer.trusted,
                    &crate::memory().line(),
                );
                self.send(text.as_bytes());
            }
            Err(error) => {
                self.send(format!("err tls {error}\n").as_bytes());
            }
        }
    }
}
