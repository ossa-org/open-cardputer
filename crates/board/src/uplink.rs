//! What the client is told about the Wi-Fi. The client wants `online` with the address of the
//! device when the link has one, `online` again when the address is another, and `offline` when
//! the link is gone. The radio thread looks at the link every few moments and asks this what
//! changed, so the order is the same for a first join, a lost link that comes back, and a new
//! address from the router.

use std::net::Ipv4Addr;

/// What the client has to be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Online(Ipv4Addr),
    Offline,
}

/// The last address that the client was told.
#[derive(Debug, Default)]
pub struct Uplink {
    told: Option<Ipv4Addr>,
}

impl Uplink {
    pub fn new() -> Self {
        Self::default()
    }

    /// The address of the device now, or none when the link is down. An address of zeros is none:
    /// a link that is up but has no lease yet is not online.
    pub fn observe(&mut self, now: Option<Ipv4Addr>) -> Option<Change> {
        let now = now.filter(|address| !address.is_unspecified());
        if now == self.told {
            return None;
        }
        self.told = now;
        Some(match now {
            Some(address) => Change::Online(address),
            None => Change::Offline,
        })
    }

    /// The address that the client was told, if the link is up.
    pub fn address(&self) -> Option<Ipv4Addr> {
        self.told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(last: u8) -> Option<Ipv4Addr> {
        Some(Ipv4Addr::new(192, 168, 1, last))
    }

    #[test]
    fn the_client_hears_online_a_new_address_and_offline_in_order() {
        let mut uplink = Uplink::new();
        let mut told = Vec::new();
        for now in [
            None,
            Some(Ipv4Addr::UNSPECIFIED),
            address(20),
            address(20),
            address(31),
            None,
            None,
            address(31),
        ] {
            told.extend(uplink.observe(now));
        }
        assert_eq!(
            told,
            [
                Change::Online(Ipv4Addr::new(192, 168, 1, 20)),
                Change::Online(Ipv4Addr::new(192, 168, 1, 31)),
                Change::Offline,
                Change::Online(Ipv4Addr::new(192, 168, 1, 31)),
            ]
        );
    }

    #[test]
    fn a_link_without_a_lease_is_not_online() {
        let mut uplink = Uplink::new();
        assert_eq!(uplink.observe(Some(Ipv4Addr::UNSPECIFIED)), None);
        assert_eq!(uplink.address(), None);
        assert_eq!(
            uplink.observe(address(5)),
            Some(Change::Online(Ipv4Addr::new(192, 168, 1, 5)))
        );
        assert_eq!(uplink.address(), address(5));
        assert_eq!(
            uplink.observe(Some(Ipv4Addr::UNSPECIFIED)),
            Some(Change::Offline)
        );
    }
}
