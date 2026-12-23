mod common;

use common::{Rig, calls, writes};
use open_cardputer_face::demo;
use open_cardputer_face::{Canvas, Face, Key, Language, News, Settings, Thing, Wish};
use serde_json::json;

const KEYS: [Key; 11] = [
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Ok,
    Key::Tab,
    Key::Esc,
    Key::Del,
    Key::Char('a'),
    Key::Char('7'),
    Key::Char('!'),
];

#[test]
fn every_key_on_every_facet_keeps_the_face_standing() {
    let mut rig = Rig::home();
    let count = rig.face.things().len() + 1;
    for card in 0..count {
        for facet in 0..8 {
            for key in KEYS {
                let mut rig = Rig::home();
                for _ in 0..card {
                    rig.press(Key::Down);
                }
                for _ in 0..facet {
                    rig.press(Key::Tab);
                }
                rig.wait(300);
                rig.press(key);
                rig.wait(300);
                rig.press(Key::Ok);
                rig.press(key);
                let mut canvas = Canvas::new();
                rig.face.draw(&mut canvas);
                assert!(rig.face.things().len() + 1 == count || rig.face.screen() == "connecting");
            }
        }
    }
    rig.wait(1);
}

#[test]
fn things_come_without_an_area_first_then_by_area_and_name() {
    let rig = Rig::home();
    let names: Vec<&str> = rig.face.things().iter().map(|t| &*t.title).collect();
    assert_eq!(
        names,
        [
            "Bedroom",
            "Christmas tree",
            "Kitchen",
            "Living room",
            "Outside",
            "Robot",
            "Router",
            "Sofa"
        ]
    );
}

#[test]
fn the_device_is_last_and_disconnect_asks_twice() {
    let mut rig = Rig::home();
    rig.press(Key::Up);
    assert!(rig.face.current().is_none());
    rig.press(Key::Tab);
    rig.press(Key::Tab);
    assert_eq!(rig.face.facet(), 2);
    assert!(rig.press(Key::Ok).is_empty());
    rig.press(Key::Left);
    assert_eq!(rig.face.screen(), "home");
    rig.press(Key::Ok);
    assert!(rig.press(Key::Down).is_empty());
    rig.press(Key::Up);
    rig.press(Key::Ok);
    let wishes = rig.press(Key::Ok);
    assert_eq!(wishes, [Wish::Forget]);
    assert_eq!(rig.face.screen(), "connecting");
}

#[test]
fn brightness_of_the_screen_is_a_wish_in_steps_of_ten() {
    let mut rig = Rig::home();
    rig.press(Key::Up);
    rig.press(Key::Tab);
    assert_eq!(rig.press(Key::Right), [Wish::Brightness(70)]);
    assert_eq!(rig.press(Key::Left), [Wish::Brightness(60)]);
    for _ in 0..9 {
        rig.press(Key::Left);
    }
    assert_eq!(rig.press(Key::Left), [Wish::Brightness(10)]);
}

#[test]
fn level_moves_by_a_step_and_is_sent_at_once() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    let wishes = rig.press(Key::Right);
    assert_eq!(
        writes(&wishes),
        [(
            "room-Living room".to_owned(),
            "brightness".to_owned(),
            json!(80)
        )]
    );
    rig.wait(300);
    let wishes = rig.press(Key::Left);
    assert_eq!(writes(&wishes)[0].2, json!(70));
}

#[test]
fn ok_switches_a_room_and_a_level_in_an_off_room_switches_it_on() {
    let mut rig = Rig::home();
    rig.go_to("Bedroom");
    let wishes = rig.press(Key::Right);
    let sent = writes(&wishes);
    assert_eq!(sent[0].1, "on");
    assert_eq!(sent[0].2, json!(true));
    assert_eq!(sent[1].1, "brightness");
    rig.wait(300);
    let wishes = rig.press(Key::Ok);
    assert_eq!(
        writes(&wishes),
        [("room-Bedroom".to_owned(), "on".to_owned(), json!(false))]
    );
}

#[test]
fn a_plug_only_switches() {
    let mut rig = Rig::home();
    rig.go_to("Christmas tree");
    assert_eq!(rig.press(Key::Right), []);
    assert_eq!(writes(&rig.press(Key::Ok))[0].2, json!(false));
}

#[test]
fn a_scene_is_chosen_with_arrows_and_done_with_ok() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Tab);
    rig.press(Key::Right);
    rig.press(Key::Right);
    rig.press(Key::Left);
    let sent = calls(&rig.press(Key::Ok));
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, "scene");
    assert_eq!(
        sent[0].2,
        json!({ "scene": "0b6f1d2e-5c3a-4e8b-9a47-000000000001" })
    );
    rig.press(Key::Left);
    rig.press(Key::Left);
    let sent = calls(&rig.press(Key::Ok));
    assert_eq!(sent[0].2["scene"], "0b6f1d2e-5c3a-4e8b-9a47-000000000003");
}

#[test]
fn colour_keeps_to_the_hues_and_the_palette_moves_by_steps() {
    let mut rig = Rig::home();
    rig.go_to("Sofa");
    rig.press(Key::Tab);
    let sent = writes(&rig.press(Key::Right));
    assert_eq!(sent[0].1, "color");
    assert_eq!(sent[0].2["saturation"], 88);
    rig.wait(300);
    rig.press(Key::Ok);
    assert_eq!(rig.face.screen(), "palette");
    let hue = |wishes: &[Wish]| writes(wishes)[0].2["hue"].as_i64().unwrap();
    let start = hue(&rig.press(Key::Right));
    rig.wait(300);
    assert_eq!(hue(&rig.press(Key::Right)), (start + 6) % 360);
    rig.wait(300);
    assert_eq!(hue(&rig.press(Key::Left)), start);
    rig.wait(300);
    let up = writes(&rig.press(Key::Down));
    assert_eq!(up[0].2["saturation"], 80);
    rig.press(Key::Ok);
    assert_eq!(rig.face.screen(), "home");
}

#[test]
fn warmth_stays_in_the_range_of_the_lamp() {
    let mut rig = Rig::home();
    rig.hear(News::Thing(Thing::parse(&demo::sofa(None)).unwrap()));
    rig.go_to("Sofa");
    rig.press(Key::Tab);
    rig.press(Key::Tab);
    let mut last = 0;
    for _ in 0..40 {
        rig.wait(300);
        if let Some(w) = writes(&rig.press(Key::Right)).first() {
            last = w.2.as_i64().unwrap();
        }
    }
    assert_eq!(last, 6500);
    for _ in 0..40 {
        rig.wait(300);
        if let Some(w) = writes(&rig.press(Key::Left)).first() {
            last = w.2.as_i64().unwrap();
        }
    }
    assert_eq!(last, 2000);
}

#[test]
fn a_robot_starts_and_pauses_and_cleans_one_room() {
    let mut rig = Rig::home();
    rig.go_to("Robot");
    assert_eq!(calls(&rig.press(Key::Ok))[0].1, "start");
    rig.hear(News::Thing(Thing::parse(&demo::robot(true, 70)).unwrap()));
    assert_eq!(calls(&rig.press(Key::Ok))[0].1, "pause");
    rig.press(Key::Tab);
    rig.press(Key::Right);
    let sent = calls(&rig.press(Key::Ok));
    assert_eq!(sent[0].1, "rooms");
    assert_eq!(sent[0].2, json!({ "room": "living room" }));
}

#[test]
fn a_reading_has_no_ok_and_cycles_through_its_facets() {
    let mut rig = Rig::home();
    rig.go_to("Router");
    assert!(rig.press(Key::Ok).is_empty());
    assert!(rig.press(Key::Right).is_empty());
    rig.press(Key::Tab);
    rig.press(Key::Tab);
    rig.press(Key::Tab);
    assert_eq!(rig.face.facet(), 0);
    rig.press(Key::Tab);
    rig.press(Key::Esc);
    assert_eq!(rig.face.facet(), 0);
}

#[test]
fn a_choice_property_is_written_when_ok_is_pressed() {
    let mut rig = Rig::home();
    rig.go_to("Sofa");
    rig.press(Key::Tab);
    rig.press(Key::Tab);
    rig.press(Key::Tab);
    rig.press(Key::Right);
    let sent = writes(&rig.press(Key::Ok));
    assert_eq!(sent[0].1, "effect");
    assert_eq!(sent[0].2, json!("candle"));
}

#[test]
fn search_finds_by_start_then_by_part_and_ok_goes_there() {
    let mut rig = Rig::home();
    rig.press(Key::Char('s'));
    assert_eq!(rig.face.screen(), "search");
    rig.press(Key::Down);
    rig.press(Key::Down);
    rig.press(Key::Down);
    rig.press(Key::Ok);
    assert_eq!(rig.face.screen(), "home");
    assert_eq!(rig.face.current().unwrap().title.as_ref(), "Outside");
    rig.type_text("ro");
    rig.press(Key::Del);
    rig.press(Key::Up);
    rig.press(Key::Ok);
    assert_eq!(rig.face.current().unwrap().title.as_ref(), "Robot");
    rig.type_text("zzzz");
    rig.press(Key::Ok);
    assert_eq!(rig.face.screen(), "search");
    rig.press(Key::Esc);
    assert_eq!(rig.face.screen(), "home");
    rig.type_text("x");
    rig.press(Key::Del);
    assert_eq!(rig.face.screen(), "home");
    rig.type_text("abcdefghijklmnopq");
    rig.press(Key::Left);
    rig.press(Key::Esc);
    rig.type_text("ś");
    rig.type_text("o");
    assert_eq!(rig.face.screen(), "search");
}

#[test]
fn a_thing_that_goes_away_leaves_the_card_in_place() {
    let mut rig = Rig::home();
    rig.go_to("Robot");
    rig.hear(News::Gone {
        plugin: "plugs".into(),
        thing: "plug-Christmas tree".into(),
    });
    assert_eq!(rig.face.current().unwrap().title.as_ref(), "Robot");
    rig.hear(News::Gone {
        plugin: "robot".into(),
        thing: "vacuum".into(),
    });
    assert!(rig.face.current().is_some());
    rig.hear(News::Thing(Thing::parse(&demo::plug("New", true)).unwrap()));
    rig.hear(News::Things(Vec::new()));
    assert_eq!(rig.face.things().len(), 0);
    rig.press(Key::Down);
    rig.press(Key::Up);
    assert!(rig.face.current().is_none());
}

#[test]
fn connection_lost_blocks_keys_until_things_come_again() {
    let mut rig = Rig::home();
    rig.hear(News::Lost);
    assert_eq!(rig.face.screen(), "lost");
    assert!(rig.press(Key::Ok).is_empty());
    rig.hear(News::Things(vec![
        Thing::parse(&demo::plug("A", true)).unwrap(),
    ]));
    assert_eq!(rig.face.screen(), "home");
    let mut fresh = Face::new(Settings::default());
    fresh.hear(News::Lost, 0);
    assert_eq!(fresh.screen(), "connecting");
}

#[test]
fn an_unavailable_thing_ignores_keys() {
    let mut rig = Rig::home();
    let mut value: serde_json::Value = serde_json::from_str(&demo::plug("Zepsuta", true)).unwrap();
    value["thing"]["available"] = json!(false);
    rig.hear(News::Thing(Thing::parse(&value.to_string()).unwrap()));
    rig.go_to("Zepsuta");
    assert!(rig.press(Key::Ok).is_empty());
    assert!(rig.press(Key::Right).is_empty());
}

#[test]
fn settings_and_words_change_what_is_shown() {
    let mut rig = Rig::home();
    rig.hear(News::Settings(Settings {
        language: Language::Pl,
        fahrenheit: true,
        brightness: 30,
    }));
    rig.hear(News::Words(vec![("Outside".into(), "Na dworze".into())]));
    rig.hear(News::Battery {
        percent: 12,
        charging: true,
    });
    let mut canvas = Canvas::new();
    rig.face.draw(&mut canvas);
    assert!(!rig.face.changed());
    rig.go_to("Outside");
    assert!(rig.face.changed());
    rig.go_to("");
    rig.press(Key::Tab);
    assert_eq!(rig.press(Key::Right), [Wish::Brightness(40)]);
}

#[test]
fn an_empty_face_still_draws() {
    let mut face = Face::new(Settings::default());
    let mut canvas = Canvas::new();
    face.draw(&mut canvas);
    face.hear(News::Things(Vec::new()), 0);
    face.draw(&mut canvas);
    face.press(Key::Down, 1);
    face.press(Key::Char('q'), 1);
    face.draw(&mut canvas);
    face.tick(5000);
    assert_eq!(format!("{face:?}"), "Face { things: 0 }");
}
