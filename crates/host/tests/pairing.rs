mod support;

use std::sync::Arc;

use open_cardputer_face::demo;
use open_cardputer_face::{Key, Wish};
use open_cardputer_home::ports::{Slot, Store};
use open_cardputer_host::MemoryStore;
use support::portal::{Portal, leaf};
use support::rig::Rig;

fn events(things: &[String]) -> Vec<u8> {
    format!("event: things\ndata: [{}]\n\n", things.join(",")).into_bytes()
}

#[test]
fn a_device_pairs_with_the_code_a_person_types_and_shows_the_things() {
    let portal = Portal::start();
    portal.state().events = vec![events(&demo::things())];
    let mut rig = Rig::new();
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    assert_eq!(rig.screen(), "address");
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    assert_eq!(rig.screen(), "waiting");
    rig.for_a_while(100);
    assert_eq!(rig.screen(), "waiting", "nobody opened the window");
    portal.open_window();
    rig.until("the code", 10, |rig| rig.screen() == "code");
    let code = portal.waiting_code().expect("waiting");
    assert!(!portal.approve("AAAAAA"));
    assert!(portal.approve(&code));
    rig.until("the home", 10, |rig| rig.screen() == "home");
    assert!(rig.face.things().len() > 3);
    let _ = Wish::Forget;
    let _ = leaf;
}

#[test]
fn a_store_that_is_full_for_a_while_does_not_lose_the_pairing() {
    let portal = Portal::start();
    portal.state().events = vec![events(&demo::things())];
    portal.state().seconds = 10;
    let store = Arc::new(MemoryStore::new());
    store.refuse_writes(8);
    let mut rig = Rig::new_with(Arc::clone(&store));
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    portal.open_window();
    rig.until("the code", 10, |rig| rig.screen() == "code");
    let code = portal.waiting_code().expect("waiting");
    assert!(portal.approve(&code));
    rig.until("the home", 10, |rig| rig.screen() == "home");
    assert!(
        store.read(Slot::Home).expect("read").is_none(),
        "not kept yet"
    );
    rig.until("kept with the next session", 30, |_| {
        store.read(Slot::Home).expect("read").is_some()
    });
    assert!(store.read(Slot::Key).expect("read").is_some());
    assert!(store.read(Slot::Address).expect("read").is_some());
}

#[test]
fn a_store_that_is_busy_at_the_start_does_not_look_like_a_device_that_was_never_paired() {
    let portal = Portal::start();
    portal.state().events = vec![events(&demo::things())];
    let store = Arc::new(MemoryStore::new());
    let mut rig = Rig::new_with(Arc::clone(&store));
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    portal.open_window();
    rig.until("the code", 10, |rig| rig.screen() == "code");
    assert!(portal.approve(&portal.waiting_code().expect("waiting")));
    rig.until("kept", 10, |_| {
        store.read(Slot::Address).expect("read").is_some()
    });
    let key = store.read(Slot::Key).expect("read");
    drop(rig);
    store.refuse_reads(3);
    let mut rig = Rig::new_with(Arc::clone(&store));
    rig.online();
    rig.until("the home again", 10, |rig| rig.screen() == "home");
    assert_eq!(store.read(Slot::Key).expect("read"), key);
}

#[test]
fn a_pairing_that_was_kept_by_half_does_not_block_the_next_one() {
    let portal = Portal::start();
    portal.state().events = vec![events(&demo::things())];
    let store = Arc::new(MemoryStore::new());
    store.write(Slot::Key, &[9u8; 32]).expect("a key");
    let mut rig = Rig::new_with(Arc::clone(&store));
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    portal.open_window();
    rig.until("the code", 10, |rig| rig.screen() == "code");
    let code = portal.waiting_code().expect("waiting");
    assert!(portal.approve(&code));
    rig.until("the home", 10, |rig| rig.screen() == "home");
    assert_ne!(
        store.read(Slot::Key).expect("read"),
        Some(vec![9u8; 32]),
        "the key of an earlier try is not used again"
    );
}
