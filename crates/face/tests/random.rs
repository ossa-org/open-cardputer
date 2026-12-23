mod common;

use std::collections::HashMap;

use common::Rig;
use open_cardputer_face::{Act, Canvas, Do, Key, Level, News, Thing, Wish};
use serde_json::{Value, json};

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn one<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len() as u64) as usize]
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

#[derive(Clone, Debug)]
struct Plan {
    writable: bool,
    needed: Option<Level>,
    known: bool,
    min: Option<f64>,
    max: Option<f64>,
    whole: bool,
    options: Vec<Value>,
    boolean: bool,
    colour: Option<((f64, f64), (f64, f64))>,
}

struct Made {
    json: String,
    id: String,
    level: Level,
    props: HashMap<String, Plan>,
    actions: HashMap<String, (Option<Level>, bool)>,
}

fn text(dice: &mut Dice) -> String {
    match dice.below(6) {
        0 => String::new(),
        1 => "x".repeat(dice.below(3000) as usize),
        2 => "é語🙂".repeat(dice.below(400) as usize),
        3 => format!("t{}", dice.below(1000)),
        4 => "W".repeat(40),
        _ => "Lamp".into(),
    }
}

fn number(dice: &mut Dice) -> Value {
    let big = [
        1.7e308, -1.7e308, 1e30, -1e30, 0.0, 5e-324, 255.0, 256.0, 65536.0,
    ];
    match dice.below(4) {
        0 => json!(*dice.one(&big)),
        1 => json!(dice.below(400) as i64 - 100),
        2 => json!(dice.below(10_000) as f64 / 37.0 - 20.0),
        _ => json!(dice.below(100)),
    }
}

fn wrong(dice: &mut Dice) -> Value {
    match dice.below(7) {
        0 => Value::Null,
        1 => json!(true),
        2 => json!("text"),
        3 => json!([1, 2, 3]),
        4 => json!({"a": 1}),
        5 => number(dice),
        _ => json!(""),
    }
}

fn thing(dice: &mut Dice, index: usize) -> Made {
    let levels = ["view", "control", "manage", "owner"];
    let caller = *dice.one(&levels);
    let level = match caller {
        "view" => Level::View,
        "control" => Level::Control,
        "manage" => Level::Manage,
        _ => Level::View,
    };
    let count = *dice.one(&[0u64, 1, 2, 5, 12, 70, 300]) as usize;
    let mut props = serde_json::Map::new();
    let mut values = serde_json::Map::new();
    let mut plans = HashMap::new();
    for at in 0..count {
        let name = format!("p{at:03}");
        let kind = if count <= 2 && dice.chance(50) {
            7
        } else if dice.chance(20) {
            2
        } else {
            dice.below(8)
        };
        let mut plan = Plan {
            writable: dice.chance(70),
            needed: None,
            known: true,
            min: None,
            max: None,
            whole: false,
            options: Vec::new(),
            boolean: false,
            colour: None,
        };
        let mut schema = serde_json::Map::new();
        schema.insert("writable".into(), json!(plan.writable));
        if dice.chance(50) {
            schema.insert("title".into(), json!(text(dice)));
        }
        if dice.chance(30) {
            let units = ["%", "°C", "°F", "K", "lx"];
            schema.insert("unit".into(), json!(*dice.one(&units)));
        }
        if dice.chance(25) {
            let asked = *dice.one(&["view", "control", "manage", "owner", "root"]);
            schema.insert("level".into(), json!(asked));
            match asked {
                "view" => plan.needed = Some(Level::View),
                "control" => plan.needed = Some(Level::Control),
                "manage" => plan.needed = Some(Level::Manage),
                _ => plan.known = false,
            }
        }
        match kind {
            0..=2 => {
                let whole = kind == 2;
                plan.whole = whole;
                schema.insert(
                    "type".into(),
                    json!(if whole { "integer" } else { "number" }),
                );
                if dice.chance(60) {
                    let means = *dice.one(&["level", "color-temperature", "battery", "none"]);
                    schema.insert("means".into(), json!(means));
                }
                if dice.chance(75) {
                    let low = if dice.chance(60) {
                        json!(dice.below(4))
                    } else {
                        number(dice)
                    };
                    schema.insert("minimum".into(), low.clone());
                    plan.min = low.as_f64();
                }
                if dice.chance(75) {
                    let high = if dice.chance(60) {
                        json!(4 + dice.below(12))
                    } else {
                        number(dice)
                    };
                    schema.insert("maximum".into(), high.clone());
                    plan.max = high.as_f64();
                }
                if dice.chance(25) {
                    schema.insert(
                        "multipleOf".into(),
                        json!(*dice.one(&[0.0, 0.1, 1.0, 7.0, 1e30, -3.0])),
                    );
                }
            }
            3 => {
                schema.insert("type".into(), json!("boolean"));
                schema.insert("means".into(), json!(*dice.one(&["on-off", "none"])));
                plan.boolean = true;
            }
            4 => {
                schema.insert("type".into(), json!("string"));
                let many = *dice.one(&[0usize, 1, 3, 70, 300]);
                let options: Vec<Value> = (0..many).map(|i| json!(format!("o{i:03}"))).collect();
                plan.options = options.clone();
                schema.insert("enum".into(), Value::Array(options));
            }
            5 => {
                schema.insert("type".into(), json!("string"));
                let many = *dice.one(&[1usize, 4, 80]);
                let options: Vec<Value> = (0..many)
                    .map(|i| json!({"const": format!("c{i:03}"), "title": text(dice)}))
                    .collect();
                plan.options = (0..many).map(|i| json!(format!("c{i:03}"))).collect();
                schema.insert("oneOf".into(), Value::Array(options));
            }
            6 => {
                schema.insert("type".into(), json!("string"));
                schema.insert(
                    "means".into(),
                    json!(*dice.one(&["status", "tone", "weather.sky"])),
                );
            }
            _ if dice.chance(90) => {
                schema.insert("type".into(), json!("object"));
                schema.insert("means".into(), json!("color"));
                let mut parts = serde_json::Map::new();
                let mut spans = Vec::new();
                for (name, top) in [("hue", 360.0), ("saturation", 100.0)] {
                    let mut part = serde_json::Map::new();
                    part.insert("type".into(), json!("number"));
                    let (mut low, mut high) = (None, None);
                    if dice.chance(60) {
                        let one = *dice.one(&[0.0, 1.0, -50.0, 1e39, -1e39, 200.0]);
                        part.insert("minimum".into(), json!(one));
                        low = Some(one);
                    }
                    if dice.chance(60) {
                        let one = *dice.one(&[top, 255.0, 10.0, 1e39, 1000.0]);
                        part.insert("maximum".into(), json!(one));
                        high = Some(one);
                    }
                    let span = match (low, high) {
                        (Some(l), Some(h)) if h > l && ((h - l) as f32).is_finite() => (l, h),
                        _ => (0.0, top),
                    };
                    spans.push(span);
                    parts.insert(name.into(), Value::Object(part));
                }
                schema.insert("properties".into(), Value::Object(parts));
                plan.colour = Some((spans[0], spans[1]));
            }
            _ => {
                schema.insert("type".into(), json!("object"));
                schema.insert("means".into(), json!("weather.days"));
            }
        }
        let value = if plan.colour.is_some() && dice.chance(80) {
            let one =
                |dice: &mut Dice| *dice.one(&[0.0, 50.0, 359.0, 1e39, -1e39, 1e300, 100.0, 255.0]);
            json!({"hue": one(dice), "saturation": one(dice)})
        } else if dice.chance(60) {
            match kind {
                0..=2 => number(dice),
                3 => json!(dice.chance(50)),
                4 | 5 => plan.options.first().cloned().unwrap_or(json!("")),
                _ => json!(text(dice)),
            }
        } else {
            wrong(dice)
        };
        props.insert(name.clone(), Value::Object(schema));
        values.insert(name.clone(), value);
        plans.insert(name, plan);
    }
    let mut actions = serde_json::Map::new();
    let mut made_actions = HashMap::new();
    for at in 0..*dice.one(&[0u64, 2, 40]) {
        let name = format!("act{at:03}");
        let mut action = serde_json::Map::new();
        action.insert("title".into(), json!(text(dice)));
        let mut needed = None;
        let mut known = true;
        if dice.chance(30) {
            let asked = *dice.one(&["view", "control", "manage", "owner"]);
            action.insert("level".into(), json!(asked));
            match asked {
                "view" => needed = Some(Level::View),
                "control" => needed = Some(Level::Control),
                "manage" => needed = Some(Level::Manage),
                _ => known = false,
            }
        }
        if dice.chance(40) {
            action.insert(
                "input".into(),
                json!({"type": "string", "enum": ["a", "b", "c"]}),
            );
        }
        actions.insert(name.clone(), Value::Object(action));
        made_actions.insert(name, (needed, known));
    }
    let id = format!("thing-{index}");
    let json = json!({
        "plugin": format!("plugin-{}", dice.below(3)),
        "level": caller,
        "thing": {
            "id": id,
            "title": text(dice),
            "area": if dice.chance(50) { json!(text(dice)) } else { Value::Null },
            "properties": props,
            "values": values,
            "actions": actions,
        },
    });
    Made {
        json: json.to_string(),
        id,
        level,
        props: plans,
        actions: made_actions,
    }
}

fn reaches(level: Level, needed: Option<Level>, known: bool) -> bool {
    known && level >= needed.unwrap_or(Level::Control)
}

fn check(wishes: &[Wish], made: &HashMap<(String, String), Made>) -> (usize, usize, usize) {
    let (mut count, mut whole, mut colours) = (0, 0, 0);
    for wish in wishes {
        let Wish::Act(Act {
            plugin,
            thing,
            action,
        }) = wish
        else {
            continue;
        };
        count += 1;
        let one = made
            .get(&(plugin.clone(), thing.clone()))
            .unwrap_or_else(|| panic!("a write to a thing that is not there: {thing}"));
        match action {
            Do::Write { property, value } => {
                let plan = one
                    .props
                    .get(property)
                    .unwrap_or_else(|| panic!("no property {property}"));
                assert!(plan.writable, "{property} is not writable");
                assert!(
                    reaches(one.level, plan.needed, plan.known),
                    "{property} is out of reach"
                );
                if plan.boolean {
                    assert!(value.is_boolean(), "{value}");
                }
                if let Some((hue, saturation)) = plan.colour {
                    colours += 1;
                    let (h, s) = (value["hue"].as_f64(), value["saturation"].as_f64());
                    let (h, s) = (h.expect("a hue that is a number"), s.expect("a saturation"));
                    assert!(h >= hue.0 - 1.0 && h <= hue.1 + 1.0, "{h} not in {hue:?}");
                    assert!(
                        s >= saturation.0 - 1.0 && s <= saturation.1 + 1.0,
                        "{s} not in {saturation:?}"
                    );
                }
                if let Some(number) = value.as_f64() {
                    assert!(number.is_finite());
                    if plan.whole {
                        whole += 1;
                        assert_eq!(number, number.round(), "{value}");
                    }
                    if let (Some(low), Some(high)) = (plan.min, plan.max)
                        && low.abs() < 1e30
                        && high.abs() < 1e30
                    {
                        assert!(low <= high, "a write to a range turned the wrong way");
                        let slack = 1e-3 * (1.0 + high.abs().max(low.abs()));
                        assert!(
                            number >= low.ceil().min(low) - slack && number <= high + slack,
                            "{number} not in {low}..{high}"
                        );
                    }
                }
                if !plan.options.is_empty() {
                    assert!(plan.options.contains(value), "{value} is not a choice");
                }
            }
            Do::Call { action, .. } => {
                let (needed, known) = one
                    .actions
                    .get(action)
                    .unwrap_or_else(|| panic!("no action {action}"));
                assert!(
                    reaches(one.level, *needed, *known),
                    "{action} is out of reach"
                );
            }
        }
    }
    (count, whole, colours)
}

#[test]
fn random_things_and_keys_never_panic_and_never_write_outside_a_schema() {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let keys = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Ok,
        Key::Tab,
        Key::Esc,
        Key::Del,
        Key::Char('a'),
        Key::Char('é'),
    ];
    let movers = [
        Key::Left,
        Key::Right,
        Key::Right,
        Key::Ok,
        Key::Tab,
        Key::Down,
    ];
    let mut acts = 0;
    let mut drawn = 0;
    let (mut whole, mut colours) = (0, 0);
    for round in 0..6 {
        let mut rig = Rig::home();
        let mut canvas = Canvas::new();
        let mut known: HashMap<(String, String), Made> = HashMap::new();
        let mut list = Vec::new();
        for index in 0..12 {
            let made = thing(&mut dice, round * 10_000 + index);
            if let Ok(parsed) = Thing::parse(&made.json) {
                let key = (parsed.plugin.to_string(), made.id.clone());
                list.push(parsed);
                known.insert(key, made);
            }
        }
        rig.hear(News::Things(list));
        let mut fresh = 100;
        for step in 0..1200 {
            rig.now += dice.below(3000);
            let mut wishes = rig.face.tick(rig.now);
            let key = if dice.chance(75) {
                *dice.one(&movers)
            } else {
                *dice.one(&keys)
            };
            wishes.extend(rig.press(key));
            if dice.chance(5) {
                fresh += 1;
                let made = thing(&mut dice, round * 10_000 + fresh);
                if let Ok(parsed) = Thing::parse(&made.json) {
                    let key = (parsed.plugin.to_string(), made.id.clone());
                    known.insert(key, made);
                    wishes.extend(rig.hear(News::Thing(parsed)));
                }
            }
            let (n, w, c) = check(&wishes, &known);
            acts += n;
            whole += w;
            colours += c;
            if step % 12 == 0 {
                rig.face.draw(&mut canvas);
                let first = canvas.pixels()[0];
                drawn += usize::from(canvas.pixels().iter().any(|p| *p != first));
            }
        }
    }
    assert!(acts > 300, "only {acts} writes and calls were made");
    assert!(whole > 30, "only {whole} whole numbers were written");
    assert!(colours > 60, "only {colours} colours were written");
    assert!(drawn > 100, "only {drawn} screens had anything on them");
}
