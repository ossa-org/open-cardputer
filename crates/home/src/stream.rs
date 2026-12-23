//! The thread of the stream: one connection that follows `/api/changes` and tells the face side
//! what it reads. It has the second of the two connections of the client.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use open_cardputer_face::Told;

use crate::crypto::HomeKey;
use crate::events::{self, Body, Sink};
use crate::http::Fail;
use crate::link::{Env, Target, Trouble};
use crate::runtime::{Heard, Inbox};

const QUIET: u64 = 45_000;

/// Where to follow and with what.
pub(crate) struct Follow {
    pub target: Target,
    pub token: String,
    pub home: HomeKey,
    pub epoch: u64,
}

/// The last order to follow. A newer order replaces an older one that was not taken, so the thread
/// of requests never waits for the thread of the stream.
#[derive(Default)]
pub(crate) struct Orders {
    slot: Mutex<Option<Follow>>,
    wake: Condvar,
}

impl Orders {
    pub fn put(&self, follow: Follow) {
        if let Ok(mut slot) = self.slot.lock() {
            *slot = Some(follow);
            self.wake.notify_one();
        }
    }

    fn wait(&self, milliseconds: u64) -> Option<Follow> {
        let mut slot = self.slot.lock().ok()?;
        if slot.is_none() {
            slot = self
                .wake
                .wait_timeout(slot, Duration::from_millis(milliseconds))
                .ok()?
                .0;
        }
        slot.take()
    }
}

/// Sends to a thread that may be slow, and gives up when the client stops or the other side is
/// gone. The thread that sends waits only for the one it sends to, never for ever.
pub(crate) fn push<T>(to: &SyncSender<T>, mut item: T, stop: &AtomicBool) -> Result<(), Fail> {
    loop {
        match to.try_send(item) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Disconnected(_)) => return Err(Fail::Stopped),
            Err(TrySendError::Full(back)) => {
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err(Fail::Stopped);
                }
                item = back;
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

/// How a stream ended. `Ended` is an end that the portal made in good order, as it does when the token
/// ran out or the device was removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    Ended,
    Unauthorized,
    Failed,
    Stranger,
}

/// A stream that ended, and which one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ended {
    pub epoch: u64,
    pub why: Why,
}

/// The thread of the stream. Run it on a thread of its own with [`Stream::run`].
pub struct Stream {
    env: Env,
    follows: Arc<Orders>,
    report: SyncSender<Inbox>,
    told: SyncSender<Heard>,
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Stream")
    }
}

struct Tell<'a>(&'a SyncSender<Heard>, &'a AtomicBool);

impl Tell<'_> {
    fn say(&self, heard: Heard) -> Result<(), Fail> {
        push(self.0, heard, self.1)
    }
}

impl Sink for Tell<'_> {
    fn begin(&mut self) -> Result<(), Fail> {
        self.say(Heard::Begin)
    }
    fn item(&mut self, told: Told) -> Result<(), Fail> {
        self.say(Heard::Item(told))
    }
    fn end(&mut self) -> Result<(), Fail> {
        self.say(Heard::End)
    }
    fn abort(&mut self) {
        let _ = self.say(Heard::Abort);
    }
    fn thing(&mut self, told: Told) -> Result<(), Fail> {
        self.say(Heard::Thing(told))
    }
    fn gone(&mut self, plugin: String, thing: String) -> Result<(), Fail> {
        self.say(Heard::Gone { plugin, thing })
    }
}

impl Stream {
    pub(crate) fn new(
        env: Env,
        follows: Arc<Orders>,
        report: SyncSender<Inbox>,
        told: SyncSender<Heard>,
    ) -> Self {
        Self {
            env,
            follows,
            report,
            told,
        }
    }

    /// Follows what the thread of requests says to follow, until the [`crate::Home`] is dropped.
    pub fn run(self) {
        loop {
            if self.env.stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let Some(follow) = self.follows.wait(200) else {
                continue;
            };
            if follow.epoch != self.env.epoch() {
                continue;
            }
            let why = self.stream(&follow);
            if self.env.stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            if let Some(why) = why {
                let ended = Ended {
                    epoch: follow.epoch,
                    why,
                };
                if push(&self.report, Inbox::Stream(ended), &self.env.stop).is_err() {
                    return;
                }
            }
        }
    }

    fn stream(&self, follow: &Follow) -> Option<Why> {
        let env = &self.env;
        let mut link = match env.open(&follow.target) {
            Ok(link) => link,
            Err(_) => return Some(Why::Failed),
        };
        match link.vouch(env, &follow.home) {
            Ok(()) => {}
            Err(Trouble::Stranger) => return Some(Why::Stranger),
            Err(Trouble::Net(Fail::Stopped)) => return None,
            Err(_) => return Some(Why::Failed),
        }
        if follow.epoch != env.epoch() {
            return None;
        }
        let why = match link.follow(env, &follow.token) {
            Ok(_) => {
                link.watch(QUIET, env, follow.epoch);
                let mut sink = Tell(&self.told, &self.env.stop);
                let result = link.read_events(&mut sink);
                match result {
                    Fail::Stopped => return None,
                    Fail::Closed if link.reusable() => Why::Ended,
                    _ => Why::Failed,
                }
            }
            Err(Trouble::Unauthorized) => Why::Unauthorized,
            Err(Trouble::Net(Fail::Stopped)) => return None,
            Err(_) => Why::Failed,
        };
        Some(why)
    }
}

impl crate::link::Link {
    /// Reads the events of the stream until it fails, and says how.
    pub(crate) fn read_events(&mut self, sink: &mut dyn Sink) -> Fail {
        let http = self.body();
        events::follow(&mut Body::new(http), sink)
    }
}
