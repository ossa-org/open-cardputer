//! A made-up home, for the simulator, the pictures and the tests: rooms and lamps like those of
//! Hue, a plug, the weather, a robot and a router. Texts of plugins are in English, and the words
//! of Polish are what the runtime would bring.

use serde_json::{Value, json};

use crate::{Face, Home, Key, Language, Network, News, Settings, Thing};

fn level() -> Value {
    json!({ "type": "number", "minimum": 1, "maximum": 100, "means": "level", "unit": "%", "title": "Brightness", "writable": true })
}

fn on_off() -> Value {
    json!({ "type": "boolean", "means": "on-off", "writable": true })
}

fn scenes(names: &[&str]) -> Value {
    let options: Vec<Value> = names.iter().enumerate().map(|(i, name)| json!({ "const": format!("0b6f1d2e-5c3a-4e8b-9a47-{i:012}"), "title": name })).collect();
    json!({ "title": "Set a scene", "input": { "type": "object", "required": ["scene"], "properties": { "scene": { "title": "Scene", "oneOf": options } } } })
}

fn shown(plugin: &str, level: &str, thing: Value) -> String {
    json!({ "plugin": plugin, "level": level, "thing": thing }).to_string()
}

/// A room of lights, with its scenes.
pub fn room(name: &str, brightness: u32, on: bool, scene_names: &[&str]) -> String {
    shown(
        "hue",
        "control",
        json!({
            "id": format!("room-{name}"), "title": name, "area": name, "is": ["light"],
            "properties": { "on": on_off(), "brightness": level() },
            "values": { "on": on, "brightness": brightness },
            "actions": { "scene": scenes(scene_names) },
        }),
    )
}

/// The lamp on the sofa. A color of its own when `colour` is set, and white of 2700 K otherwise.
pub fn sofa(colour: Option<(u32, u32)>) -> String {
    let hue = json!({ "type": "number", "minimum": 0, "maximum": 360 });
    let saturation = json!({ "type": "number", "minimum": 0, "maximum": 100 });
    let effects: Vec<Value> = [
        ("no_effect", "None"),
        ("candle", "Candle"),
        ("fire", "Fireplace"),
        ("opal", "Opal"),
    ]
    .iter()
    .map(|(v, t)| json!({ "const": v, "title": t }))
    .collect();
    shown(
        "hue",
        "control",
        json!({
            "id": "lamp-sofa", "title": "Sofa", "area": "Living room", "is": ["lamp", "light"],
            "properties": {
                "on": on_off(), "brightness": level(),
                "color": { "type": "object", "means": "color", "title": "Color", "writable": true, "required": ["hue", "saturation"], "properties": { "hue": hue, "saturation": saturation } },
                "warmth": { "type": "number", "minimum": 2000, "maximum": 6500, "means": "color-temperature", "unit": "K", "title": "Warmth", "writable": true },
                "effect": { "title": "Effect", "writable": true, "oneOf": effects },
            },
            "values": {
                "on": true, "brightness": 55, "effect": "no_effect",
                "color": colour.map_or(Value::Null, |(h, s)| json!({ "hue": h, "saturation": s })),
                "warmth": if colour.is_some() { Value::Null } else { json!(2700) },
            },
        }),
    )
}

/// A plug that only switches.
pub fn plug(name: &str, on: bool) -> String {
    shown(
        "plugs",
        "control",
        json!({
            "id": format!("plug-{name}"), "title": name, "is": ["switch"],
            "properties": { "on": on_off() }, "values": { "on": on },
        }),
    )
}

/// The weather outside, with a sky and the next days.
pub fn weather(sky: &str, temperature: f64, warning: Option<&str>) -> String {
    let days = json!([
        { "date": "2026-12-23", "sky": "snow", "high": 1, "low": -4 },
        { "date": "2026-12-24", "sky": "cloudy", "high": 2, "low": -3 },
        { "date": "2026-12-25", "sky": "clear", "high": -1, "low": -8 },
        { "date": "2026-12-26", "sky": "rain", "high": 4, "low": 0 },
    ]);
    let mut properties = json!({
        "sky": { "type": "string", "means": "weather.sky" },
        "days": { "type": "array", "means": "weather.days", "unit": "°C" },
        "temperature": { "type": "number", "unit": "°C", "title": "Temperature" },
        "air": { "type": "string", "title": "Air" },
        "breeze": { "type": "number", "unit": "km/h", "title": "Wind" },
        "humidity": { "type": "number", "unit": "%", "title": "Humidity" },
    });
    let mut values = json!({ "sky": sky, "days": days, "temperature": temperature, "air": "Good", "breeze": 14, "humidity": 86 });
    if let Some(text) = warning {
        properties["status"] = json!({ "type": "string", "means": "status" });
        properties["tone"] = json!({ "type": "string", "means": "tone", "enum": ["active", "off", "ready", "waiting", "warning"] });
        values["status"] = json!(text);
        values["tone"] = json!("warning");
    }
    shown(
        "weather",
        "view",
        json!({ "id": "outside", "title": "Outside", "is": ["weather"], "properties": properties, "values": values }),
    )
}

/// A place of a weather plugin that only says that it measures, without a sky.
pub fn place() -> String {
    shown(
        "weather",
        "view",
        json!({
            "id": "balcony", "title": "Balcony", "is": ["sensor"],
            "properties": {
                "temperature": { "type": "number", "unit": "°C", "title": "Temperature" },
                "wind": { "type": "number", "unit": "km/h", "title": "Wind" },
            },
            "values": { "temperature": 4, "wind": 11 },
        }),
    )
}

/// A vacuum robot that is docked, or cleaning with a battery of a given level.
pub fn robot(cleaning: bool, battery: u32) -> String {
    let rooms: Vec<Value> = ["Kitchen", "Living room", "Bathroom"]
        .iter()
        .map(|r| json!({ "const": r.to_lowercase(), "title": r }))
        .collect();
    shown(
        "robot",
        "control",
        json!({
            "id": "vacuum", "title": "Robot", "is": ["vacuum"],
            "properties": {
                "status": { "type": "string", "means": "status" },
                "tone": { "type": "string", "means": "tone", "enum": ["active", "off", "ready", "waiting", "warning"] },
                "battery": { "type": "number", "minimum": 0, "maximum": 100, "means": "battery", "unit": "%", "title": "Battery" },
            },
            "values": { "status": if cleaning { "Cleaning" } else { "Docked" }, "tone": if cleaning { "active" } else { "ready" }, "battery": battery },
            "actions": {
                "start": { "title": "Start", "means": "start", "ready": !cleaning },
                "pause": { "title": "Pause", "means": "pause", "ready": cleaning },
                "rooms": { "title": "Clean a room", "input": { "type": "object", "properties": { "room": { "oneOf": rooms } } } },
            },
        }),
    )
}

/// A router that only reports.
pub fn router() -> String {
    shown(
        "router",
        "view",
        json!({
            "id": "router", "title": "Router", "is": ["router"],
            "properties": {
                "download": { "type": "number", "unit": "Mb/s", "title": "Download" },
                "upload": { "type": "number", "unit": "Mb/s", "title": "Upload" },
                "usage": { "type": "number", "unit": "%", "title": "Processor" },
            },
            "values": { "download": 84, "upload": 12, "usage": 9 },
        }),
    )
}

/// The things of the home, as the portal tells them.
pub fn things() -> Vec<String> {
    vec![
        room(
            "Living room",
            70,
            true,
            &["Relax", "Read", "Movie", "Aurora"],
        ),
        sofa(Some((215, 88))),
        room("Kitchen", 100, true, &["Cook", "Relax", "Night"]),
        room("Bedroom", 30, false, &["Relax", "Night"]),
        plug("Christmas tree", true),
        weather("snow", -2.0, None),
        robot(false, 96),
        router(),
    ]
}

/// What a runtime brings to turn the texts of plugins into Polish.
pub fn polish() -> Vec<(String, String)> {
    [
        ("Brightness", "Jasność"),
        ("Warmth", "Ciepło"),
        ("Color", "Kolor"),
        ("Effect", "Efekt"),
        ("Set a scene", "Scena"),
        ("Scene", "Scena"),
        ("None", "Brak"),
        ("Candle", "Świeca"),
        ("Fireplace", "Kominek"),
        ("Opal", "Opal"),
        ("Docked", "W bazie"),
        ("Cleaning", "Sprząta"),
        ("Clean a room", "Posprzątaj pokój"),
        ("Temperature", "Temperatura"),
        ("Air", "Powietrze"),
        ("Good", "Dobre"),
        ("Wind", "Wiatr"),
        ("Humidity", "Wilgotność"),
        ("Download", "Pobieranie"),
        ("Upload", "Wysyłanie"),
        ("Processor", "Procesor"),
        ("Outside", "Na dworze"),
        ("Ice", "Oblodzenie"),
    ]
    .iter()
    .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
    .collect()
}

fn parse(texts: &[String]) -> Vec<Thing> {
    texts
        .iter()
        .map(|text| Thing::parse(text).expect("the made-up things are valid"))
        .collect()
}

/// The networks around, the strongest first.
pub fn networks() -> Vec<Network> {
    [
        ("Home", 90, true),
        ("Home guests", 70, true),
        ("Neighbour 5", 40, true),
    ]
    .iter()
    .map(|(name, strength, secured)| Network {
        name: (*name).to_owned(),
        strength: *strength,
        secured: *secured,
    })
    .collect()
}

/// Homes found on the network.
pub fn homes() -> Vec<Home> {
    vec![
        Home {
            id: "home".to_owned(),
            name: "Home".to_owned(),
        },
        Home {
            id: "cottage".to_owned(),
            name: "Cottage".to_owned(),
        },
    ]
}

/// A face with the home, as it is after pairing.
pub fn face(language: Language) -> Face {
    let mut face = Face::new(Settings {
        language,
        fahrenheit: false,
        brightness: 60,
    });
    if language == Language::Pl {
        face.hear(News::Words(polish()), 0);
    }
    face.hear(
        News::Battery {
            percent: 82,
            charging: false,
        },
        0,
    );
    face.hear(News::Things(parse(&things())), 0);
    face
}

/// Lets the animations end.
pub fn settle(face: &mut Face, now: &mut u64) {
    *now += 2500;
    face.tick(*now);
}

/// Turns the cards until the one with this title is on top.
pub fn go_to(face: &mut Face, title: &str, now: &mut u64) {
    for _ in 0..face.things().len() + 1 {
        let on = face.current().map(|thing| thing.title.to_string());
        if on.as_deref() == Some(title) || (title.is_empty() && on.is_none()) {
            break;
        }
        face.press(Key::Down, *now);
        settle(face, now);
    }
}

fn typed(face: &mut Face, text: &str, now: u64) {
    for c in text.chars() {
        face.press(Key::Char(c), now);
    }
}

/// Every screen of the mockup and a few more, each as a face to draw.
pub fn screens() -> Vec<(&'static str, Face)> {
    let mut all = Vec::new();
    let mut add = |name: &'static str, build: &dyn Fn(&mut Face, &mut u64)| {
        let mut face = face(Language::En);
        let mut now = 1000;
        build(&mut face, &mut now);
        settle(&mut face, &mut now);
        all.push((name, face));
    };
    let news = |face: &mut Face, text: String, now: u64| {
        face.hear(News::Thing(Thing::parse(&text).expect("valid")), now);
    };
    add("room", &|f, n| go_to(f, "Living room", n));
    add("off", &|f, n| go_to(f, "Bedroom", n));
    add("scene", &|f, n| {
        go_to(f, "Living room", n);
        f.press(Key::Tab, *n);
    });
    add("colours", &|f, n| {
        news(f, sofa(Some((270, 88))), *n);
        go_to(f, "Sofa", n);
        f.press(Key::Tab, *n);
    });
    add("palette", &|f, n| {
        news(f, sofa(Some((288, 64))), *n);
        go_to(f, "Sofa", n);
        f.press(Key::Tab, *n);
        f.press(Key::Ok, *n);
    });
    add("warmth", &|f, n| {
        news(f, sofa(None), *n);
        go_to(f, "Sofa", n);
        f.press(Key::Tab, *n);
        f.press(Key::Tab, *n);
    });
    add("robot-docked", &|f, n| go_to(f, "Robot", n));
    add("robot-working", &|f, n| {
        news(f, robot(true, 71), *n);
        go_to(f, "Robot", n);
    });
    add("robot-room", &|f, n| {
        go_to(f, "Robot", n);
        f.press(Key::Tab, *n);
    });
    add("router", &|f, n| go_to(f, "Router", n));
    add("plug", &|f, n| go_to(f, "Christmas tree", n));
    add("place", &|f, n| {
        news(f, place(), *n);
        go_to(f, "Balcony", n);
    });
    add("device", &|f, n| {
        go_to(f, "", n);
        f.press(Key::Tab, *n);
    });
    add("snow", &|f, n| go_to(f, "Outside", n));
    add("sun", &|f, n| {
        news(f, weather("clear", 24.0, None), *n);
        go_to(f, "Outside", n);
    });
    add("days", &|f, n| {
        go_to(f, "Outside", n);
        f.press(Key::Tab, *n);
    });
    add("warning", &|f, n| {
        news(f, weather("snow", -2.0, Some("Ice")), *n);
        go_to(f, "Outside", n);
    });
    add("search", &|f, n| typed(f, "s", *n));
    add("connecting", &|f, _| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
    });
    add("scanning", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Networks(networks()), *n);
        f.press(Key::Esc, *n);
    });
    add("wifi", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Networks(networks()), *n);
    });
    add("password", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Networks(networks()), *n);
        f.press(Key::Ok, *n);
        typed(f, "green-cat-4", *n);
    });
    add("searching", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Searching, *n);
    });
    add("homes", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Homes(homes()), *n);
    });
    add("waiting", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Waiting, *n);
    });
    add("pairing", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Code("7K4 M2P".to_owned()), *n);
    });
    add("paired", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Paired, *n);
    });
    add("unreachable", &|f, n| {
        let text = sofa(None).replace(
            "\"id\":\"lamp-sofa\"",
            "\"id\":\"lamp-sofa\",\"available\":false",
        );
        let mut value: Value = serde_json::from_str(&text).expect("json");
        value["thing"]["available"] = json!(false);
        news(f, value.to_string(), *n);
        go_to(f, "Sofa", n);
    });
    add("lost", &|f, n| {
        f.hear(News::Lost, *n);
    });
    add("no-home", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Homes(Vec::new()), *n);
    });
    add("stranger", &|f, n| {
        f.hear(News::Stranger, *n);
    });
    add("address", &|f, n| {
        *f = Face::new(Settings {
            language: Language::Pl,
            ..Settings::default()
        });
        f.hear(News::Homes(Vec::new()), *n);
        for c in "192.168.1.20".chars() {
            f.press(Key::Char(c), *n);
        }
    });
    add("no-wifi", &|f, n| {
        *f = Face::new(Settings {
            language: Language::En,
            ..Settings::default()
        });
        f.hear(News::Networks(Vec::new()), *n);
    });
    add("polish", &|f, n| {
        *f = face(Language::Pl);
        go_to(f, "Outside", n);
    });
    all
}
