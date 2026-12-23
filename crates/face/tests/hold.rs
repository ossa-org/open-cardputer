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

#[test]
fn a_slow_room_gets_the_first_and_the_newest_level_and_the_screen_never_goes_back() {
    let mut rig = Rig::slow();
    rig.go_to("Living room");
    let mut sent = writes(&rig.press(Key::Left));
    for step in 1..=40_u32 {
        rig.now += 100;
        rig.press(Key::Left);
        let shown = rig.thing("Living room").number("brightness");
        if step.is_multiple_of(10) {
            let before = sent.last().unwrap().2.as_u64().unwrap();
            rig.hear(level_news(u32::try_from(before).unwrap()));
            sent.extend(writes(&rig.done("room-Living room", "brightness")));
        }
        sent.extend(writes(&rig.wait(0)));
        assert_eq!(rig.thing("Living room").number("brightness"), shown);
    }
    rig.wait(900);
    sent.extend(writes(&rig.done("room-Living room", "brightness")));
    assert!(sent.len() <= 6, "sent {}", sent.len());
    assert_eq!(sent.last().unwrap().2, json!(1));
}

#[test]
fn a_lamp_that_was_switched_off_stays_off_until_the_home_has_answered() {
    let mut rig = Rig::slow();
    rig.go_to("Living room");
    rig.press(Key::Ok);
    for _ in 0..8 {
        rig.wait(1000);
        rig.hear(level_news(70));
        assert!(!rig.thing("Living room").is_on());
    }
    rig.done("room-Living room", "on");
    rig.wait(1000);
    assert!(!rig.thing("Living room").is_on());
    rig.wait(1100);
    assert!(rig.thing("Living room").is_on(), "the home knows better");
}

#[test]
fn a_refusal_of_an_older_value_does_not_undo_the_newer_one() {
    let mut rig = Rig::slow();
    rig.go_to("Living room");
    rig.press(Key::Right);
    rig.wait(300);
    rig.press(Key::Right);
    let next = rig.hear(News::Refused {
        plugin: "hue".into(),
        thing: "room-Living room".into(),
        what: "brightness".into(),
    });
    assert_eq!(writes(&next)[0].2, json!(90));
    assert_eq!(rig.thing("Living room").number("brightness"), Some(90.0));
}

fn sofa_news(hue: u32, saturation: u32) -> News {
    News::Thing(Thing::parse(&demo::sofa(Some((hue, saturation)))).unwrap())
}

#[test]
fn a_colour_is_not_moved_under_the_hand_while_the_palette_is_open() {
    let mut rig = Rig::home();
    rig.hear(sofa_news(120, 80));
    rig.go_to("Sofa");
    rig.press(Key::Tab);
    rig.press(Key::Ok);
    assert_eq!(rig.face.screen(), "palette");
    let hue = |sent: &[(String, String, serde_json::Value)]| sent[0].2["hue"].as_i64().unwrap();
    let start = hue(&writes(&rig.press(Key::Right)));
    for step in 1..=4 {
        rig.wait(1500);
        rig.hear(sofa_news(200, 40));
        rig.wait(1500);
        assert_eq!(
            hue(&writes(&rig.press(Key::Right))),
            (start + 6 * step) % 360
        );
    }
    rig.hear(sofa_news(200, 40));
    rig.press(Key::Ok);
    rig.wait(2100);
    rig.press(Key::Ok);
    rig.wait(300);
    assert_eq!(hue(&writes(&rig.press(Key::Right))), 206);
}
