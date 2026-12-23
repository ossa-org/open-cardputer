//! A list of things that comes one by one: the old things stay until the end, and a list that
//! breaks in the middle changes nothing.

mod common;

use common::{Rig, writes};
use open_cardputer_face::demo;
use open_cardputer_face::{Key, News, Thing};

fn thing(text: &str) -> Thing {
    Thing::parse(text).unwrap()
}

fn titles(rig: &Rig) -> Vec<String> {
    rig.face
        .things()
        .iter()
        .map(|t| t.title.to_string())
        .collect()
}

fn one_by_one(rig: &mut Rig, texts: &[String]) {
    rig.hear(News::ListBegin);
    for text in texts {
        rig.hear(News::ListItem(thing(text)));
    }
    rig.hear(News::ListEnd);
}

#[test]
fn a_list_that_comes_one_by_one_gives_the_same_things_as_a_whole_one() {
    let texts = vec![demo::plug("A", true), demo::plug("B", false)];
    let mut one = Rig::home();
    one_by_one(&mut one, &texts);
    let mut whole = Rig::home();
    whole.hear(News::Things(texts.iter().map(|t| thing(t)).collect()));
    assert_eq!(titles(&one), titles(&whole));
    assert_eq!(one.face.screen(), "home");
}

#[test]
fn things_that_were_not_told_again_are_dropped_at_the_end_and_not_before() {
    let mut rig = Rig::home();
    let before = titles(&rig);
    assert!(before.len() > 2);
    rig.hear(News::ListBegin);
    rig.hear(News::ListItem(thing(&demo::plug("Only", true))));
    assert_eq!(
        titles(&rig).len(),
        before.len() + 1,
        "the old things stay while it comes"
    );
    rig.hear(News::ListEnd);
    assert_eq!(titles(&rig), vec!["Only".to_owned()]);
}

#[test]
fn a_list_that_breaks_leaves_the_old_things() {
    let mut rig = Rig::home();
    let before = titles(&rig);
    rig.hear(News::ListBegin);
    rig.hear(News::ListItem(thing(&demo::plug("Half", true))));
    rig.hear(News::ListAbort);
    let after = titles(&rig);
    assert!(before.iter().all(|title| after.contains(title)));
}

#[test]
fn a_thing_told_again_keeps_its_hold_and_the_place_of_the_person() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    rig.wait(500);
    let texts = vec![
        demo::plug("First", true),
        demo::room("Living room", 70, true, &["Relax"]),
    ];
    one_by_one(&mut rig, &texts);
    assert_eq!(rig.face.current().unwrap().title.as_ref(), "Living room");
    assert_eq!(
        rig.thing("Living room").number("brightness"),
        Some(80.0),
        "the held value stays"
    );
    rig.wait(2500);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
    assert!(writes(&rig.wait(0)).len() <= 1);
}

#[test]
fn a_list_of_new_things_replaces_the_old_ones_at_its_end() {
    let mut rig = Rig::home();
    let count = rig.face.things().len();
    let texts: Vec<String> = (0..count)
        .map(|i| demo::plug(&format!("T{i}"), true))
        .collect();
    rig.hear(News::ListBegin);
    for (i, text) in texts.iter().enumerate() {
        rig.hear(News::ListItem(thing(text)));
        assert!(rig.face.things().len() <= count + i + 1);
    }
    rig.hear(News::ListEnd);
    assert_eq!(rig.face.things().len(), count);
    assert_eq!(titles(&rig)[0], "T0");
}

#[test]
fn the_first_list_shows_the_first_thing_whatever_came_first() {
    let mut rig = Rig::home();
    rig.hear(News::Things(Vec::new()));
    let texts = vec![
        demo::room("Zeta", 70, true, &["Relax"]),
        demo::plug("Alpha", true),
    ];
    one_by_one(&mut rig, &texts);
    let mut whole = Rig::home();
    whole.hear(News::Things(texts.iter().map(|t| thing(t)).collect()));
    assert_eq!(
        rig.face.current().map(|t| t.title.to_string()),
        whole.face.current().map(|t| t.title.to_string())
    );
}

#[test]
fn a_person_who_moves_while_a_list_comes_stays_where_they_went() {
    let mut rig = Rig::home();
    let first = rig.face.current().unwrap().title.to_string();
    rig.hear(News::ListBegin);
    rig.hear(News::ListItem(thing(&demo::plug("Zz one", true))));
    rig.press(Key::Down);
    let moved = rig.face.current().unwrap().title.to_string();
    assert_ne!(moved, first);
    rig.hear(News::ListItem(thing(&demo::plug("Zz two", true))));
    let after = rig.face.current().unwrap().title.to_string();
    assert_eq!(
        after, moved,
        "the place of the person was taken back to the anchor"
    );
}

#[test]
fn a_search_still_finds_the_right_thing_while_a_list_comes() {
    let mut rig = Rig::home();
    let titles: Vec<String> = rig
        .face
        .things()
        .iter()
        .map(|t| t.title.to_string())
        .collect();
    let target = titles.last().unwrap().clone();
    rig.hear(News::ListBegin);
    let c = target.chars().next().unwrap();
    rig.press(Key::Char(c));
    for ch in target.chars().skip(1).take(4) {
        rig.press(Key::Char(ch));
    }
    rig.hear(News::ListItem(thing(&demo::plug("Aaa first", true))));
    rig.press(Key::Ok);
    let got = rig.face.current().unwrap().title.to_string();
    assert_eq!(got, target, "OK on the search took another thing");
}
