//! What the client of Open Home needs from this device, in one place: TLS over `raw.rs`, kept data
//! in NVS, random bytes behind the gate of the radio, and the clock. Nothing secret is written to
//! a log from here: an error carries the stage and the code of ESP-IDF and nothing of the traffic.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use esp_idf_svc::sys::EspError;
use open_cardputer_board::tls::{connect_error, read_error, write_error};
use open_cardputer_home::ports::{Clock, Connection, Dial, Ports, Slot, Store, Within};

use crate::clock;
use crate::random::Hardware;
use crate::raw::{Peer, Tls};
use crate::store::Store as Nvs;

const KEY: &str = "key";
const HOME: &str = "home";
const ADDRESS: &str = "addr";

/// The names in NVS that [`Nvs::wipe`] keeps when a home is forgotten: the brightness and the Wi-Fi.
pub const KEEP_NUMBERS: [&str; 1] = [crate::ui::BRIGHTNESS];
pub const KEEP_TEXTS: [&str; 2] = [crate::link::SSID, crate::link::PASSWORD];

fn name(slot: Slot) -> &'static str {
    match slot {
        Slot::Key => KEY,
        Slot::Home => HOME,
        Slot::Address => ADDRESS,
    }
}

fn failed(error: EspError) -> io::Error {
    io::Error::other(error.to_string())
}

/// A TLS 1.3 connection that remembers the leaf it was shown.
struct Link {
    tls: Tls,
    peer: Peer,
}

impl Read for Link {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.tls.read(buffer) {
            Ok(got) => Ok(got),
            Err(code) => read_error(code),
        }
    }
}

impl Write for Link {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.tls.write(buffer).map_err(write_error)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Connection for Link {
    fn leaf(&self) -> [u8; 32] {
        self.peer.leaf_sha256
    }

    fn trusted(&self) -> bool {
        self.peer.trusted
    }

    fn limit(&mut self, wait: Duration) -> io::Result<()> {
        let milliseconds = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX);
        self.tls
            .set_timeout(milliseconds)
            .map_err(|error| connect_error(error.stage, error.code))
    }
}

/// Opens TLS connections with the stack of ESP-IDF.
struct Mbed;

impl Dial for Mbed {
    fn connect(&self, host: &str, port: u16, within: Within) -> io::Result<Box<dyn Connection>> {
        let (tls, peer) = Tls::connect(host, port, within).map_err(|error| {
            if error.is_timeout() {
                io::Error::from(io::ErrorKind::TimedOut)
            } else {
                connect_error(error.stage, error.code)
            }
        })?;
        Ok(Box::new(Link { tls, peer }))
    }
}

/// The three slots of the client, in NVS. A key that could not be read is an error and never
/// "nothing", so a busy store does not make the client pair again.
struct Keeper(Nvs);

impl Store for Keeper {
    fn read(&self, slot: Slot) -> io::Result<Option<Vec<u8>>> {
        self.0.bytes(name(slot)).map_err(failed)
    }

    fn write(&self, slot: Slot, bytes: &[u8]) -> io::Result<()> {
        self.0.set_bytes(name(slot), bytes).map_err(failed)
    }

    fn erase(&self, slot: Slot) -> io::Result<()> {
        self.0.remove(name(slot)).map_err(failed)
    }

    fn sweep(&self) -> io::Result<()> {
        self.0.wipe(&KEEP_NUMBERS, &KEEP_TEXTS).map_err(|error| {
            log::error!("the pages of the store were not erased: {error}");
            failed(error)
        })
    }
}

/// Milliseconds since the start, from the clock of the program.
struct Time;

impl Clock for Time {
    fn now(&self) -> u64 {
        clock::now()
    }
}

/// The ports of this device.
pub fn ports(store: Nvs) -> Ports {
    Ports {
        dial: Arc::new(Mbed),
        store: Arc::new(Keeper(store)),
        random: Arc::new(Hardware),
        clock: Arc::new(Time),
    }
}
