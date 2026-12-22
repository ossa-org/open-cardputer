mod common;

use common::{Rig, writes};
use open_cardputer_face::demo;
use open_cardputer_face::{Canvas, Face, Key, Language, News, Settings, Thing};
use serde_json::{Value, json};

fn plain(id: &str, title: &str, properties: Value, values: Value) -> Thing {
    let text = json!({ "plugin": "x", "level": "control", "thing": { "id": id, "title": title, "properties": properties, "values": values } });
    Thing::parse(&text.to_string()).unwrap()
}

#[test]
fn two_hundred_things_scroll_and_search() {
    let mut face = Face::new(Settings::default());
    let things: Vec<Thing> = (0..200)
        .map(|i| Thing::parse(&demo::plug(&format!("Plug {i:03}"), i % 2 == 0)).unwrap())
        .collect();
    face.hear(News::Things(things), 0);
    let mut canvas = Canvas::new();
    for _ in 0..205 {
        face.press(Key::Down, 0);
        face.tick(1000);
        face.draw(&mut canvas);
    }
    assert_eq!(face.current().unwrap().title.as_ref(), "Plug 004");
    for c in "plug 19".chars() {
        face.press(Key::Char(c), 0);
    }
    face.press(Key::Ok, 0);
    assert!(face.current().unwrap().title.starts_with("Plug 19"));
    assert_eq!(face.things().len(), 200);
}

#[test]
fn names_of_a_hundred_characters_are_cut_and_nothing_leaves_the_screen() {
    let long = "Ł".repeat(100);
    let mut rig = Rig::home();
    rig.hear(News::Thing(Thing::parse(&demo::plug(&long, true)).unwrap()));
    rig.hear(News::Thing(
        Thing::parse(&demo::room(&long, 50, true, &[&long, "b"])).unwrap(),
    ));
    rig.go_to(&long);
    let mut canvas = Canvas::new();
    for _ in 0..4 {
        rig.face.draw(&mut canvas);
        rig.press(Key::Tab);
        rig.press(Key::Right);
    }
    rig.press(Key::Char('ł'));
    rig.face.draw(&mut canvas);
    rig.press(Key::Esc);
    rig.type_text(&"w".repeat(100));
    rig.face.draw(&mut canvas);
    let mut wifi = Face::new(Settings::default());
    let name = "N".repeat(100);
    wifi.hear(
        News::Networks(vec![open_cardputer_face::Network {
            name: name.clone(),
            strength: 50,
            secured: true,
        }]),
        0,
    );
    wifi.draw(&mut canvas);
    wifi.press(Key::Ok, 0);
    for _ in 0..80 {
        wifi.press(Key::Char('m'), 0);
    }
    wifi.draw(&mut canvas);
    wifi.press(Key::Esc, 0);
    wifi.draw(&mut canvas);
    let before = rig.thing(&long).title.chars().count();
    assert_eq!(before, 100);
}

#[test]
fn odd_ranges_keep_every_write_inside_them() {
    let cases = [
        (
            json!({ "type": "number", "minimum": 0.5, "maximum": 0.5 }),
            json!(0.5),
        ),
        (
            json!({ "type": "number", "minimum": 0, "maximum": 1000000000 }),
            json!(5),
        ),
        (
            json!({ "type": "number", "minimum": -40, "maximum": -10 }),
            json!(-20),
        ),
        (
            json!({ "type": "number", "minimum": 0, "maximum": 1, "multipleOf": 0.01 }),
            json!(0.5),
        ),
        (
            json!({ "type": "number", "minimum": 10, "maximum": 2 }),
            json!(5),
        ),
        (json!({ "type": "number" }), json!(3)),
        (
            json!({ "type": "number", "minimum": 0, "maximum": 100, "unit": "°C" }),
            json!(20),
        ),
        (
            json!({ "type": "number", "minimum": 0, "maximum": 100, "unit": "°F" }),
            json!(70),
        ),
    ];
    for (schema, value) in cases {
        let mut rig = Rig::home();
        let mut props = json!({ "n": schema.clone() });
        props["n"]["writable"] = json!(true);
        let low = schema.get("minimum").and_then(Value::as_f64);
        let high = schema.get("maximum").and_then(Value::as_f64);
        rig.hear(News::Thing(plain(
            "n",
            "Number",
            props,
            json!({ "n": value }),
        )));
        rig.go_to("Number");
        for key in [Key::Right, Key::Left] {
            for _ in 0..30 {
                rig.wait(250);
                for (_, _, sent) in writes(&rig.press(key)) {
                    let number = sent.as_f64().unwrap();
                    assert!(number.is_finite());
                    if let (Some(low), Some(high)) = (low, high)
                        && high >= low
                    {
                        assert!(
                            number >= low - 1e-9 && number <= high + 1e-9,
                            "{number} outside {low}..{high}"
                        );
                    }
                }
            }
        }
        let mut canvas = Canvas::new();
        rig.face.draw(&mut canvas);
    }
}

#[test]
fn colour_and_warmth_of_odd_schemas_stay_in_range() {
    let colour = json!({
        "type": "object", "means": "color", "writable": true, "required": ["hue", "saturation"],
        "properties": { "hue": { "type": "number", "minimum": 0, "maximum": 65535 }, "saturation": { "type": "number", "minimum": 1, "maximum": 254 } },
    });
    let warmth = json!({ "type": "number", "means": "color-temperature", "unit": "K", "minimum": 2200, "maximum": 2300, "writable": true });
    let mut rig = Rig::home();
    let thing = plain(
        "c",
        "Odd lamp",
        json!({ "color": colour, "warmth": warmth }),
        json!({ "color": { "hue": 30000, "saturation": 100 }, "warmth": 2250 }),
    );
    rig.hear(News::Thing(thing));
    rig.go_to("Odd lamp");
    for facet in 0..2 {
        for _ in 0..facet {
            rig.press(Key::Tab);
        }
        for _ in 0..20 {
            rig.wait(300);
            for (_, name, sent) in writes(&rig.press(Key::Right)) {
                match name.as_str() {
                    "color" => {
                        assert!(sent["hue"].as_f64().unwrap() <= 65535.0);
                        assert!((1.0..=254.0).contains(&sent["saturation"].as_f64().unwrap()));
                    }
                    _ => assert!((2200.0..=2300.0).contains(&sent.as_f64().unwrap())),
                }
            }
        }
    }
    let mut palette = Rig::home();
    palette.hear(News::Thing(plain(
        "c",
        "Odd lamp",
        json!({ "color": colour }),
        json!({ "color": { "hue": 30000, "saturation": 100 } }),
    )));
    palette.go_to("Odd lamp");
    palette.press(Key::Ok);
    for key in [Key::Right, Key::Down, Key::Up, Key::Left] {
        for _ in 0..80 {
            palette.wait(300);
            for (_, _, sent) in writes(&palette.press(key)) {
                assert!((0.0..=65535.0).contains(&sent["hue"].as_f64().unwrap()));
                assert!((1.0..=254.0).contains(&sent["saturation"].as_f64().unwrap()));
            }
        }
    }
}

#[test]
fn temperatures_follow_the_degrees_of_the_person() {
    let mut rig = Rig::home();
    rig.hear(News::Settings(Settings {
        language: Language::En,
        fahrenheit: true,
        brightness: 60,
    }));
    let props = json!({ "set": { "type": "number", "unit": "°C", "minimum": 5, "maximum": 30, "writable": true } });
    rig.hear(News::Thing(plain("t", "Heat", props, json!({ "set": 20 }))));
    rig.go_to("Heat");
    let sent = writes(&rig.press(Key::Right));
    let celsius = sent[0].2.as_f64().unwrap();
    assert!((celsius - 20.5556).abs() < 0.01, "{celsius}");
}
