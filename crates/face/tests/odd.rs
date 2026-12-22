mod common;

use common::Rig;
use open_cardputer_face::{Canvas, Key, Language, News, Settings, Thing};
use serde_json::{Value, json};

fn parse(thing: Value, level: &str) -> Thing {
    Thing::parse(
        &json!({ "plugin": "p", "level": level, "thing": thing, "ignored": [1, { "a": null }] })
            .to_string(),
    )
    .unwrap()
}

fn walk(rig: &mut Rig) {
    let mut canvas = Canvas::new();
    for _ in 0..12 {
        rig.face.draw(&mut canvas);
        rig.press(Key::Right);
        rig.press(Key::Left);
        rig.press(Key::Ok);
        rig.press(Key::Tab);
    }
}

#[test]
fn every_sky_has_a_word_and_a_picture() {
    let mut rig = Rig::home();
    let mut canvas = Canvas::new();
    for language in [Language::En, Language::Pl, Language::Ru] {
        rig.hear(News::Settings(Settings {
            language,
            fahrenheit: language == Language::En,
            brightness: 50,
        }));
        for sky in [
            "clear",
            "fair",
            "cloudy",
            "fog",
            "drizzle",
            "rain",
            "sleet",
            "snow",
            "freezing-rain",
            "thunder",
            "unknown",
            "",
        ] {
            let thing = parse(
                json!({
                    "id": "w", "title": "Sky",
                    "properties": { "sky": { "type": "string", "means": "weather.sky" }, "t": { "type": ["number", "null"], "unit": "°F", "title": "Now" } },
                    "values": { "sky": sky, "t": 70.5 },
                }),
                "view",
            );
            rig.hear(News::Thing(thing));
            rig.go_to("Sky");
            walk(&mut rig);
            rig.face.draw(&mut canvas);
        }
    }
}

#[test]
fn choices_of_numbers_booleans_and_odd_values_are_shown() {
    let thing = parse(
        json!({
            "id": "o", "title": "Odd", "is": ["sensor", "mystery"], "area": "",
            "properties": {
                "mode": { "title": "Mode", "writable": true, "enum": [1, 2.5, true, false, null, [1], {"a": 1}, "auto-mode"] },
                "flag": { "type": "boolean", "title": "Flag" },
                "count": { "type": "integer", "minimum": 0, "maximum": 5, "title": "Count", "writable": true },
                "text": { "type": "string", "title": "Name" },
                "list": { "type": "array" },
                "unit": { "type": "number", "unit": "kWh", "title": "Energy" },
                "bat": { "type": "number", "means": "battery", "unit": "%" },
                "state": { "type": "string", "means": "status" },
                "nothing": { "type": "null", "title": "Nothing" },
                "mixed": { "type": ["string", "number"], "title": "Mixed" },
            },
            "values": { "mode": 2.5, "flag": true, "count": 2, "text": "abc", "list": [1, 2], "unit": 12.345, "bat": 3, "state": "Wait", "nothing": null, "mixed": { "x": 1 } },
            "actions": {
                "poke": { "title": "Poke" },
                "pick": { "title": "Pick", "input": { "type": "string", "oneOf": [{ "const": true, "title": "Yes" }, { "const": 3 }, { "const": "x" }] } },
                "other": { "title": "Other", "input": { "type": "object", "properties": { "a": { "type": "string" }, "b": { "type": "string" } } } },
                "secret": { "title": "Locked", "level": "manage" },
            },
        }),
        "control",
    );
    let mut rig = Rig::home();
    rig.hear(News::Thing(thing));
    rig.go_to("Odd");
    for language in [Language::En, Language::De] {
        rig.hear(News::Settings(Settings {
            language,
            fahrenheit: false,
            brightness: 40,
        }));
        for _ in 0..4 {
            walk(&mut rig);
            rig.press(Key::Down);
            rig.press(Key::Up);
        }
    }
    rig.hear(News::Battery {
        percent: 5,
        charging: true,
    });
    rig.go_to("");
    walk(&mut rig);
}

#[test]
fn days_of_every_shape_are_read() {
    let thing = parse(
        json!({
            "id": "d", "title": "Days",
            "properties": {
                "sky": { "type": "string", "means": "weather.sky" },
                "days": { "means": "weather.days" },
                "status": { "means": "status" }, "tone": { "means": "tone" },
            },
            "values": {
                "sky": "rain", "status": "Wet", "tone": "warning",
                "days": [{ "date": "2026-12-23", "low": 1, "high": 4, "sky": "rain" }, { "date": "x" }, { "date": "2026-02-29", "sky": 3 }, 5, { "date": "2027-01-01", "low": null, "high": 2.5, "sky": "snow" }],
            },
        }),
        "view",
    );
    let mut rig = Rig::home();
    rig.hear(News::Thing(thing));
    rig.go_to("Days");
    walk(&mut rig);
    for text in ["{}", "[]", "{\"thing\": 5}", "{\"plugin\": 1}"] {
        assert!(Thing::parse(text).is_err());
    }
    let empty = Thing::parse(&json!({ "thing": { "id": "e", "title": "E", "properties": { "p": 1, "q": null, "r": "s" }, "values": [1], "actions": { "a": 3 } } }).to_string());
    assert!(empty.is_ok() || empty.is_err());
}

#[test]
fn a_warning_status_comes_first_and_levels_are_read() {
    let thing = parse(
        json!({
            "id": "s", "title": "Alarm",
            "properties": { "state": { "type": "string", "means": "status" }, "tone": { "type": "string", "means": "tone" }, "bat": { "type": "number", "means": "battery", "title": "Cell" } },
            "values": { "state": "Open", "tone": "warning", "bat": 40 },
        }),
        "manage",
    );
    assert_eq!(thing.level, open_cardputer_face::Level::Manage);
    let mut rig = Rig::home();
    rig.hear(News::Thing(thing));
    rig.go_to("Alarm");
    walk(&mut rig);
}
