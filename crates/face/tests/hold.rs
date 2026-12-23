mod common;

use common::{Rig, writes};
use open_cardputer_face::demo;
use open_cardputer_face::{Key, News, Thing};
use serde_json::json;

fn level_news(value: u32) -> News {
    News::Thing(Thing::parse(&demo::room("Living room", value, true, &["Relax"])).unwrap())
}

#[test]
fn holding_a_key_sends_at_most_five_a_second_and_the_last_one_always() {
    let mut rig = Rig::home();
    rig.go_to("Kitchen");
    rig.press(Key::Left);
    rig.wait(300);
    let mut sent = Vec::new();
    for _ in 0..20 {
        rig.now += 50;
        sent.extend(writes(&rig.press(Key::Left)));
        sent.extend(writes(&rig.wait(0)));
    }
    sent.extend(writes(&rig.wait(300)));
    let first_second: Vec<_> = sent.iter().take(5).collect();
    assert_eq!(first_second.len(), 5);
    assert!(sent.len() <= 6, "sent {}", sent.len());
    assert_eq!(sent.last().unwrap().2, json!(1));
    assert_eq!(rig.thing("Kitchen").number("brightness"), Some(1.0));
}

#[test]
fn news_of_the_old_value_does_not_flicker_over_a_change_for_two_seconds() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
    rig.wait(500);
    let news = level_news(70);
    rig.hear(news);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
    rig.wait(1700);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
}

#[test]
fn news_of_another_property_is_taken_at_once() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    let mut value: serde_json::Value =
        serde_json::from_str(&demo::room("Living room", 70, false, &["Relax"])).unwrap();
    value["thing"]["values"]["brightness"] = json!(80);
    rig.hear(News::Thing(Thing::parse(&value.to_string()).unwrap()));
    assert!(!rig.thing("Living room").is_on());
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
}

#[test]
fn a_refused_act_brings_the_old_value_back() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
    rig.hear(News::Refused {
        plugin: "hue".into(),
        thing: "room-Living room".into(),
        what: "brightness".into(),
    });
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
    rig.hear(News::Refused {
        plugin: "hue".into(),
        thing: "room-Living room".into(),
        what: "brightness".into(),
    });
    rig.wait(3000);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
}

#[test]
fn a_gone_thing_drops_its_holds() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    rig.hear(News::Gone {
        plugin: "hue".into(),
        thing: "room-Living room".into(),
    });
    assert!(rig.wait(3000).is_empty());
}
