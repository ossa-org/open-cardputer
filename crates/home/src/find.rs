//! Finding the portal without mDNS, since a portal in a container cannot announce itself: every
//! address of the own /24 network is asked on one port, a few at a time, with a hello. The port is
//! the usual one, or for a home that is already paired the one it was paired on. A host answers only
//! when it is a portal: it has a home key and signed the nonce, and the leaf of the connection is in
//! the list that it signed. Only private addresses are asked.

use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, Builder};
use std::time::Duration;

use crate::crypto::HomeKey;
use crate::link::{Env, Target};
use crate::ports::Within;

const CONNECT: Within = Within {
    reach: Duration::from_millis(400),
    all: Duration::from_millis(4000),
};
const ANSWER: u64 = 3000;

/// A portal that answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub target: Target,
    pub home: HomeKey,
}

/// Whether the client may ask an address: only those of a private network.
pub(crate) fn asked(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local()
}

fn probe(env: &Env, host: Ipv4Addr, port: u16) -> Option<Found> {
    let target = Target {
        host: host.to_string(),
        port,
    };
    let mut link = env.open_within(&target, CONNECT, ANSWER).ok()?;
    let hello = link.hello(env, None).ok()?;
    Some(Found {
        target,
        home: hello.home,
    })
}

/// Asks the network of `own` on `port`, and stops early when `cancelled` says so, or when a portal
/// was found that is `enough`. When there is no memory for a thread of its own, the calling thread
/// asks.
pub(crate) fn search(
    env: &Env,
    own: Ipv4Addr,
    port: u16,
    enough: &(dyn Fn(&Found) -> bool + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Vec<Found> {
    if !asked(own) {
        return Vec::new();
    }
    let [a, b, c, _] = own.octets();
    let next = AtomicUsize::new(1);
    let found = Mutex::new(Vec::new());
    let done = AtomicBool::new(false);
    let work = || {
        loop {
            let last = next.fetch_add(1, Ordering::SeqCst);
            if last > 254 || done.load(Ordering::SeqCst) || cancelled() {
                break;
            }
            let host = Ipv4Addr::new(a, b, c, last as u8);
            if host == own {
                continue;
            }
            if let Some(one) = probe(env, host, port) {
                done.fetch_or(enough(&one), Ordering::SeqCst);
                if let Ok(mut list) = found.lock() {
                    list.push(one);
                }
            }
        }
    };
    thread::scope(|scope| {
        let mut started = 0;
        for number in 0..env.config.parallel.max(1) {
            let thread = Builder::new()
                .name(format!("home-search-{number}"))
                .stack_size(env.config.search_stack)
                .spawn_scoped(scope, work);
            started += usize::from(thread.is_ok());
        }
        if started == 0 {
            work();
        }
    });
    let mut list = found.into_inner().unwrap_or_default();
    list.sort_by(|x, y| x.target.host.cmp(&y.target.host));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_addresses_are_asked() {
        for yes in [
            "10.1.2.3",
            "172.16.0.5",
            "172.31.255.1",
            "192.168.0.9",
            "169.254.3.4",
        ] {
            assert!(asked(yes.parse().expect("an address")), "{yes}");
        }
        for no in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "1.1.1.1",
            "192.169.0.1",
        ] {
            assert!(!asked(no.parse().expect("an address")), "{no}");
        }
    }
}
