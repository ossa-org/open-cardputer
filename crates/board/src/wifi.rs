//! The list of networks that a scan finds, as the face wants it: one line for each name, the
//! strongest first, hidden ones left out.

use open_cardputer_face::Network;

pub const MAX_NETWORKS: usize = 20;

/// A network as a scan reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub rssi: i8,
    pub secured: bool,
}

/// Percent of signal for a level in dBm: -50 and above is full and -100 and below is nothing.
pub fn strength(rssi: i8) -> u8 {
    ((i32::from(rssi) + 100) * 2).clamp(0, 100) as u8
}

/// How a saved network is asked to be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    Open,
    Protected,
}

/// A network that was saved with a password is joined only as a protected one, so that an open
/// access point with the same name is never taken for it, now or after a restart.
pub fn auth_for(password: &str) -> Auth {
    if password.is_empty() {
        Auth::Open
    } else {
        Auth::Protected
    }
}

/// Sorts a scan for the screen. A name is protected when any access point of that name is, so an
/// open twin with a stronger signal does not make the network look open.
pub fn rank(found: Vec<Found>) -> Vec<Network> {
    let mut best: Vec<Found> = Vec::new();
    for net in found {
        if net.name.trim().is_empty() {
            continue;
        }
        match best.iter_mut().find(|known| known.name == net.name) {
            Some(known) => {
                let secured = known.secured || net.secured;
                if net.rssi > known.rssi {
                    *known = net;
                }
                known.secured = secured;
            }
            None => best.push(net),
        }
    }
    best.sort_by(|a, b| b.rssi.cmp(&a.rssi).then_with(|| a.name.cmp(&b.name)));
    best.truncate(MAX_NETWORKS);
    best.into_iter()
        .map(|net| Network {
            strength: strength(net.rssi),
            name: net.name,
            secured: net.secured,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str, rssi: i8, secured: bool) -> Found {
        Found {
            name: name.to_owned(),
            rssi,
            secured,
        }
    }

    #[test]
    fn an_open_twin_does_not_make_a_protected_network_open_in_either_order() {
        for (open, protected) in [(-40, -70), (-70, -40)] {
            for flip in [false, true] {
                let mut scan = vec![found("Dom", open, false), found("Dom", protected, true)];
                if flip {
                    scan.reverse();
                }
                let list = rank(scan);
                assert_eq!(list.len(), 1);
                assert!(
                    list[0].secured,
                    "open {open} protected {protected} flip {flip}"
                );
                assert_eq!(list[0].strength, strength(open.max(protected)));
            }
        }
        assert!(!rank(vec![found("Cafe", -50, false), found("Cafe", -60, false)])[0].secured);
    }

    #[test]
    fn a_saved_password_is_never_joined_as_open() {
        assert_eq!(auth_for("secret"), Auth::Protected);
        assert_eq!(auth_for(" "), Auth::Protected);
        assert_eq!(auth_for(""), Auth::Open);
    }

    #[test]
    fn strength_is_a_percent() {
        assert_eq!(strength(-30), 100);
        assert_eq!(strength(-50), 100);
        assert_eq!(strength(-75), 50);
        assert_eq!(strength(-100), 0);
        assert_eq!(strength(-120), 0);
    }

    #[test]
    fn the_strongest_comes_first_and_a_name_is_listed_once_with_its_best_signal() {
        let list = rank(vec![
            found("Dom", -80, true),
            found("Gość", -60, false),
            found("Dom", -55, true),
            found("Dom", -90, true),
        ]);
        let names: Vec<_> = list.iter().map(|n| (n.name.as_str(), n.strength)).collect();
        assert_eq!(names, [("Dom", 90), ("Gość", 80)]);
        assert!(list[0].secured && !list[1].secured);
    }

    #[test]
    fn hidden_networks_are_left_out_and_equal_signals_go_by_name() {
        let list = rank(vec![
            found("", -40, true),
            found("  ", -40, true),
            found("b", -70, true),
            found("a", -70, true),
        ]);
        let names: Vec<_> = list.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
    }

    #[test]
    fn the_list_is_cut_to_what_a_person_can_scroll() {
        let many: Vec<_> = (0..60)
            .map(|i| found(&format!("net{i:02}"), -90 + (i % 40) as i8, true))
            .collect();
        assert_eq!(rank(many).len(), MAX_NETWORKS);
        assert!(rank(Vec::new()).is_empty());
    }
}
