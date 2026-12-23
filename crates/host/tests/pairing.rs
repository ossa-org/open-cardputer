mod support;

use open_cardputer_face::demo;
use open_cardputer_face::{Key, Wish};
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
