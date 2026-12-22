mod common;

use common::Rig;
use open_cardputer_face::{Act, Do, Face, Key, Level, News, Settings, Thing};
use open_home_protocol::{
    ActionMeaning, ActionSpec, Kind, Level as Granted, Meaning, Property, Schema, Thing as Sdk,
    Tone,
};
use serde_json::{Value, json};

fn shown(plugin: &str, level: &str, thing: &Sdk) -> Thing {
    let text = json!({ "plugin": plugin, "level": level, "thing": thing }).to_string();
    Thing::parse(&text).expect("a thing of the SDK is read")
}

fn lamp() -> Sdk {
    Sdk::new("lamp-1", "Desk")
        .area("Study")
        .is(Kind::LIGHT)
        .property("on", Property::on_off().writable(), true)
        .property(
            "brightness",
            Property::level(1.0).titled("Brightness").writable(),
            40,
        )
        .property(
            "warmth",
            Property::color_temperature(2000.0, 6500.0)
                .titled("Warmth")
                .writable(),
            3000,
        )
        .property(
            "color",
            Property::color().titled("Color").writable(),
            Value::Null,
        )
}

#[test]
fn a_lamp_of_the_sdk_has_level_colour_and_warmth_in_order() {
    let thing = shown("hue", "control", &lamp());
    assert_eq!(&*thing.title, "Desk");
    assert_eq!(thing.area.as_deref(), Some("Study"));
    assert_eq!(thing.facets.len(), 3);
    assert_eq!(thing.number("brightness"), Some(40.0));
    assert!(thing.is_on());
    assert_eq!(thing.level, Level::Control);
}

#[test]
fn a_vacuum_of_the_sdk_starts_by_its_meaning_and_not_by_its_name() {
    let robot = Sdk::new("v", "Vac")
        .is(Kind::VACUUM)
        .property("state", Property::status(), "Docked")
        .property("mood", Property::tone(), Tone::Ready)
        .property("power", Property::battery(), 77)
        .action(
            "go",
            ActionSpec::new("Go")
                .means(ActionMeaning::START)
                .ready(true),
        )
        .action(
            "halt",
            ActionSpec::new("Halt")
                .means(ActionMeaning::PAUSE)
                .ready(false),
        );
    let mut rig = Rig::home();
    rig.hear(News::Thing(shown("vac", "control", &robot)));
    rig.go_to("Vac");
    let wishes = rig.press(Key::Ok);
    assert!(
        matches!(&wishes[..], [open_cardputer_face::Wish::Act(Act { action: Do::Call { action, .. }, .. })] if action == "go")
    );
}

#[test]
fn a_viewer_sees_readings_and_cannot_write() {
    let mut rig = Rig::home();
    rig.hear(News::Thing(shown("hue", "view", &lamp())));
    rig.go_to("Desk");
    assert!(rig.press(Key::Right).is_empty());
    assert!(rig.press(Key::Ok).is_empty());
}

#[test]
fn a_property_that_needs_manage_is_a_reading_for_a_controller() {
    let guarded = Sdk::new("g", "Guard").property(
        "on",
        Property::on_off().writable().needs(Granted::Manage),
        true,
    );
    let mut rig = Rig::home();
    rig.hear(News::Thing(shown("x", "control", &guarded)));
    rig.go_to("Guard");
    assert!(rig.press(Key::Ok).is_empty());
    rig.hear(News::Thing(shown("x", "manage", &guarded)));
    assert_eq!(rig.press(Key::Ok).len(), 1);
}

#[test]
fn secrets_and_text_and_objects_are_left_out() {
    let odd = Sdk::new("o", "Odd")
        .property("token", Property::new(Schema::text()).secret(), "hunter2")
        .property("note", Property::new(Schema::text()).writable(), "hello")
        .property(
            "blob",
            Property::new(Schema::object([("a", Schema::text())], &["a"])),
            json!({ "a": "b" }),
        )
        .property(
            "level",
            Property::new(Schema::number(0.0, 9.0)).titled("Depth"),
            3,
        );
    let thing = shown("x", "control", &odd);
    assert_eq!(thing.facets.len(), 1);
    let mut face = Face::new(Settings::default());
    face.hear(News::Things(vec![thing]), 0);
    let mut canvas = open_cardputer_face::Canvas::new();
    face.draw(&mut canvas);
}

#[test]
fn an_act_is_the_act_of_the_sdk() {
    let mut rig = Rig::home();
    rig.go_to("Living room");
    let wishes = rig.press(Key::Right);
    let Some(open_cardputer_face::Wish::Act(act)) = wishes.first() else {
        panic!("an act")
    };
    let text = serde_json::to_string(act).unwrap();
    let theirs: open_home_protocol::Act = serde_json::from_str(&text).expect("the SDK reads it");
    assert_eq!(theirs.thing, "room-Living room");
    assert_eq!(
        theirs.plugin.as_ref().map(ToString::to_string).as_deref(),
        Some("hue")
    );
    assert_eq!(
        serde_json::to_value(&theirs).unwrap(),
        serde_json::to_value(act).unwrap()
    );
    let call = Act {
        plugin: "robot".into(),
        thing: "v".into(),
        action: Do::Call {
            action: "go".into(),
            input: json!({ "room": "a" }),
        },
    };
    let theirs: open_home_protocol::Act =
        serde_json::from_str(&serde_json::to_string(&call).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&theirs).unwrap(),
        serde_json::to_value(&call).unwrap()
    );
}

#[test]
fn every_meaning_of_the_sdk_is_known() {
    for word in Meaning::KNOWN {
        let schema = match word.as_str() {
            "on-off" => Schema::boolean(),
            "status" | "tone" => Schema::text(),
            _ => Schema::number(0.0, 100.0),
        };
        let sdk = Sdk::new("m", "M").property("p", Property::new(schema).means(word.clone()), 1);
        shown("x", "view", &sdk);
    }
}
