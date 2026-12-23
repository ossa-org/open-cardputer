//! A connection that plays a script, for the tests of the protocol readers.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::http::Http;
use crate::ports::{Clock, Connection};

/// What the other side does after its bytes are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Close,
    Silence,
}

/// Plays `bytes` in pieces of `piece`, then closes or goes silent.
pub(crate) struct Script {
    bytes: Vec<u8>,
    at: usize,
    piece: usize,
    end: End,
    pub written: Arc<std::sync::Mutex<Vec<u8>>>,
}

impl Script {
    pub fn new(bytes: Vec<u8>, piece: usize, end: End) -> Self {
        Self {
            bytes,
            at: 0,
            piece: piece.max(1),
            end,
            written: Arc::default(),
        }
    }
}

impl Read for Script {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.bytes.len() {
            return match self.end {
                End::Close => Ok(0),
                End::Silence => Err(io::ErrorKind::WouldBlock.into()),
            };
        }
        let count = out.len().min(self.piece).min(self.bytes.len() - self.at);
        out[..count].copy_from_slice(&self.bytes[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

impl Write for Script {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written
            .lock()
            .expect("written")
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Connection for Script {
    fn leaf(&self) -> [u8; 32] {
        [7; 32]
    }

    fn trusted(&self) -> bool {
        false
    }

    fn limit(&mut self, _: Duration) -> io::Result<()> {
        Ok(())
    }
}

/// A clock that moves by itself each time it is asked and never waits.
#[derive(Debug, Default)]
pub(crate) struct Ticking(std::sync::atomic::AtomicU64);

impl Clock for Ticking {
    fn now(&self) -> u64 {
        self.0.fetch_add(50, std::sync::atomic::Ordering::SeqCst)
    }

    fn sleep(&self, _: u64) {}
}

/// An Http over a script.
pub(crate) fn http(bytes: &[u8], piece: usize, end: End) -> Http {
    Http::new(
        Box::new(Script::new(bytes.to_vec(), piece, end)),
        Arc::new(Ticking::default()),
        Arc::new(AtomicBool::new(false)),
    )
}
