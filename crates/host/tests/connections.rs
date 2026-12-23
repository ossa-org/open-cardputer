//! Each rule of Connections in `docs/devices.md`, played against a stub portal over real TLS 1.3.

mod support;

use std::sync::Arc;

use open_cardputer_face::demo;
use open_cardputer_face::{Key, News};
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
    rig.until("the session was renewed on the new certificate", 15, |_| {
        portal.seen().iter().any(|seen| {
            seen.order >= before && seen.leaf == new.hash && seen.path == "/api/device/session"
        })
    });
    let after: Vec<Seen> = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.order >= before)
        .collect();
    assert!(
        after
            .iter()
            .all(|seen| seen.leaf != old.hash || !seen.secret()),
        "a secret went on the old certificate after the renewal: {after:?}"
    );
    assert!(
        after
            .iter()
            .any(|seen| seen.leaf == old.hash && seen.path == "/api/device/hello"),
        "the kept connection was asked for a hello first"
    );
    rig.until("the stream follows on the new certificate", 15, |_| {
        portal.seen().iter().any(|seen| {
            seen.order >= before && seen.leaf == new.hash && seen.path == "/api/changes"
        })
    });
}

#[test]
fn a_home_with_another_key_stops_the_client_and_tells_the_person() {
    let portal = start();
    let mut rig = connect(&portal);
    rig.until("home", 10, |rig| rig.screen() == "home");
    let before = portal.seen().len();
    portal.state().home = DeviceKey::from_bytes(&[0x33; 32]).expect("a key");
    portal.cut();
    rig.until("the person is told", 15, |rig| rig.screen() == "stranger");
    rig.for_a_while(300);
    let after: Vec<Seen> = portal
        .seen()
        .into_iter()
        .filter(|seen| seen.order >= before)
        .collect();
    assert!(after.iter().all(|seen| !seen.secret()), "{after:?}");
    assert!(
        rig.store.read(Slot::Home).expect("read").is_some(),
        "the key is kept until the person decides"
    );
    rig.press(Key::Esc);
    rig.until("everything is forgotten", 5, |rig| {
        rig.store.read(Slot::Home).expect("read").is_none()
    });
    assert!(rig.store.read(Slot::Key).expect("read").is_none());
    assert!(rig.store.read(Slot::Address).expect("read").is_none());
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
        within: std::time::Duration,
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
