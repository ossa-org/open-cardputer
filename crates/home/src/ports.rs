//! What the client needs from the platform: a TLS connection, kept data, random bytes and time.
//! The firmware gives them with mbedTLS, NVS, the hardware generator and `esp_timer`. A computer
//! gives them with rustls, a file, the system generator and `Instant`.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::Duration;

/// A TLS 1.3 connection to a portal. The platform makes the handshake and may not turn off the
/// check of the signature of the handshake. It does not have to trust the chain: the client compares
/// the hash of the leaf with the list that the home signed, as `docs/devices.md` says.
pub trait Connection: Read + Write + Send {
    /// The SHA-256 of the DER of the leaf certificate that this very connection showed.
    fn leaf(&self) -> [u8; 32];

    /// Whether the platform trusts the chain of this connection for the name that was dialled, as
    /// for a portal behind a proxy with a certificate of a public authority.
    fn trusted(&self) -> bool;

    /// How long a read or a write may wait before it fails with `TimedOut` or `WouldBlock`.
    fn limit(&mut self, wait: Duration) -> io::Result<()>;
}

/// How long opening a connection may take. Nobody at an address is known soon, while a handshake on a
/// small chip takes long, so the two have limits of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Within {
    /// Until the name is resolved and the socket is connected.
    pub reach: Duration,
    /// Until everything is done: the name, the socket and the handshake.
    pub all: Duration,
}

/// Opens connections. It resolves the name, connects the socket within the time, and makes the
/// handshake.
pub trait Dial: Send + Sync {
    /// A connection to `host` (an address such as `192.168.1.20`, or a name) on `port`. A closed port
    /// or a host that does not answer fails within `within.reach`, and a handshake that does not end
    /// fails within `within.all`.
    fn connect(&self, host: &str, port: u16, within: Within) -> io::Result<Box<dyn Connection>>;
}

/// What is kept between starts, in a place that survives a reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    /// The private key of the device: 32 bytes. Never leaves the store except to sign.
    Key,
    /// The public key of the home that the device is paired with: 33 bytes.
    Home,
    /// The address of the portal as text: `192.168.1.20:8443` or a name.
    Address,
}

/// Kept data. The firmware should use encrypted NVS for [`Slot::Key`].
pub trait Store: Send + Sync {
    /// What is kept in a slot.
    fn read(&self, slot: Slot) -> io::Result<Option<Vec<u8>>>;

    /// Keeps bytes in a slot, replacing what was there.
    fn write(&self, slot: Slot, bytes: &[u8]) -> io::Result<()>;

    /// Forgets a slot.
    fn erase(&self, slot: Slot) -> io::Result<()>;

    /// Called when the client has erased every slot to forget the home, on the thread that writes
    /// the slots, so nothing of the client is written while it runs. A medium that keeps the old
    /// bytes after an erase, such as flash, clears them here. Nothing is to be left of the slots.
    fn sweep(&self) -> io::Result<()> {
        Ok(())
    }
}

/// A source of random bytes that is good for keys and nonces.
pub trait Random: Send + Sync {
    /// Fills the bytes.
    fn fill(&self, bytes: &mut [u8]);
}

/// Time, in milliseconds from any start that does not go back.
pub trait Clock: Send + Sync {
    /// Milliseconds since the start.
    fn now(&self) -> u64;

    /// How many milliseconds of this clock pass in one real millisecond. It is 1 for any real clock;
    /// only a test that runs its time faster says otherwise.
    fn speed(&self) -> u64 {
        1
    }
}

/// Everything the platform gives, shared by the threads of the client.
#[derive(Clone)]
pub struct Ports {
    pub dial: Arc<dyn Dial>,
    pub store: Arc<dyn Store>,
    pub random: Arc<dyn Random>,
    pub clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Ports")
    }
}
