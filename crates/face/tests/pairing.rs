mod common;

use open_cardputer_face::{Canvas, Face, Key, Language, News, Settings, Wish};

fn draw(face: &mut Face) {
    face.draw(&mut Canvas::new());
}

fn no_home() -> Face {
    let mut face = Face::new(Settings::default());
    face.hear(News::Homes(Vec::new()), 0);
    assert_eq!(face.screen(), "no-home");
    face
}

#[test]
fn a_person_types_the_address_of_a_home_and_the_face_wishes_to_pair_with_it() {
    let mut face = no_home();
    face.press(Key::Ok, 10);
    assert_eq!(face.screen(), "address");
    draw(&mut face);
    for c in "192.168.1.20".chars() {
        face.press(Key::Char(c), 20);
    }
    face.press(Key::Del, 30);
    for c in "0".chars() {
        face.press(Key::Char(c), 40);
    }
    draw(&mut face);
    let wishes = face.press(Key::Ok, 50);
    assert_eq!(
        wishes,
        vec![Wish::Pair {
            home: "192.168.1.20".to_owned()
        }]
    );
    assert_eq!(face.screen(), "waiting");
}

#[test]
fn an_empty_address_wishes_nothing_and_escape_goes_back() {
    let mut face = no_home();
    face.press(Key::Ok, 10);
    assert!(face.press(Key::Ok, 20).is_empty());
    assert_eq!(face.screen(), "address");
    face.press(Key::Esc, 30);
    assert_eq!(face.screen(), "no-home");
}

#[test]
fn homes_found_while_the_address_is_typed_do_not_take_the_screen_away() {
    let mut face = no_home();
    face.press(Key::Ok, 10);
    face.hear(News::Homes(Vec::new()), 20);
    assert_eq!(face.screen(), "address");
}

#[test]
fn a_search_is_shown_and_escape_leaves_it() {
    let mut face = Face::new(Settings::default());
    face.hear(News::Searching, 0);
    assert_eq!(face.screen(), "searching");
    draw(&mut face);
    assert_eq!(face.press(Key::Esc, 10), vec![Wish::Scan]);
    assert_eq!(face.screen(), "scanning");
    let mut typing = no_home();
    typing.press(Key::Ok, 10);
    typing.hear(News::Searching, 20);
    assert_eq!(typing.screen(), "address", "typing goes on");
    let mut rig = common::Rig::home();
    rig.hear(News::Searching);
    assert_eq!(rig.face.screen(), "home");
}

#[test]
fn a_home_that_is_not_the_one_known_ends_in_a_screen_that_forgets_it_on_escape() {
    let mut rig = common::Rig::home();
    rig.hear(News::Stranger);
    assert_eq!(rig.face.screen(), "stranger");
    assert!(rig.face.things().is_empty());
    draw(&mut rig.face);
    let wishes = rig.press(Key::Esc);
    assert_eq!(wishes, vec![Wish::Forget]);
    assert_eq!(rig.face.screen(), "connecting");
}

#[test]
fn a_device_that_is_removed_drops_its_things_and_asks_to_be_added() {
    let mut rig = common::Rig::home();
    assert!(!rig.face.things().is_empty());
    rig.hear(News::Unpaired);
    assert!(rig.face.things().is_empty());
    assert_eq!(rig.face.screen(), "waiting");
}

#[test]
fn the_code_is_there_to_be_read_only_on_its_screen() {
    let mut face = Face::new(Settings::default());
    assert_eq!(face.code(), None);
    face.hear(News::Code("7K4 M2P".to_owned()), 0);
    assert_eq!(face.code(), Some("7K4 M2P"));
}

#[test]
fn words_that_come_later_add_to_the_earlier_ones() {
    let mut face = open_cardputer_face::demo::face(Language::Pl);
    let mut now = 1000;
    open_cardputer_face::demo::go_to(&mut face, "Kitchen", &mut now);
    let first = face.unheard();
    assert!(!first.is_empty());
    let one = [first[0].1.clone()];
    face.hear(News::Words(vec![(one[0].clone(), "x".into())]), now);
    let second = face.unheard();
    assert!(second.iter().all(|(_, text)| *text != one[0]));
    if let Some((_, other)) = second.first() {
        face.hear(News::Words(vec![(other.clone(), "y".into())]), now);
        assert!(
            face.unheard()
                .iter()
                .all(|(_, text)| text != other && *text != one[0])
        );
    }
}

#[test]
fn texts_without_a_translation_are_asked_for_by_plugin() {
    let mut face = open_cardputer_face::demo::face(Language::Pl);
    let mut now = 1000;
    open_cardputer_face::demo::go_to(&mut face, "Kitchen", &mut now);
    let asked = face.unheard();
    assert!(
        asked
            .iter()
            .all(|(plugin, text)| !plugin.is_empty() && !text.is_empty())
    );
    assert!(asked.iter().any(|(_, text)| text == "Kitchen") || !asked.is_empty());
}

#[test]
fn a_network_that_was_joined_leaves_the_joining_screen_for_connecting_and_nothing_else() {
    let mut face = Face::new(Settings::default());
    face.hear(News::Joining("Attic".into()), 0);
    assert_eq!(face.screen(), "joining");
    face.hear(News::Online, 1);
    assert_eq!(face.screen(), "connecting");
    face.hear(News::Code("7K4 M2P".to_owned()), 2);
    face.hear(News::Online, 3);
    assert_eq!(face.screen(), "code", "a screen that is not joining stays");
    let mut rig = common::Rig::home();
    rig.hear(News::Online);
    assert_eq!(rig.face.screen(), "home");
}
