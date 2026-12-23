//! Each rule of Connections in `docs/devices.md`, played against a stub portal over real TLS 1.3.

mod support;

use std::sync::Arc;

use open_cardputer_face::demo;
use open_cardputer_face::{Act, Do, Key, News, Wish};
use open_cardputer_home::crypto::{self, DeviceKey};
use open_cardputer_home::ports::{Connection, Dial, Slot, Store};
use open_cardputer_host::{MemoryStore, Rustls};
use support::portal::{Leaf, Portal, Seen, leaf};
use support::rig::{Rig, SPEED, picture_of_code, prefill, roomy, things_event};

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
    rig
}

fn secrets_on(portal: &Portal, leaf: &Leaf) -> Vec<Seen> {
    portal
        .seen()
        .into_iter()
        .filter(|seen| seen.leaf == leaf.hash && seen.secret())
        .collect()
}

#[test]
fn a_certificate_that_changes_after_the_hello_gets_no_token_and_no_session() {
    let portal = start();
    let rogue = leaf();
    let honest = portal.state().leaf.clone();
    portal.state().switch_leaf_after_hellos = Some((1, rogue.clone()));
    let mut rig = connect(&portal);
    rig.until("the stream met the other certificate", 10, |_| {
        portal
            .seen()
            .iter()
            .any(|seen| seen.leaf == rogue.hash && seen.path == "/api/device/hello")
    });
    rig.for_a_while(400);
    assert!(
        secrets_on(&portal, &rogue).is_empty(),
        "{:?}",
        secrets_on(&portal, &rogue)
    );
    assert!(
        portal
            .seen()
            .iter()
            .all(|seen| seen.leaf != rogue.hash || seen.path == "/api/device/hello")
    );
    assert_ne!(rig.screen(), "home");
    portal.change_leaf(honest);
    rig.until("it is the home again", 15, |rig| rig.screen() == "home");
}

#[test]
fn a_renewed_certificate_is_not_trusted_on_a_connection_that_kept_the_old_one() {
    let portal = start();
    portal.state().seconds = 10;
    let mut rig = connect(&portal);
    rig.until("home", 10, |rig| rig.screen() == "home");
    let old = portal.state().leaf.clone();
    let new = leaf();
    let before = portal.seen().len();
    {
        let mut state = portal.state();
        state.list = vec![new.hash];
    }
    portal.change_leaf(new.clone());
    let renewed = |portal: &Portal| {
        portal.seen().iter().any(|seen| {
            seen.order >= before && seen.leaf == new.hash && seen.path == "/api/device/session"
        })
    };
    for _ in 0..200 {
        if renewed(&portal) {
            break;
        }
        rig.pass(vec![Wish::Act(Act {
            plugin: "hue".to_owned(),
            thing: "lamp-sofa".to_owned(),
            action: Do::Write {
                property: "on".to_owned(),
                value: serde_json::json!(true),
            },
        })]);
        rig.for_a_while(100);
    }
    assert!(
        renewed(&portal),
        "the session was renewed on the new certificate"
    );
    let all: Vec<Seen> = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.order >= before)
        .collect();
    let hello = all
        .iter()
        .find(|seen| seen.leaf == old.hash && seen.path == "/api/device/hello")
        .expect("the kept connection was asked for a hello first");
    let after: Vec<&Seen> = all.iter().filter(|seen| seen.order > hello.order).collect();
    assert!(
        after
            .iter()
            .all(|seen| seen.leaf != old.hash || !seen.secret()),
        "a secret went on the old certificate after the renewal: {after:?}"
    );
    rig.until("the stream follows on the new certificate", 15, |_| {
        portal.seen().iter().any(|seen| {
            seen.order >= before && seen.leaf == new.hash && seen.path == "/api/changes"
        })
    });
}

#[test]
fn a_home_with_another_key_is_shown_as_a_stranger_and_the_device_comes_back_when_the_home_does() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.until("home", 10, |rig| rig.screen() == "home");
    let before = portal.seen().len();
    let real = DeviceKey::from_bytes(&[0x22; 32]).expect("a key");
    portal.state().home = DeviceKey::from_bytes(&[0x33; 32]).expect("a key");
    portal.cut();
    rig.until("the person is told", 15, |rig| rig.screen() == "stranger");
    rig.for_a_while(600);
    let after: Vec<Seen> = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.order >= before)
        .collect();
    assert!(after.iter().all(|seen| !seen.secret()), "{after:?}");
    assert!(
        after
            .iter()
            .filter(|seen| seen.path == "/api/device/hello")
            .count()
            >= 2,
        "the device goes on trying"
    );
    assert!(
        rig.store.read(Slot::Home).expect("read").is_some(),
        "nothing kept is erased"
    );
    portal.state().home = real;
    rig.until("home again without a key", 30, |rig| rig.screen() == "home");
    assert!(rig.store.read(Slot::Home).expect("read").is_some());
}

#[test]
fn a_stranger_is_forgotten_when_the_person_says_so() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.until("home", 10, |rig| rig.screen() == "home");
    portal.state().home = DeviceKey::from_bytes(&[0x33; 32]).expect("a key");
    portal.cut();
    rig.until("the person is told", 15, |rig| rig.screen() == "stranger");
    rig.press(Key::Esc);
    rig.until("everything is forgotten", 5, |rig| {
        rig.store.read(Slot::Home).expect("read").is_none()
    });
    assert!(rig.store.read(Slot::Key).expect("read").is_none());
    assert!(rig.store.read(Slot::Address).expect("read").is_none());
}

#[test]
fn a_forged_answer_with_another_key_is_no_stranger_and_costs_nothing() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.until("home", 10, |rig| rig.screen() == "home");
    let before = portal.seen().len();
    let real = DeviceKey::from_bytes(&[0x22; 32]).expect("a key");
    {
        let mut state = portal.state();
        state.home = DeviceKey::from_bytes(&[0x33; 32]).expect("a key");
        state.signer = Some(DeviceKey::from_bytes(&[0x44; 32]).expect("a key"));
    }
    portal.cut();
    rig.for_a_while(1500);
    assert_ne!(
        rig.screen(),
        "stranger",
        "a signature that does not fit is no stranger"
    );
    let after: Vec<Seen> = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.order >= before)
        .collect();
    assert!(after.iter().all(|seen| !seen.secret()), "{after:?}");
    assert!(rig.store.read(Slot::Home).expect("read").is_some());
    {
        let mut state = portal.state();
        state.home = real;
        state.signer = None;
    }
    rig.until("home again without a key", 30, |rig| rig.screen() == "home");
}

#[test]
fn a_hello_with_a_bad_signature_gets_no_session_until_it_is_good() {
    let portal = start();
    portal.state().signer = Some(DeviceKey::from_bytes(&[0x44; 32]).expect("a key"));
    let mut rig = connect(&portal);
    rig.for_a_while(600);
    assert!(portal.seen_of("/api/device/session").is_empty());
    assert!(portal.seen().iter().all(|seen| !seen.secret()));
    assert_ne!(rig.screen(), "home");
    portal.state().signer = None;
    rig.until("home", 15, |rig| rig.screen() == "home");
}

#[test]
fn a_list_without_the_leaf_gets_no_ticket_when_pairing() {
    let portal = start();
    let other = leaf();
    portal.state().list = vec![other.hash];
    portal.open_window();
    let mut rig = Rig::new();
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    rig.until("the client gave up on this home", 15, |rig| {
        rig.screen() == "no-home"
    });
    let puts = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.method == "PUT")
        .count();
    assert_eq!(
        puts, 0,
        "the ticket must not go on a connection that was not checked"
    );
    assert!(portal.state().seen.iter().all(|seen| !seen.secret()));
}

#[test]
fn a_relay_that_shows_its_own_home_key_makes_a_code_that_the_real_home_does_not_know() {
    let real = start();
    let relay = Portal::start_with(
        leaf(),
        DeviceKey::from_bytes(&[0x33; 32]).expect("a key"),
        None,
    );
    relay.open_window();
    real.open_window();
    let mut rig = Rig::new();
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&relay.url());
    rig.press(Key::Ok);
    rig.until("the code", 10, |rig| rig.screen() == "code");
    let shown = rig.picture();
    let code = relay.waiting_code().expect("the relay has a request");
    let spaced = format!("{} {}", &code[..3], &code[3..]);
    assert!(
        shown == picture_of_code(&spaced),
        "the device shows the code of the home that it talked to"
    );
    assert!(
        !real.approve(&code),
        "the real home does not know a request with this code"
    );
    assert!(real.waiting_code().is_none());
    assert_ne!(real.home_key(), relay.home_key());
    let key = DeviceKey::from_bytes(&[0x11; 32]).expect("a key").public();
    let nonce = "ab".repeat(32);
    let on_real = crypto::code(&key, &real.home_key(), &nonce, &"cd".repeat(32));
    let on_relay = crypto::code(&key, &relay.home_key(), &nonce, &"cd".repeat(32));
    assert_ne!(on_real, on_relay);
}

#[test]
fn the_code_on_the_screen_is_the_code_the_home_computes_when_nobody_is_in_the_middle() {
    let portal = start();
    portal.open_window();
    let mut rig = Rig::new();
    pair_until_code(&mut rig, &portal);
    let code = portal.waiting_code().expect("waiting");
    let spaced = format!("{} {}", &code[..3], &code[3..]);
    assert!(rig.picture() == picture_of_code(&spaced));
}

fn pair_until_code(rig: &mut Rig, portal: &Portal) {
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    rig.until("the code", 10, |rig| rig.screen() == "code");
}

#[derive(Debug)]
struct Trusting(Rustls);

struct Sure(Box<dyn Connection>);

impl std::io::Read for Sure {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(bytes)
    }
}

impl std::io::Write for Sure {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl Connection for Sure {
    fn leaf(&self) -> [u8; 32] {
        self.0.leaf()
    }

    fn trusted(&self) -> bool {
        true
    }

    fn limit(&mut self, wait: std::time::Duration) -> std::io::Result<()> {
        self.0.limit(wait)
    }
}

impl Dial for Trusting {
    fn connect(
        &self,
        host: &str,
        port: u16,
        within: open_cardputer_home::ports::Within,
    ) -> std::io::Result<Box<dyn Connection>> {
        Ok(Box::new(Sure(self.0.connect(host, port, within)?)))
    }
}

#[test]
fn a_leaf_that_the_platform_trusts_for_the_name_needs_no_list() {
    let portal = start();
    portal.state().list = vec![leaf().hash];
    let store = Arc::new(MemoryStore::new());
    prefill(&store, &portal.home_key(), &portal.url(), &portal);
    let dial: Arc<dyn Dial> = Arc::new(Trusting(Rustls::new()));
    let mut rig = Rig::with_dial(store, dial, None, SPEED, roomy());
    rig.online();
    rig.until("home", 10, |rig| rig.screen() == "home");
    let _ = News::Lost;
}

fn revealed_and_committed(portal: &Portal) -> (Vec<(String, String)>, Vec<String>) {
    let value = |body: &str, name: &str| {
        serde_json::from_str::<serde_json::Value>(body).expect("json")[name]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    let seen = portal.seen();
    let joins = seen
        .iter()
        .filter(|seen| seen.method == "PUT" && seen.path == "/api/device/pair")
        .map(|seen| (value(&seen.body, "key"), value(&seen.body, "nonce")))
        .collect();
    let commitments = seen
        .iter()
        .filter(|seen| seen.method == "POST" && seen.path == "/api/device/pair")
        .map(|seen| value(&seen.body, "commitment"))
        .collect();
    (joins, commitments)
}

#[test]
fn a_nonce_that_left_in_a_join_opens_no_other_commitment_whatever_made_the_device_try_again() {
    for refusals in [
        vec!["this took too long, start again"; 2],
        vec!["this device cannot be added"; 2],
        vec!["nobody is adding a device"; 2],
        vec![
            "this took too long, start again",
            "this device cannot be added",
        ],
    ] {
        let portal = start();
        portal.open_window();
        portal.state().join_refusals = refusals.clone();
        let mut rig = Rig::new();
        rig.online();
        rig.until("no home found", 10, |rig| rig.screen() == "no-home");
        rig.press(Key::Ok);
        rig.type_text(&portal.url());
        rig.press(Key::Ok);
        rig.until("the code", 40, |rig| rig.screen() == "code");
        let (joins, commitments) = revealed_and_committed(&portal);
        assert_eq!(joins.len(), refusals.len() + 1, "{refusals:?}");
        assert_eq!(
            commitments.len(),
            joins.len(),
            "a fresh begin for each join"
        );
        for (key, nonce) in &joins {
            let opens = commitments
                .iter()
                .filter(|commitment| crypto::commitment(key, nonce) == **commitment)
                .count();
            assert_eq!(
                opens, 1,
                "a nonce that left opens only its own commitment: {refusals:?}"
            );
        }
        let mut nonces: Vec<_> = joins.iter().map(|(_, nonce)| nonce.clone()).collect();
        nonces.sort();
        nonces.dedup();
        assert_eq!(nonces.len(), joins.len(), "no nonce is sent twice");
    }
}

#[test]
fn a_nonce_is_fresh_for_a_begin_that_never_got_to_a_join() {
    let portal = start();
    let mut rig = Rig::new();
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    rig.for_a_while(1500);
    let (_, refused) = revealed_and_committed(&portal);
    assert!(refused.len() >= 2, "the closed window was asked again");
    portal.open_window();
    rig.until("the code", 30, |rig| rig.screen() == "code");
    let (joins, commitments) = revealed_and_committed(&portal);
    assert_eq!(joins.len(), 1);
    assert_eq!(
        crypto::commitment(&joins[0].0, &joins[0].1),
        commitments[commitments.len() - 1]
    );
}
