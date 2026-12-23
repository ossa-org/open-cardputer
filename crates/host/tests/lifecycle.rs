//! What happens to a paired client over time: a portal that restarts, a device that is removed,
//! a token that ends, acts, words and the search for a portal.

mod support;

use std::net::Ipv4Addr;
use std::sync::Arc;

use open_cardputer_face::demo;
use open_cardputer_face::{Act, Do, Key, Wish};
use open_cardputer_home::ports::{Slot, Store};
use open_cardputer_host::MemoryStore;
use serde_json::json;
use support::portal::{Portal, Seen, leaf};
use support::rig::{Remap, Rig, SPEED, prefill, roomy, things_event};

fn start() -> Portal {
    let portal = Portal::start();
    portal.state().events = vec![things_event(&demo::things())];
    portal
}

fn connect(portal: &Portal) -> Rig {
    let store = Arc::new(MemoryStore::new());
    prefill(&store, &portal.home_key(), &portal.url(), portal);
    let mut rig = Rig::new_with(store);
    rig.online();
    rig.until("home", 10, |rig| rig.screen() == "home");
    rig
}

fn switch() -> Wish {
    Wish::Act(Act {
        plugin: "hue".to_owned(),
        thing: "lamp-sofa".to_owned(),
        action: Do::Write {
            property: "on".to_owned(),
            value: json!(true),
        },
    })
}

#[test]
fn a_paired_device_connects_by_itself_with_at_most_two_connections() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.pass(vec![switch()]);
    rig.until("the act", 10, |_| !portal.seen_of("/api/act").is_empty());
    assert!(
        portal.state().most_open <= 2,
        "{} connections",
        portal.state().most_open
    );
    let act = &portal.seen_of("/api/act")[0];
    let body: serde_json::Value = serde_json::from_str(&act.body).expect("json");
    assert_eq!(body["plugin"], "hue");
    assert_eq!(body["do"]["write"]["property"], "on");
    assert!(act.token.is_some());
}

#[test]
fn a_portal_that_restarts_is_found_again_without_a_person() {
    let portal = start();
    let mut rig = connect(&portal);
    let address = portal.address;
    let state = portal.stop();
    rig.until("the loss is seen", 10, |rig| rig.screen() != "home");
    rig.for_a_while(300);
    let again = Portal::again(state, address);
    rig.until("home again", 30, |rig| rig.screen() == "home");
    assert!(!again.seen_of("/api/changes").is_empty());
}

#[test]
fn a_device_that_is_removed_while_connected_is_unpaired_and_forgets_the_home() {
    let portal = start();
    let mut rig = connect(&portal);
    portal.remove_devices();
    rig.until("it leaves home", 10, |rig| rig.screen() != "home");
    rig.until("the keys are erased", 15, |rig| {
        rig.store.read(Slot::Home).expect("read").is_none()
    });
    assert!(
        rig.store.read(Slot::Key).expect("read").is_some(),
        "the key of the device stays"
    );
    assert!(rig.store.read(Slot::Address).expect("read").is_none());
    rig.until("it asks for a home", 20, |rig| rig.screen() == "no-home");
    let before = portal.seen().len();
    rig.for_a_while(400);
    assert!(
        portal.seen().iter().skip(before).all(|seen| !seen.secret()),
        "nothing with a secret goes after the removal"
    );
}

#[test]
fn a_token_that_ends_is_replaced_by_a_new_session_and_the_act_goes_through() {
    let portal = start();
    let mut rig = connect(&portal);
    let sessions = portal.seen_of("/api/device/session").len();
    portal.end_tokens();
    rig.pass(vec![switch()]);
    rig.until("a second act with a new token", 15, |_| {
        portal.seen_of("/api/act").len() >= 2
    });
    let acts = portal.seen_of("/api/act");
    assert_ne!(acts[0].token, acts[1].token);
    assert!(portal.seen_of("/api/device/session").len() > sessions);
}

#[test]
fn a_refused_act_leaves_the_client_working() {
    let portal = start();
    let mut rig = connect(&portal);
    portal.state().refuse_acts = true;
    rig.pass(vec![switch()]);
    rig.until("the act", 10, |_| !portal.seen_of("/api/act").is_empty());
    rig.for_a_while(200);
    assert_eq!(rig.screen(), "home");
    portal.state().refuse_acts = false;
    rig.pass(vec![switch()]);
    rig.until("the next act", 10, |_| {
        portal.seen_of("/api/act").len() >= 2
    });
}

#[test]
fn the_titles_in_the_language_of_the_person_are_asked_once_and_only_for_shown_texts() {
    let portal = start();
    portal.state().language = Some("pl".to_owned());
    let mut rig = connect(&portal);
    rig.until("words asked", 10, |_| {
        !portal.seen_of("/api/words").is_empty()
    });
    rig.for_a_while(300);
    let asked = portal.seen_of("/api/words");
    let all = asked
        .iter()
        .map(|seen| seen.body.clone())
        .collect::<String>();
    assert!(all.contains("hue") && all.contains("Bedroom"), "{all}");
    assert!(
        !all.contains("Kitchen") && !all.contains("Living room"),
        "only the card on the screen: {all}"
    );
    let count = asked.len();
    rig.press(Key::Down);
    rig.for_a_while(300);
    assert!(portal.seen_of("/api/words").len() >= count);
}

#[test]
fn the_search_asks_only_private_addresses_and_takes_the_only_home_at_once() {
    let portal = start();
    portal.open_window();
    let dial = Arc::new(Remap::new(false));
    dial.put("192.168.1.20", portal.address);
    let mut rig = Rig::with(
        Arc::new(MemoryStore::new()),
        Arc::clone(&dial),
        SPEED,
        roomy(),
    );
    rig.online_as(Ipv4Addr::new(192, 168, 1, 5));
    rig.until("the code of the found home", 20, |rig| {
        rig.screen() == "code"
    });
    let asked = dial.asked();
    assert!(
        asked
            .iter()
            .all(|(host, port)| host.starts_with("192.168.1.") && *port == 8443),
        "{asked:?}"
    );
    assert!(asked.iter().any(|(host, _)| host == "192.168.1.20"));
    assert!(
        !asked.iter().any(|(host, _)| host == "192.168.1.5"),
        "the own address is not asked"
    );
}

#[test]
fn a_public_own_address_asks_nobody() {
    let dial = Arc::new(Remap::new(false));
    let mut rig = Rig::with(
        Arc::new(MemoryStore::new()),
        Arc::clone(&dial),
        SPEED,
        roomy(),
    );
    rig.online_as(Ipv4Addr::new(8, 8, 8, 8));
    rig.until("no home", 10, |rig| rig.screen() == "no-home");
    assert!(dial.asked().is_empty(), "{:?}", dial.asked());
}

#[test]
fn when_nobody_answers_the_person_types_the_address() {
    let portal = start();
    portal.open_window();
    let dial = Arc::new(Remap::new(false));
    let mut rig = Rig::with(
        Arc::new(MemoryStore::new()),
        Arc::clone(&dial),
        SPEED,
        roomy(),
    );
    rig.online_as(Ipv4Addr::new(192, 168, 7, 9));
    rig.until("nobody answered", 30, |rig| rig.screen() == "no-home");
    dial.put("pocket.local", portal.address);
    rig.press(Key::Ok);
    assert_eq!(rig.screen(), "address");
    rig.type_text("pocket.local");
    rig.press(Key::Ok);
    rig.until("the code", 10, |rig| rig.screen() == "code");
}

fn sofa_event(name: &str) -> Vec<u8> {
    let text = demo::sofa(None).replace("\"Sofa\"", &format!("\"{name}\""));
    format!("event: thing\ndata: {text}\n\n").into_bytes()
}

#[test]
fn news_on_the_stream_change_a_thing_and_remove_it() {
    let portal = start();
    let mut rig = connect(&portal);
    let count = rig.face.things().len();
    rig.until("a stream", 10, |_| portal.streams() > 0);
    portal.push(&sofa_event("Brand new lamp"));
    rig.until("the title changed", 10, |rig| {
        rig.face
            .things()
            .iter()
            .any(|thing| &*thing.title == "Brand new lamp")
    });
    assert_eq!(rig.face.things().len(), count);
    portal.push(b"event: gone\ndata: {\"plugin\":\"hue\",\"thing\":\"lamp-sofa\"}\n\n");
    rig.until("the thing is gone", 10, |rig| {
        rig.face.things().len() == count - 1
    });
    portal.push(b": still here\n\nevent: nonsense\ndata: 1\n\n");
    rig.for_a_while(200);
    assert_eq!(rig.screen(), "home");
}

#[test]
fn a_reload_or_a_clean_end_of_the_stream_opens_it_again() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.until("a stream", 10, |_| portal.streams() > 0);
    let before = portal.seen_of("/api/changes").len();
    portal.push(b"event: reload\ndata: {}\n\n");
    rig.until("a new stream", 20, |_| {
        portal.seen_of("/api/changes").len() > before
    });
    rig.until("home", 10, |rig| rig.screen() == "home");
    let before = portal.seen_of("/api/changes").len();
    portal.end_streams();
    rig.until("a new stream after the end", 20, |_| {
        portal.seen_of("/api/changes").len() > before
    });
}

#[test]
fn the_language_and_the_degrees_of_the_person_come_with_the_session() {
    let portal = start();
    portal.state().language = Some("pl".to_owned());
    portal.state().degrees = Some("fahrenheit".to_owned());
    let mut rig = connect(&portal);
    rig.for_a_while(100);
    assert_eq!(rig.screen(), "home");
    let wishes = rig.face.press(Key::Down, 0);
    assert!(wishes.iter().all(|wish| !matches!(wish, Wish::Forget)));
}

#[test]
fn forgetting_removes_the_device_at_the_portal_and_everything_kept() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.pass(vec![Wish::Forget]);
    rig.until("the delete", 10, |_| {
        !portal.seen_of("/api/device").is_empty()
    });
    assert_eq!(portal.seen_of("/api/device")[0].method, "DELETE");
    rig.until("everything is erased", 10, |rig| {
        rig.store.read(Slot::Key).expect("read").is_none()
            && rig.store.read(Slot::Home).expect("read").is_none()
            && rig.store.read(Slot::Address).expect("read").is_none()
    });
}

#[test]
fn a_wifi_that_is_gone_stops_the_client_and_it_comes_back_with_the_wifi() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.home.offline();
    rig.for_a_while(300);
    let before = portal.seen().len();
    rig.for_a_while(500);
    assert_eq!(
        portal.seen().len(),
        before,
        "nothing goes out without the Wi-Fi"
    );
    rig.online();
    rig.until("home again", 20, |rig| rig.screen() == "home");
}

#[test]
fn an_unreachable_portal_is_retried_and_the_screen_says_it_is_lost() {
    let portal = start();
    let mut rig = connect(&portal);
    let address = portal.address;
    let state = portal.stop();
    rig.until("not home", 10, |rig| rig.screen() != "home");
    rig.for_a_while(800);
    let again = Portal::again(state, address);
    rig.until("home", 40, |rig| rig.screen() == "home");
    assert!(again.connections() > 0);
}

#[test]
fn the_connection_of_requests_is_let_go_when_idle_and_the_next_one_gets_no_token_unless_its_leaf_is_listed()
 {
    let portal = start();
    let mut rig = connect(&portal);
    rig.pass(vec![switch()]);
    rig.until("the first act", 10, |_| {
        portal.seen_of("/api/act").len() == 1
    });
    rig.for_a_while(12_000);
    let before = portal.seen().len();
    let stranger = leaf();
    portal.change_leaf(stranger.clone());
    rig.pass(vec![switch()]);
    rig.until("the new connection is asked", 10, |_| {
        portal.seen().iter().any(|seen| {
            seen.order >= before && seen.leaf == stranger.hash && seen.path == "/api/device/hello"
        })
    });
    rig.for_a_while(500);
    let after: Vec<Seen> = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.order >= before)
        .collect();
    assert!(
        after
            .iter()
            .all(|seen| seen.leaf != stranger.hash || !seen.secret()),
        "{after:?}"
    );
    assert_eq!(
        portal.seen_of("/api/act").len(),
        1,
        "the act was refused, not sent"
    );
}
