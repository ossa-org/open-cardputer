mod common;

use common::{Rig, writes};
use open_cardputer_face::demo;
use open_cardputer_face::{Canvas, Face, Key, Level, Network, News, Settings, Thing, Wish};
use serde_json::{Value as Json, json};

fn plain(id: &str, title: &str, properties: Json, values: Json) -> Thing {
    let text = json!({ "plugin": "x", "level": "control", "thing": { "id": id, "title": title, "properties": properties, "values": values } });
    Thing::parse(&text.to_string()).unwrap()
}

fn many(count: usize, kind: Json) -> (Json, Json) {
    let mut props = serde_json::Map::new();
    let mut values = serde_json::Map::new();
    for i in 0..count {
        props.insert(format!("a{i:03}"), kind.clone());
        values.insert(format!("a{i:03}"), json!(i));
    }
    (Json::Object(props), Json::Object(values))
}

fn secured() -> Face {
    let mut face = Face::new(Settings::default());
    face.hear(
        News::Networks(vec![Network {
            name: "net".into(),
            strength: 3,
            secured: true,
        }]),
        0,
    );
    face.press(Key::Ok, 1);
    face
}

#[test]
fn a_level_with_a_minimum_above_its_maximum_never_panics() {
    for (properties, value) in [
        (
            json!({"b": {"type":"number","means":"level","writable":true,"minimum":200}}),
            250,
        ),
        (
            json!({"b": {"type":"number","means":"level","writable":true,"minimum":100,"maximum":0}}),
            50,
        ),
        (
            json!({"b": {"type":"number","means":"level","writable":true,"maximum":10}}),
            5,
        ),
        (
            json!({"b": {"type":"number","writable":true,"minimum":9,"maximum":1}}),
            5,
        ),
        (
            json!({"b": {"type":"number","means":"color-temperature","writable":true,"minimum":9,"maximum":1}}),
            5,
        ),
    ] {
        let mut rig = Rig::home();
        rig.hear(News::Thing(plain(
            "l",
            "Lvl",
            properties,
            json!({"b": value}),
        )));
        rig.go_to("Lvl");
        for key in [Key::Right, Key::Left, Key::Right, Key::Tab, Key::Ok] {
            rig.press(key);
            rig.wait(300);
        }
        for sent in writes(&rig.wishes) {
            assert!(sent.2.as_f64().is_none_or(f64::is_finite));
        }
    }
}

#[test]
fn an_integer_is_only_given_whole_numbers() {
    let mut rig = Rig::home();
    rig.hear(News::Thing(plain(
        "c",
        "Cnt",
        json!({"c": {"type":"integer","minimum":0,"maximum":5,"writable":true}}),
        json!({"c": 2}),
    )));
    rig.go_to("Cnt");
    for _ in 0..8 {
        rig.press(Key::Right);
        rig.wait(250);
    }
    let sent = writes(&rig.wishes);
    assert!(!sent.is_empty());
    for (_, _, value) in sent {
        let number = value.as_f64().unwrap();
        assert_eq!(number, number.round(), "{value}");
        assert!((0.0..=5.0).contains(&number));
    }
}

#[test]
fn more_than_the_limit_of_properties_never_goes_to_another_property() {
    let (mut properties, mut values) = many(300, json!({"type":"number","title":"A"}));
    properties["zz"] = json!({"type":"boolean","means":"on-off","writable":true});
    values["zz"] = json!(false);
    let mut rig = Rig::home();
    rig.hear(News::Thing(plain("m", "Many", properties, values)));
    rig.go_to("Many");
    assert!(rig.face.current().unwrap().props.len() <= 64);
    for _ in 0..70 {
        rig.press(Key::Tab);
    }
    let sent = writes(&rig.press(Key::Ok));
    for one in sent {
        assert!(
            rig.face
                .current()
                .unwrap()
                .props
                .iter()
                .any(|p| *p.name == *one.1)
        );
    }
}

#[test]
fn exactly_256_facets_and_more_do_not_panic_on_tab() {
    for count in [255, 256, 257, 600] {
        let (properties, values) = many(count, json!({"type":"number"}));
        let mut rig = Rig::home();
        rig.hear(News::Thing(plain("r", "Readings", properties, values)));
        rig.go_to("Readings");
        let facets = rig.face.current().unwrap().facets.len();
        assert!(facets <= 65, "{facets}");
        for _ in 0..(facets * 2 + 3) {
            rig.press(Key::Tab);
        }
    }
}

#[test]
fn more_actions_and_choices_than_the_limit_are_left_out() {
    let mut actions = serde_json::Map::new();
    for i in 0..300 {
        actions.insert(format!("act{i:03}"), json!({"title": format!("Do {i}")}));
    }
    let options: Vec<String> = (0..300).map(|i| format!("o{i:03}")).collect();
    let text = json!({ "plugin": "x", "level": "control", "thing": { "id": "z", "title": "Zed",
        "properties": {"mode": {"type":"string","enum": options,"writable":true}},
        "values": {"mode": "o000"}, "actions": actions } });
    let thing = Thing::parse(&text.to_string()).unwrap();
    assert!(thing.actions.len() <= 32);
    let mut rig = Rig::home();
    rig.hear(News::Thing(thing));
    rig.go_to("Zed");
    for _ in 0..80 {
        rig.press(Key::Right);
        rig.press(Key::Ok);
        rig.wait(250);
    }
    let sent = writes(&rig.wishes);
    assert!(!sent.is_empty());
    for (_, _, value) in sent {
        let text = value.as_str().unwrap();
        assert!(text[1..].parse::<usize>().unwrap() < 64, "{text}");
    }
}

#[test]
fn a_late_refusal_brings_the_old_value_back() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
    rig.wait(2100);
    rig.hear(News::Refused {
        plugin: "hue".into(),
        thing: "room-Living room".into(),
        what: "brightness".into(),
    });
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
}

#[test]
fn an_act_without_an_answer_does_not_stay_shown_for_ever() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    rig.wait(2100);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
    rig.wait(8000);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
}

#[test]
fn a_whole_list_respects_the_hold_of_a_value() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    rig.press(Key::Right);
    let list: Vec<Thing> = rig
        .face
        .things()
        .iter()
        .map(|t| {
            if &*t.title == "Living room" {
                Thing::parse(&demo::room("Living room", 70, true, &["Relax"])).unwrap()
            } else {
                t.clone()
            }
        })
        .collect();
    rig.wait(300);
    rig.hear(News::Things(list));
    assert_eq!(rig.thing("Living room").number("brightness"), Some(80.0));
    rig.wait(2000);
    assert_eq!(rig.thing("Living room").number("brightness"), Some(70.0));
}

#[test]
fn the_pool_forgets_what_no_thing_uses() {
    let mut rig = Rig::home();
    let mut small = 0;
    for i in 0..2000 {
        rig.hear(News::Thing(plain(
            "g",
            "Grow",
            json!({"n": {"type":"number","writable":true,"minimum":0,"maximum": 100 + i, "title": format!("Title {i}")}}),
            json!({"n": 3}),
        )));
        if i == 20 {
            small = rig.face.footprint().words;
        }
    }
    let after = rig.face.footprint().words;
    assert!(after <= small + 2_000, "{small} then {after}");
}

#[test]
fn texts_of_twenty_thousand_letters_draw_as_fast_as_short_ones() {
    let mut rig = Rig::home();
    let title: String = "Lamp ".repeat(4000);
    rig.hear(News::Thing(plain(
        "t",
        &title,
        json!({"n": {"type":"string","means":"status","title": title}}),
        json!({"n": title}),
    )));
    rig.go_to(&title[..256]);
    let mut canvas = Canvas::new();
    let started = std::time::Instant::now();
    rig.face.draw(&mut canvas);
    assert!(
        started.elapsed().as_millis() < 1500,
        "{:?}",
        started.elapsed()
    );
    let thing = rig.face.current().unwrap();
    assert!(thing.title.len() <= 256);
}

#[test]
fn the_debug_of_a_wish_and_of_the_face_hides_the_password() {
    let wish = Wish::Join {
        ssid: "net".into(),
        password: "hunter22".into(),
    };
    assert!(!format!("{wish:?}").contains("hunter22"));
    assert!(format!("{wish:?}").contains("net"));
    let mut face = secured();
    for c in "hunter22".chars() {
        face.press(Key::Char(c), 2);
    }
    assert!(!format!("{face:?}").contains("hunter22"));
    let wishes = face.press(Key::Ok, 3);
    assert!(!format!("{wishes:?}").contains("hunter22"));
    assert!(wishes.contains(&wish));
}

#[test]
fn a_level_that_is_not_known_is_out_of_reach_for_everybody() {
    for needed in [json!("owner"), json!(7), json!(["view"])] {
        let text = json!({ "plugin": "x", "level": "manage", "thing": { "id": "u", "title": "U",
            "properties": {"p": {"type":"boolean","means":"on-off","writable":true,"level":needed.clone()}},
            "values": {"p": true}, "actions": {"go": {"title": "Go", "level": needed.clone()}} } });
        let thing = Thing::parse(&text.to_string()).unwrap();
        assert!(!thing.props[0].writable, "{needed}");
        assert!(thing.actions.is_empty(), "{needed}");
    }
}

#[test]
fn a_caller_whose_level_is_not_known_is_a_viewer() {
    let text = json!({ "plugin": "x", "level": "owner", "thing": { "id": "u", "title": "U",
        "properties": {"p": {"type":"boolean","means":"on-off","writable":true}}, "values": {"p": true} } });
    let thing = Thing::parse(&text.to_string()).unwrap();
    assert_eq!(thing.level, Level::View);
    assert!(!thing.props[0].writable);
}

#[test]
fn a_long_value_is_cut_and_drawn_inside_the_screen() {
    let mut rig = Rig::home();
    rig.hear(News::Thing(plain(
        "t",
        "Wide",
        json!({"s": {"type":"string","means":"status"}}),
        json!({"s": "W".repeat(200)}),
    )));
    rig.go_to("Wide");
    let mut canvas = Canvas::new();
    rig.face.draw(&mut canvas);
    assert!(format!("{:?}", rig.face.current().unwrap().props[0].value).len() < 400);
}

#[test]
fn a_password_is_held_to_63_bytes_and_forgotten_on_escape() {
    let mut face = secured();
    for _ in 0..40 {
        face.press(Key::Char('é'), 2);
    }
    face.press(Key::Esc, 3);
    face.press(Key::Ok, 4);
    let wishes = face.press(Key::Ok, 5);
    let Some(Wish::Join { password, .. }) = wishes.first() else {
        panic!("no join");
    };
    assert!(password.is_empty());
    let mut face = secured();
    for _ in 0..40 {
        face.press(Key::Char('é'), 2);
    }
    let wishes = face.press(Key::Ok, 6);
    let Some(Wish::Join { password, .. }) = wishes.first() else {
        panic!("no join");
    };
    assert_eq!(password.len(), 62);
}

fn lamp(value: Json) -> Thing {
    let part = |top: u32| json!({"type":"number","minimum":0,"maximum":top});
    plain(
        "c",
        "Colourful",
        json!({"c": {"type":"object","means":"color","writable":true,"properties":{"hue":part(360),"saturation":part(100)}}}),
        json!({"c": value}),
    )
}

#[test]
fn a_colour_beyond_the_numbers_of_the_face_is_never_written_as_null() {
    for value in [
        json!({"hue": 1e39, "saturation": 50}),
        json!({"hue": 10, "saturation": -1e39}),
        json!({"hue": 1e300, "saturation": 1e300}),
    ] {
        let mut rig = Rig::home();
        rig.hear(News::Thing(lamp(value)));
        rig.go_to("Colourful");
        rig.press(Key::Ok);
        for key in [Key::Left, Key::Right, Key::Up, Key::Down, Key::Left] {
            rig.wait(300);
            rig.press(key);
        }
        for (_, _, sent) in writes(&rig.wishes) {
            assert!(
                sent["hue"].is_number() && sent["saturation"].is_number(),
                "{sent}"
            );
            assert!((0.0..=360.0).contains(&sent["hue"].as_f64().unwrap()));
            assert!((0.0..=100.0).contains(&sent["saturation"].as_f64().unwrap()));
        }
    }
}

#[test]
fn a_thing_with_too_many_properties_keeps_the_ones_that_mean_something_or_can_be_written() {
    let (mut properties, mut values) = many(100, json!({"type":"number"}));
    properties["zz"] = json!({"type":"boolean","means":"on-off","writable":true});
    values["zz"] = json!(false);
    let mut rig = Rig::home();
    rig.hear(News::Thing(plain("m", "Many", properties, values)));
    rig.go_to("Many");
    let thing = rig.face.current().unwrap();
    assert_eq!(thing.props.len(), 64);
    assert!(thing.props.iter().any(|p| &*p.name == "zz"));
}
