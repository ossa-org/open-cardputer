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

/// Sorts a scan for the screen.
pub fn rank(found: Vec<Found>) -> Vec<Network> {
    let mut best: Vec<Found> = Vec::new();
    for net in found {
        if net.name.trim().is_empty() {
            continue;
        }
        match best.iter_mut().find(|known| known.name == net.name) {
            Some(known) if net.rssi > known.rssi => *known = net,
            Some(_) => {}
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
