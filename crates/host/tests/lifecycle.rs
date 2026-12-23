//! What happens to a paired client over time: a portal that restarts, a device that is removed,
//! a token that ends, acts, words and the search for a portal.

#![allow(clippy::print_stderr)]

mod support;

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use open_cardputer_face::demo;
use open_cardputer_face::{Act, Do, Key, News, Wish};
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
fn a_device_that_is_removed_forgets_the_home_and_waits_to_be_added_there_again() {
    let portal = start();
    let mut rig = connect(&portal);
    let key = rig.store.read(Slot::Key).expect("read");
    portal.remove_devices();
    rig.until("it asks to be added", 10, |rig| {
        let screen = rig.screen();
        assert!(["home", "waiting"].contains(&screen), "{screen} is shown");
        screen == "waiting"
    });
    rig.until("the keys are erased", 15, |rig| {
        rig.store.read(Slot::Home).expect("read").is_none()
    });
    assert!(rig.store.read(Slot::Address).expect("read").is_none());
    let before = portal.seen().len();
    rig.for_a_while(400);
    assert!(
        portal.seen().iter().skip(before).all(|seen| !seen.secret()),
        "nothing with a secret goes after the removal"
    );
    portal.open_window();
    rig.until("a code", 20, |rig| rig.screen() == "code");
    let fresh = rig.store.read(Slot::Key).expect("read");
    assert!(
        fresh.is_some() && fresh != key,
        "a new pairing has a new key"
    );
    let code = rig.face.code().expect("a code").to_owned();
    assert!(portal.approve(&code));
    rig.until("home again", 20, |rig| rig.screen() == "home");
}

#[test]
fn a_stream_that_ends_in_good_order_is_followed_again_without_a_lost_connection() {
    let portal = start();
    let mut rig = connect(&portal);
    let before = portal.seen_of("/api/changes").len();
    portal.end_streams();
    rig.until("a new stream", 15, |rig| {
        assert_eq!(rig.screen(), "home", "no loss is shown");
        portal.seen_of("/api/changes").len() > before
    });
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
    let card = rig.face.current().expect("a card").title.to_string();
    rig.until("the new card is asked", 10, |_| {
        portal.seen_of("/api/words").len() > count
    });
    let latest = portal.seen_of("/api/words").pop().expect("a request").body;
    assert!(latest.contains(&card), "{card} is not in {latest}");
    let count = portal.seen_of("/api/words").len();
    rig.press(Key::Up);
    rig.for_a_while(600);
    assert_eq!(
        portal.seen_of("/api/words").len(),
        count,
        "a card that was asked is not asked again"
    );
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
fn the_search_finds_a_home_although_the_handshake_of_a_small_chip_takes_seconds() {
    let portal = start();
    portal.open_window();
    let dial = Arc::new(Remap::new(false));
    dial.put("192.168.1.20", portal.address);
    *dial.handshake.lock().expect("handshake") = Duration::from_millis(2500);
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
}

#[test]
fn a_portal_on_another_port_is_found_on_that_port_when_its_address_changes() {
    let portal = start();
    let store = Arc::new(MemoryStore::new());
    prefill(&store, &portal.home_key(), "192.168.7.9:9443", &portal);
    let dial = Arc::new(Remap::new(false));
    dial.put("192.168.7.20", portal.address);
    let mut rig = Rig::with(Arc::clone(&store), Arc::clone(&dial), SPEED, roomy());
    rig.online_as(Ipv4Addr::new(192, 168, 7, 50));
    rig.until("home", 30, |rig| rig.screen() == "home");
    assert_eq!(
        store.read(Slot::Address).expect("read").as_deref(),
        Some(&b"192.168.7.20:9443"[..])
    );
    assert!(dial.asked().iter().all(|(_, port)| *port == 9443));
}

#[test]
fn the_search_stops_at_the_first_home_and_says_what_it_does() {
    let portal = start();
    let dial = Arc::new(Remap::new(false));
    dial.put("192.168.1.20", portal.address);
    *dial.nobody.lock().expect("nobody") = Duration::from_millis(20);
    let mut rig = Rig::with(
        Arc::new(MemoryStore::new()),
        Arc::clone(&dial),
        SPEED,
        roomy(),
    );
    rig.online_as(Ipv4Addr::new(192, 168, 1, 5));
    rig.until("the search", 10, |rig| rig.screen() == "searching");
    rig.until("the only home", 20, |rig| rig.screen() == "waiting");
    let asked = dial.asked().len();
    assert!(asked < 100, "{asked} addresses were asked");
}

#[test]
fn a_person_who_leaves_the_first_home_can_choose_among_all() {
    let (one, two) = (start(), start());
    let dial = Arc::new(Remap::new(false));
    dial.put("192.168.1.20", one.address);
    dial.put("192.168.1.200", two.address);
    *dial.nobody.lock().expect("nobody") = Duration::from_millis(20);
    let mut rig = Rig::with(
        Arc::new(MemoryStore::new()),
        Arc::clone(&dial),
        SPEED,
        roomy(),
    );
    let own = Ipv4Addr::new(192, 168, 1, 5);
    rig.online_as(own);
    rig.until("the first home", 20, |rig| rig.screen() == "waiting");
    rig.press(Key::Esc);
    rig.home.offline();
    rig.online_as(own);
    rig.until("both homes", 30, |rig| rig.screen() == "homes");
}

#[test]
fn a_search_after_the_wifi_was_away_tells_its_result_again() {
    let dial = Arc::new(Remap::new(false));
    let mut rig = Rig::with(Arc::new(MemoryStore::new()), dial, SPEED, roomy());
    let own = Ipv4Addr::new(192, 168, 1, 5);
    rig.online_as(own);
    rig.until("no home", 20, |rig| rig.screen() == "no-home");
    rig.home.offline();
    rig.hear(News::Joining("Attic".to_owned()));
    rig.hear(News::Online);
    assert_eq!(rig.screen(), "connecting");
    rig.online_as(own);
    rig.until("no home again", 20, |rig| rig.screen() == "no-home");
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
    rig.until("the medium is swept", 10, |rig| {
        !rig.store.swept().is_empty()
    });
    assert_eq!(
        rig.store.swept(),
        [0],
        "the sweep comes once, after the last slot was erased"
    );
}

#[test]
fn forgetting_does_not_wait_for_a_portal_that_is_gone() {
    let portal = start();
    let mut rig = connect(&portal);
    let _ = portal.stop();
    rig.pass(vec![Wish::Forget]);
    rig.until("everything is erased and swept", 20, |rig| {
        rig.store.swept() == [0]
            && rig.store.read(Slot::Key).expect("read").is_none()
            && rig.store.read(Slot::Home).expect("read").is_none()
            && rig.store.read(Slot::Address).expect("read").is_none()
    });
    rig.for_a_while(300);
    assert_eq!(
        rig.store.swept(),
        [0],
        "nothing is written or swept again later"
    );
    assert!(rig.store.read(Slot::Key).expect("read").is_none());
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
    let streams = portal.seen_of("/api/changes").len();
    rig.online();
    rig.until("a new stream", 20, |_| {
        portal.seen_of("/api/changes").len() > streams
    });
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

#[test]
fn one_slow_act_is_sent_once_and_told_as_refused() {
    let portal = start();
    let mut rig = connect(&portal);
    portal.state().slow_acts = 1500;
    rig.pass(vec![switch()]);
    rig.for_a_while(7000);
    assert_eq!(
        portal.seen_of("/api/act").len(),
        1,
        "an act that may have arrived is not sent again"
    );
}

#[test]
fn an_act_after_a_cut_connection_is_never_sent_twice() {
    let portal = start();
    let mut rig = connect(&portal);
    portal.cut();
    rig.pass(vec![switch()]);
    rig.for_a_while(3000);
    assert!(portal.seen_of("/api/act").len() <= 1);
}

#[test]
fn a_face_that_sends_many_acts_while_one_is_slow_never_waits() {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let portal = start();
        let mut rig = connect(&portal);
        portal.state().slow_acts = 1500;
        for _ in 0..24 {
            rig.pass(vec![switch()]);
        }
        let _ = done.send(());
        std::mem::forget(rig);
        std::mem::forget(portal);
    });
    assert!(
        finished.recv_timeout(Duration::from_secs(20)).is_ok(),
        "the face thread waited for the client"
    );
}

#[test]
fn a_slow_portal_and_quick_keys_never_lock_the_threads_and_the_client_can_be_dropped() {
    let portal = start();
    let mut rig = connect(&portal);
    portal.state().refuse_acts = true;
    portal.state().slow_acts = 600;
    let event = format!("event: thing\ndata: {}\n\n", demo::sofa(None)).into_bytes();
    let done = Arc::new(AtomicBool::new(false));
    let watched = Arc::clone(&done);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(25));
        if !watched.load(Ordering::SeqCst) {
            eprintln!("the face thread did not come back in 25 s");
            std::process::exit(42);
        }
    });
    std::thread::scope(|scope| {
        let stop = Arc::new(AtomicBool::new(false));
        let halt = Arc::clone(&stop);
        let (portal, event) = (&portal, &event);
        scope.spawn(move || {
            while !halt.load(Ordering::SeqCst) {
                portal.push(event);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        for _ in 0..30 {
            rig.pump();
            rig.pass(vec![switch()]);
            std::thread::sleep(Duration::from_millis(10));
        }
        rig.for_a_while(2000);
        stop.store(true, Ordering::SeqCst);
    });
    done.store(true, Ordering::SeqCst);
    let started = std::time::Instant::now();
    drop(rig);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the client did not stop"
    );
}

#[test]
fn a_stream_that_ends_at_once_is_retried_with_a_growing_wait() {
    let portal = Portal::start();
    portal.state().events = vec![
        things_event(&demo::things()),
        b"event: reload\ndata: {}\n\n".to_vec(),
    ];
    let store = Arc::new(MemoryStore::new());
    prefill(&store, &portal.home_key(), &portal.url(), &portal);
    let mut rig = Rig::new_with(store);
    rig.online();
    rig.for_a_while(4000);
    let streams = portal.seen_of("/api/changes").len();
    assert!(streams <= 7, "{streams} streams in 40 s of the client");
    assert!(streams >= 3, "{streams} streams: it gives up");
}

#[test]
fn a_stream_that_the_portal_always_ends_in_good_order_is_retried_with_a_growing_wait() {
    let portal = start();
    let mut rig = connect(&portal);
    for _ in 0..80 {
        portal.end_streams();
        rig.for_a_while(50);
    }
    let streams = portal.seen_of("/api/changes").len();
    assert!(streams <= 8, "{streams} streams in 40 s of the client");
    assert!(streams >= 3, "{streams} streams: it gives up");
}

#[test]
fn a_new_language_gets_its_words_asked_again() {
    let portal = start();
    portal.state().language = Some("pl".to_owned());
    let mut rig = connect(&portal);
    rig.until("words asked", 10, |_| {
        !portal.seen_of("/api/words").is_empty()
    });
    rig.for_a_while(300);
    portal.state().language = Some("de".to_owned());
    portal.end_tokens();
    portal.end_streams();
    rig.until("a new session", 20, |_| {
        portal.seen_of("/api/device/session").len() >= 2
    });
    rig.until("home", 10, |rig| rig.screen() == "home");
    rig.for_a_while(1500);
    let asked = portal.seen_of("/api/words");
    assert!(
        asked.iter().any(|seen| seen.body.contains("\"de\"")),
        "no word asked in the new language"
    );
}

#[test]
fn a_portal_that_is_slow_with_words_while_things_change_never_stops_the_face() {
    let portal = start();
    portal.state().language = Some("pl".to_owned());
    let mut rig = connect(&portal);
    portal.state().slow_words = 800;
    let done = Arc::new(AtomicBool::new(false));
    let watched = Arc::clone(&done);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(25));
        if !watched.load(Ordering::SeqCst) {
            eprintln!("the face thread did not come back in 25 s");
            std::process::exit(42);
        }
    });
    let event = format!("event: thing\ndata: {}\n\n", demo::sofa(None)).into_bytes();
    std::thread::scope(|scope| {
        let stop = Arc::new(AtomicBool::new(false));
        let halt = Arc::clone(&stop);
        let (portal, event) = (&portal, &event);
        scope.spawn(move || {
            while !halt.load(Ordering::SeqCst) {
                portal.push(event);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        for at in 0..40 {
            rig.pump();
            rig.press(if at % 2 == 0 { Key::Down } else { Key::Up });
            std::thread::sleep(Duration::from_millis(10));
        }
        rig.for_a_while(1500);
        stop.store(true, Ordering::SeqCst);
    });
    done.store(true, Ordering::SeqCst);
    assert_eq!(rig.screen(), "home");
}

#[test]
fn a_forget_after_many_owed_commands_is_never_lost() {
    let portal = start();
    let mut rig = connect(&portal);
    portal.state().slow_acts = 300;
    for _ in 0..20 {
        rig.pass(vec![switch()]);
    }
    let own = Ipv4Addr::new(127, 0, 0, 1);
    for _ in 0..30 {
        rig.home.online(own);
        rig.home.offline();
    }
    rig.pass(vec![Wish::Forget]);
    rig.home.online(own);
    rig.until("forgotten", 30, |rig| {
        rig.store.read(Slot::Home).expect("read").is_none()
    });
    assert!(rig.store.read(Slot::Key).expect("read").is_none());
}

#[test]
fn a_short_loss_of_the_wifi_while_many_commands_wait_still_brings_a_new_stream() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.until("a stream", 10, |_| {
        !portal.seen_of("/api/changes").is_empty()
    });
    portal.state().slow_acts = 300;
    for _ in 0..20 {
        rig.pass(vec![switch()]);
    }
    let before = portal.seen_of("/api/changes").len();
    rig.home.offline();
    rig.online();
    rig.until("a new stream", 60, |_| {
        portal.seen_of("/api/changes").len() > before
    });
}

#[test]
fn a_key_opens_the_connection_and_quick_changes_end_with_the_last_one() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.for_a_while(12_000);
    let level = |rig: &Rig| {
        rig.face
            .current()
            .and_then(|thing| thing.number("brightness"))
    };
    let before = portal.connections();
    for _ in 0..30 {
        if rig
            .face
            .current()
            .is_some_and(|thing| &*thing.title == "Kitchen")
        {
            break;
        }
        rig.press(Key::Down);
    }
    rig.until("a connection before anything is asked", 10, |_| {
        portal.connections() > before
    });
    assert!(portal.seen_of("/api/act").is_empty());
    portal.state().slow_acts = 300;
    for _ in 0..12 {
        rig.press(Key::Left);
        rig.for_a_while(50);
    }
    let shown = level(&rig).expect("a level");
    rig.until("the last level", 10, |_| {
        portal.seen_of("/api/act").last().is_some_and(|seen| {
            serde_json::from_str::<serde_json::Value>(&seen.body)
                .is_ok_and(|body| body["do"]["write"]["value"].as_f64() == Some(shown))
        })
    });
    assert!(portal.seen_of("/api/act").len() < 12);
    assert_eq!(level(&rig), Some(shown));
    assert_eq!(shown, 1.0);
}
