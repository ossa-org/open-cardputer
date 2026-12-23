//! A thing as the screen needs it: only the fields that matter, read with serde, so that a home of
//! hundreds of things stays small. Unknown fields are ignored.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::facet::{self, Facet};
use crate::icons::Icon;

const WIND: [&str; 4] = ["km/h", "m/s", "mph", "kn"];
const TRAFFIC: [&str; 8] = ["b/s", "kb/s", "Mb/s", "Gb/s", "B/s", "kB/s", "MB/s", "GB/s"];

/// The most that is kept of one thing, and the rule for everything over it: it is left out. A text
/// is cut to `MAX_TEXT` bytes. A name or a value that a request must repeat exactly, and is longer
/// than that, is left out, or the thing is not read when it is the id of the thing.
pub const MAX_TEXT: usize = 256;
/// The most properties kept of a thing, in the order of their names.
pub const MAX_PROPS: usize = 64;
/// The most actions kept of a thing, in the order of their names.
pub const MAX_ACTIONS: usize = 32;
/// The most choices kept of a property or an action.
pub const MAX_CHOICES: usize = 64;
/// The most days kept of a forecast.
pub const MAX_DAYS: usize = 14;

/// A text of a plugin, cut to `MAX_TEXT` bytes at the end of a letter.
pub fn short(text: &str) -> Box<str> {
    if text.len() <= MAX_TEXT {
        return text.into();
    }
    let mut end = MAX_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}

/// What the one who looks may do with a thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    View,
    Control,
    Manage,
}

impl<'de> Deserialize<'de> for Level {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        Needed::deserialize(reader).map(|needed| needed.0.unwrap_or(Self::View))
    }
}

/// The level that a property or an action asks for. A level that is not known is out of reach.
#[derive(Debug, Clone, Copy, Default)]
struct Needed(Option<Level>);

impl<'de> Deserialize<'de> for Needed {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct One;
        impl<'de> Visitor<'de> for One {
            type Value = Needed;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a level")
            }
            fn visit_str<E>(self, v: &str) -> Result<Needed, E> {
                Ok(Needed(match v {
                    "view" => Some(Level::View),
                    "control" => Some(Level::Control),
                    "manage" => Some(Level::Manage),
                    _ => None,
                }))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Needed, E> {
                Ok(Needed(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Needed, E> {
                Ok(Needed(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Needed, E> {
                Ok(Needed(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Needed, E> {
                Ok(Needed(None))
            }
            fn visit_unit<E>(self) -> Result<Needed, E> {
                Ok(Needed(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Needed, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Needed(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Needed, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Needed(None))
            }
        }
        reader.deserialize_any(One)
    }
}

/// What a property stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Means {
    None,
    Battery,
    Colour,
    Warmth,
    Level,
    OnOff,
    Status,
    Tone,
    Sky,
    Days,
}

impl Means {
    fn of(word: Option<&str>) -> Self {
        match word {
            Some("battery") => Self::Battery,
            Some("color") => Self::Colour,
            Some("color-temperature") => Self::Warmth,
            Some("level") => Self::Level,
            Some("on-off") => Self::OnOff,
            Some("status") => Self::Status,
            Some("tone") => Self::Tone,
            Some("weather.sky") => Self::Sky,
            Some("weather.days") => Self::Days,
            _ => Self::None,
        }
    }
}

/// What an action stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Other,
    Start,
    Pause,
}

/// The sky, in the words of `weather.sky`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Fair,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Sleet,
    Snow,
    FreezingRain,
    Thunder,
}

/// The sky that a word of `weather.sky` names.
pub fn sky_of(word: &str) -> Option<Sky> {
    Sky::of(word)
}

impl Sky {
    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "clear" => Self::Clear,
            "fair" => Self::Fair,
            "cloudy" => Self::Cloudy,
            "fog" => Self::Fog,
            "drizzle" => Self::Drizzle,
            "rain" => Self::Rain,
            "sleet" => Self::Sleet,
            "snow" => Self::Snow,
            "freezing-rain" => Self::FreezingRain,
            "thunder" => Self::Thunder,
            _ => return None,
        })
    }

    /// The text that names it in the interface.
    pub fn word(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Fair => "Fair",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Fog",
            Self::Drizzle => "Drizzle",
            Self::Rain => "Rain",
            Self::Sleet => "Sleet",
            Self::Snow => "Snow",
            Self::FreezingRain => "Freezing rain",
            Self::Thunder => "Thunder",
        }
    }
}

/// One day of a forecast. The weekday counts from Monday as 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub weekday: u8,
    pub low: f32,
    pub high: f32,
    pub sky: Sky,
}

/// What a value is measured in.
#[derive(Debug, Clone, PartialEq)]
pub enum Unit {
    None,
    Percent,
    Celsius,
    Fahrenheit,
    Other(Box<str>),
}

impl Unit {
    fn of(text: Option<&str>) -> Self {
        match text {
            None | Some("") => Self::None,
            Some("%") => Self::Percent,
            Some("°C") => Self::Celsius,
            Some("°F") => Self::Fahrenheit,
            Some(other) => Self::Other(short(other)),
        }
    }

    pub fn is_temperature(&self) -> bool {
        matches!(self, Self::Celsius | Self::Fahrenheit)
    }
}

/// The icon that fits what a thing measures, for one that does not say what it is: a sky or a
/// temperature with wind is the weather, and data in a second goes through a router.
fn icon_of(props: &[Prop]) -> Option<Icon> {
    let measures = |units: &[&str]| {
        props
            .iter()
            .any(|p| matches!(&p.unit, Unit::Other(unit) if units.contains(&&**unit)))
    };
    let is_warm = props.iter().any(|p| p.unit.is_temperature());
    if props.iter().any(|p| p.means == Means::Sky) || is_warm && measures(&WIND) {
        Some(Icon::Weather)
    } else if is_warm {
        Some(Icon::Thermometer)
    } else {
        measures(&TRAFFIC).then_some(Icon::Router)
    }
}

/// A value that a choice stands for, as a plugin wrote it.
#[derive(Debug, Clone, PartialEq)]
pub enum Scalar {
    Text(Box<str>),
    Num(f64),
    Bool(bool),
    Other,
}

impl Scalar {
    /// The value as JSON, for sending it back.
    pub fn json(&self) -> serde_json::Value {
        match self {
            Self::Text(text) => text.to_string().into(),
            Self::Num(number) => {
                serde_json::Number::from_f64(*number).map_or(serde_json::Value::Null, Into::into)
            }
            Self::Bool(on) => (*on).into(),
            Self::Other => serde_json::Value::Null,
        }
    }
}

/// One of the values to choose from, with the title when it has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: Scalar,
    pub title: Option<Box<str>>,
}

/// Limits of a number. `NAN` means that the schema says nothing.
#[derive(Debug, Clone, Copy)]
pub struct Range {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub whole: bool,
}

impl PartialEq for Range {
    fn eq(&self, other: &Self) -> bool {
        let same = |a: f32, b: f32| a == b || (a.is_nan() && b.is_nan());
        self.whole == other.whole
            && same(self.min, other.min)
            && same(self.max, other.max)
            && same(self.step, other.step)
    }
}

impl Range {
    /// A range that the schema does not give.
    pub const NONE: Range = Range {
        min: f32::NAN,
        max: f32::NAN,
        step: f32::NAN,
        whole: false,
    };

    pub fn is_set(self) -> bool {
        self.min.is_finite() && self.max.is_finite() && self.max > self.min
    }
}

/// How far hue and saturation go in a schema of a color. A view of them always has 360 and 100.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub hue: (f32, f32),
    pub saturation: (f32, f32),
}

impl Palette {
    /// Hue in degrees and saturation in percent, from what the schema holds.
    pub fn to_view(self, hue: f32, saturation: f32) -> (f32, f32) {
        let scale = |v: f32, (low, high): (f32, f32), top: f32| (v - low) / (high - low) * top;
        (
            scale(hue, self.hue, 360.0).clamp(0.0, 360.0),
            scale(saturation, self.saturation, 100.0).clamp(0.0, 100.0),
        )
    }

    /// What the schema holds, from hue in degrees and saturation in percent.
    pub fn of_view(self, hue: f32, saturation: f32) -> (f32, f32) {
        let scale = |v: f32, (low, high): (f32, f32), top: f32| low + v / top * (high - low);
        (
            scale(hue.clamp(0.0, 360.0), self.hue, 360.0).round(),
            scale(saturation.clamp(0.0, 100.0), self.saturation, 100.0).round(),
        )
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            hue: (0.0, 360.0),
            saturation: (0.0, 100.0),
        }
    }
}

/// What kind of values a property takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Bool,
    Number(Range),
    Choice(Vec<Choice>),
    Colour(Palette),
    Text,
    Other,
}

/// What a property is now.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Text(Box<str>),
    Colour { hue: f32, saturation: f32 },
    Days(Vec<Day>),
    Other,
}

/// What a property is, apart from its value. Things of one kind share it.
#[derive(Debug, PartialEq)]
pub struct Spec {
    pub name: Box<str>,
    pub title: Option<Box<str>>,
    pub means: Means,
    pub unit: Unit,
    pub writable: bool,
    pub shape: Shape,
}

/// A property that the screen can use.
#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub spec: Rc<Spec>,
    pub value: Value,
}

impl Deref for Prop {
    type Target = Spec;

    fn deref(&self) -> &Spec {
        &self.spec
    }
}

/// What the input of an action is.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    None,
    Choice {
        field: Option<Box<str>>,
        title: Option<Box<str>>,
        options: Vec<Choice>,
    },
    Other,
}

/// What an action is, apart from whether it can be called now.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub name: Box<str>,
    pub title: Box<str>,
    pub does: Does,
    pub input: Input,
}

/// An action that the one who looks may call.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub plan: Rc<Plan>,
    pub ready: bool,
}

impl Deref for Action {
    type Target = Plan;

    fn deref(&self) -> &Plan {
        &self.plan
    }
}

/// What things share so that a hundred lamps take little: the specs of their properties, the plans
/// of their actions and the words that repeat.
#[derive(Debug, Default)]
pub struct Pool {
    specs: HashMap<Box<str>, Vec<Rc<Spec>>>,
    plans: HashMap<Box<str>, Vec<Rc<Plan>>>,
    texts: HashSet<Rc<str>>,
}

impl Pool {
    fn spec(&mut self, spec: Spec) -> Rc<Spec> {
        let list = self.specs.entry(spec.name.clone()).or_default();
        if let Some(found) = list.iter().find(|have| ***have == spec) {
            return Rc::clone(found);
        }
        let shared = Rc::new(spec);
        list.push(Rc::clone(&shared));
        shared
    }

    fn plan(&mut self, plan: Plan) -> Rc<Plan> {
        let list = self.plans.entry(plan.name.clone()).or_default();
        if let Some(found) = list.iter().find(|have| ***have == plan) {
            return Rc::clone(found);
        }
        let shared = Rc::new(plan);
        list.push(Rc::clone(&shared));
        shared
    }

    fn text(&mut self, text: &str) -> Rc<str> {
        if let Some(found) = self.texts.get(text) {
            return Rc::clone(found);
        }
        let shared: Rc<str> = text.into();
        self.texts.insert(Rc::clone(&shared));
        shared
    }

    /// Forgets what no living thing uses.
    pub(crate) fn prune(&mut self) {
        self.specs.retain(|_, list| {
            list.retain(|spec| Rc::strong_count(spec) > 1);
            !list.is_empty()
        });
        self.plans.retain(|_, list| {
            list.retain(|plan| Rc::strong_count(plan) > 1);
            !list.is_empty()
        });
        self.texts.retain(|text| Rc::strong_count(text) > 1);
    }

    /// Makes a thing that came from elsewhere share with the others.
    pub(crate) fn share(&mut self, thing: &mut Thing) {
        thing.plugin = self.text(&thing.plugin);
        thing.area = thing.area.take().map(|area| self.text(&area));
        for prop in &mut thing.props {
            let spec = Spec {
                name: prop.name.clone(),
                title: prop.title.clone(),
                means: prop.means,
                unit: prop.unit.clone(),
                writable: prop.writable,
                shape: prop.shape.clone(),
            };
            prop.spec = self.spec(spec);
        }
        for action in &mut thing.actions {
            let plan = Plan {
                name: action.name.clone(),
                title: action.title.clone(),
                does: action.does,
                input: action.input.clone(),
            };
            action.plan = self.plan(plan);
        }
    }

    /// Bytes that the shared parts hold, counting 8 bytes for each allocation.
    pub(crate) fn heap(&self) -> usize {
        let text = |s: &str| {
            if s.is_empty() {
                0
            } else {
                s.len().div_ceil(8) * 8 + 8
            }
        };
        let opt = |s: &Option<Box<str>>| s.as_deref().map_or(0, text);
        let vec = |len: usize, size: usize| {
            if len == 0 {
                0
            } else {
                (len * size).div_ceil(8) * 8 + 8
            }
        };
        let choice = |c: &Choice| {
            opt(&c.title)
                + if let Scalar::Text(t) = &c.value {
                    text(t)
                } else {
                    0
                }
        };
        let mut total = 0;
        for spec in self.specs.values().flatten() {
            total += 16 + size_of::<Spec>() + 8 + text(&spec.name) + opt(&spec.title);
            if let Unit::Other(unit) = &spec.unit {
                total += text(unit);
            }
            if let Shape::Choice(list) = &spec.shape {
                total += vec(list.capacity(), size_of::<Choice>())
                    + list.iter().map(choice).sum::<usize>();
            }
        }
        for plan in self.plans.values().flatten() {
            total += 16 + size_of::<Plan>() + 8 + text(&plan.name) + text(&plan.title);
            if let Input::Choice {
                field,
                title,
                options,
            } = &plan.input
            {
                total += opt(field) + opt(title) + vec(options.capacity(), size_of::<Choice>());
                total += options.iter().map(choice).sum::<usize>();
            }
        }
        total + self.texts.iter().map(|t| 24 + text(t)).sum::<usize>()
    }
}

/// A thing of a plugin, with the level the one who looks has on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub plugin: Rc<str>,
    pub id: Box<str>,
    pub title: Box<str>,
    pub area: Option<Rc<str>>,
    pub icon: Icon,
    pub available: bool,
    pub level: Level,
    pub props: Vec<Prop>,
    pub actions: Vec<Action>,
    pub facets: Vec<Facet>,
    pub(crate) at: u8,
    pub(crate) picks: Vec<u8>,
    pub(crate) fresh: bool,
}

impl Thing {
    /// Reads what the portal tells about one thing: `{ "plugin", "level", "thing": { .. } }`.
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        Self::parse_in(json, &mut Pool::default())
    }

    /// As [`Thing::parse`], sharing what repeats with the things read into the same pool.
    pub(crate) fn parse_in(json: &str, pool: &mut Pool) -> Result<Self, serde_json::Error> {
        let raw: Told = serde_json::from_str(json)?;
        raw.build(pool)
    }

    /// The thing that stands for the device itself: its battery and its screen.
    pub(crate) fn device(brightness: u8) -> Self {
        let prop = |name: &str, means: Means, value: Value| Prop {
            spec: Rc::new(Spec {
                name: name.into(),
                title: None,
                means,
                unit: Unit::Percent,
                writable: false,
                shape: Shape::Number(Range {
                    min: 0.0,
                    max: 100.0,
                    step: f32::NAN,
                    whole: false,
                }),
            }),
            value,
        };
        let battery = prop("battery", Means::Battery, Value::Null);
        Self {
            plugin: "".into(),
            id: "device".into(),
            title: "".into(),
            area: None,
            icon: Icon::Phone,
            available: true,
            level: Level::Manage,
            props: vec![
                battery,
                prop("brightness", Means::None, Value::Num(f64::from(brightness))),
            ],
            actions: Vec::new(),
            facets: vec![Facet::Battery { prop: 0 }, Facet::Screen, Facet::Disconnect],
            at: 0,
            picks: vec![u8::MAX; 3],
            fresh: false,
        }
    }

    pub fn same(&self, plugin: &str, id: &str) -> bool {
        &*self.plugin == plugin && &*self.id == id
    }

    pub fn prop(&self, at: u8) -> &Prop {
        &self.props[usize::from(at)]
    }

    pub fn action(&self, at: u8) -> &Action {
        &self.actions[usize::from(at)]
    }

    /// Whether a lamp or plug is on. A thing that cannot be switched is always on.
    pub fn is_on(&self) -> bool {
        self.props
            .iter()
            .find(|prop| prop.means == Means::OnOff)
            .is_none_or(|prop| prop.value != Value::Bool(false))
    }

    /// The number a property holds now, when it holds one.
    pub fn number(&self, name: &str) -> Option<f64> {
        match self.props.iter().find(|prop| &*prop.name == name)?.value {
            Value::Num(number) => Some(number),
            _ => None,
        }
    }

    /// The property that switches the thing, when a person may write it.
    pub fn power(&self) -> Option<u8> {
        let at = self
            .props
            .iter()
            .position(|p| p.means == Means::OnOff && p.writable && p.shape == Shape::Bool)?;
        u8::try_from(at).ok()
    }

    pub(crate) fn keep_view_of(&mut self, old: &Thing) {
        self.at = if usize::from(old.at) < self.facets.len() {
            old.at
        } else {
            0
        };
        if old.facets.len() == self.facets.len() {
            self.picks = old.picks.clone();
        }
    }
}

/// A thing as the portal tells it, before it is built into a [`Thing`]. It owns its text and has no
/// `Rc`, so it can come from another thread than the face. It holds only what the screen needs:
/// everything else is dropped while it is read.
#[derive(Debug, Deserialize)]
pub struct Told {
    plugin: String,
    #[serde(default = "view")]
    level: Level,
    thing: RawThing,
}

fn view() -> Level {
    Level::View
}

#[derive(Debug, Deserialize)]
struct RawThing {
    id: String,
    #[serde(deserialize_with = "clipped")]
    title: String,
    #[serde(default, deserialize_with = "clipped_some")]
    area: Option<String>,
    #[serde(default)]
    is: Vec<String>,
    #[serde(default = "yes")]
    available: bool,
    #[serde(default)]
    properties: BTreeMap<String, RawSchema>,
    #[serde(default)]
    actions: BTreeMap<String, RawAction>,
    #[serde(default)]
    values: BTreeMap<String, Wild>,
}

fn yes() -> bool {
    true
}

const TITLE: usize = 120;

fn clip(text: String) -> String {
    match text.char_indices().nth(TITLE) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

fn clipped<'de, D: Deserializer<'de>>(reader: D) -> Result<String, D::Error> {
    String::deserialize(reader).map(clip)
}

fn clipped_some<'de, D: Deserializer<'de>>(reader: D) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(reader).map(|text| text.map(clip))
}

/// What a schema says, as far as the face uses it. The schemas of the properties of a property are
/// read as [`Flat`] and the ones below it are not read at all, so the depth of what is read does not
/// follow the depth of what comes in.
#[derive(Debug, Deserialize, Default)]
struct Schema<Below> {
    #[serde(default, deserialize_with = "clipped_some")]
    title: Option<String>,
    #[serde(default)]
    means: Option<String>,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    writable: bool,
    #[serde(default)]
    secret: bool,
    #[serde(default)]
    level: Option<Needed>,
    #[serde(default, rename = "type")]
    kind: Named,
    #[serde(default)]
    minimum: Lenient,
    #[serde(default)]
    maximum: Lenient,
    #[serde(default, rename = "multipleOf")]
    step: Lenient,
    #[serde(default, rename = "enum")]
    options: Option<Vec<Scalar>>,
    #[serde(default, rename = "oneOf")]
    named: Option<Vec<RawOption>>,
    #[serde(default)]
    properties: Option<BTreeMap<String, Below>>,
}

type RawSchema = Schema<Flat>;
type Flat = Schema<Skipped>;

/// A schema that is not used: it is dropped as it is read.
#[derive(Debug, Default)]
struct Skipped;

impl<'de> Deserialize<'de> for Skipped {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        serde::de::IgnoredAny::deserialize(reader).map(|_| Skipped)
    }
}

#[derive(Debug, Deserialize)]
struct RawOption {
    #[serde(default, rename = "const")]
    value: Option<Scalar>,
    #[serde(default, deserialize_with = "clipped_some")]
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawAction {
    #[serde(deserialize_with = "clipped")]
    title: String,
    #[serde(default)]
    means: Option<String>,
    #[serde(default)]
    input: Option<RawSchema>,
    #[serde(default)]
    level: Option<Needed>,
    #[serde(default = "yes")]
    ready: bool,
}

/// A number that is read when it is one, and left out when it is anything else.
#[derive(Debug, Default, Clone, Copy)]
struct Lenient(Option<f64>);

impl<'de> Deserialize<'de> for Lenient {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct One;
        impl<'de> Visitor<'de> for One {
            type Value = Lenient;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("anything")
            }
            fn visit_f64<E>(self, v: f64) -> Result<Lenient, E> {
                Ok(Lenient(Some(v)))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Lenient, E> {
                Ok(Lenient(Some(v as f64)))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Lenient, E> {
                Ok(Lenient(Some(v as f64)))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Lenient, E> {
                Ok(Lenient(None))
            }
            fn visit_str<E>(self, _: &str) -> Result<Lenient, E> {
                Ok(Lenient(None))
            }
            fn visit_unit<E>(self) -> Result<Lenient, E> {
                Ok(Lenient(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Lenient, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Lenient(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Lenient, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Lenient(None))
            }
        }
        reader.deserialize_any(One)
    }
}

/// The name of a type, or the first of several that is not `null`.
#[derive(Debug, Default)]
struct Named(Option<Box<str>>);

impl<'de> Deserialize<'de> for Named {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct One;
        impl<'de> Visitor<'de> for One {
            type Value = Named;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a type")
            }
            fn visit_str<E>(self, v: &str) -> Result<Named, E> {
                Ok(Named(Some(v.into())))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Named, A::Error> {
                let mut found = None;
                while let Some(one) = seq.next_element::<Option<String>>()? {
                    if found.is_none() && one.as_deref().is_some_and(|name| name != "null") {
                        found = one.map(Into::into);
                    }
                }
                Ok(Named(found))
            }
        }
        reader.deserialize_any(One)
    }
}

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct One;
        impl<'de> Visitor<'de> for One {
            type Value = Scalar;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a value")
            }
            fn visit_str<E>(self, v: &str) -> Result<Scalar, E> {
                Ok(Scalar::Text(v.into()))
            }
            fn visit_bool<E>(self, v: bool) -> Result<Scalar, E> {
                Ok(Scalar::Bool(v))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Scalar, E> {
                Ok(Scalar::Num(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Scalar, E> {
                Ok(Scalar::Num(v as f64))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Scalar, E> {
                Ok(Scalar::Num(v as f64))
            }
            fn visit_unit<E>(self) -> Result<Scalar, E> {
                Ok(Scalar::Other)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Scalar, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Scalar::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Scalar, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Scalar::Other)
            }
        }
        reader.deserialize_any(One)
    }
}

/// The fields of an object that a color or a day of a forecast uses.
#[derive(Debug, Default)]
struct Fields {
    hue: Option<f64>,
    saturation: Option<f64>,
    date: Option<String>,
    low: Option<f64>,
    high: Option<f64>,
    sky: Option<String>,
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct One;
        impl<'de> Visitor<'de> for One {
            type Value = Fields;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut fields = Fields::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "hue" => fields.hue = map.next_value::<Lenient>()?.0,
                        "saturation" => fields.saturation = map.next_value::<Lenient>()?.0,
                        "low" => fields.low = map.next_value::<Lenient>()?.0,
                        "high" => fields.high = map.next_value::<Lenient>()?.0,
                        "date" => fields.date = map.next_value::<Option<String>>().ok().flatten(),
                        "sky" => fields.sky = map.next_value::<Option<String>>().ok().flatten(),
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(fields)
            }
            fn visit_unit<E>(self) -> Result<Fields, E> {
                Ok(Fields::default())
            }
            fn visit_bool<E>(self, _: bool) -> Result<Fields, E> {
                Ok(Fields::default())
            }
            fn visit_f64<E>(self, _: f64) -> Result<Fields, E> {
                Ok(Fields::default())
            }
            fn visit_i64<E>(self, _: i64) -> Result<Fields, E> {
                Ok(Fields::default())
            }
            fn visit_u64<E>(self, _: u64) -> Result<Fields, E> {
                Ok(Fields::default())
            }
            fn visit_str<E>(self, _: &str) -> Result<Fields, E> {
                Ok(Fields::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Fields, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Fields::default())
            }
        }
        reader.deserialize_any(One)
    }
}

/// A value before the schema says what it is.
#[derive(Debug)]
enum Wild {
    Null,
    Bool(bool),
    Num(f64),
    Text(Box<str>),
    Object(Fields),
    List(Vec<Fields>),
}

impl<'de> Deserialize<'de> for Wild {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct One;
        impl<'de> Visitor<'de> for One {
            type Value = Wild;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a value")
            }
            fn visit_unit<E>(self) -> Result<Wild, E> {
                Ok(Wild::Null)
            }
            fn visit_bool<E>(self, v: bool) -> Result<Wild, E> {
                Ok(Wild::Bool(v))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Wild, E> {
                Ok(Wild::Num(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Wild, E> {
                Ok(Wild::Num(v as f64))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Wild, E> {
                Ok(Wild::Num(v as f64))
            }
            fn visit_str<E>(self, v: &str) -> Result<Wild, E> {
                Ok(Wild::Text(v.into()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Wild, A::Error> {
                let mut items = Vec::new();
                while let Some(one) = seq.next_element::<Fields>()? {
                    items.push(one);
                }
                Ok(Wild::List(items))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Wild, A::Error> {
                Fields::deserialize(de::value::MapAccessDeserializer::new(map)).map(Wild::Object)
            }
        }
        reader.deserialize_any(One)
    }
}

/// Monday is 0, from a date such as `2026-12-23`.
fn weekday(date: &str) -> Option<u8> {
    let mut parts = date.get(..10)?.split('-');
    let (year, month, day): (i32, usize, i32) = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };
    let sunday_first =
        (year + year / 4 - year / 100 + year / 400 + SHIFT[month - 1] + day).rem_euclid(7);
    Some(((sunday_first + 6) % 7) as u8)
}

fn convert(wild: Wild) -> Value {
    match wild {
        Wild::Null => Value::Null,
        Wild::Bool(on) => Value::Bool(on),
        Wild::Num(number) => Value::Num(number),
        Wild::Text(text) => Value::Text(short(&text)),
        Wild::Object(fields) => match (fields.hue, fields.saturation) {
            (Some(hue), Some(saturation))
                if (hue as f32).is_finite() && (saturation as f32).is_finite() =>
            {
                Value::Colour {
                    hue: hue as f32,
                    saturation: saturation as f32,
                }
            }
            _ => Value::Other,
        },
        Wild::List(items) => {
            let days: Vec<Day> = items
                .iter()
                .take(MAX_DAYS)
                .filter_map(|one| {
                    Some(Day {
                        weekday: weekday(one.date.as_deref()?)?,
                        low: one.low? as f32,
                        high: one.high? as f32,
                        sky: Sky::of(one.sky.as_deref()?)?,
                    })
                })
                .collect();
            if days.is_empty() {
                Value::Other
            } else {
                Value::Days(days)
            }
        }
    }
}

fn keeps(value: &Scalar) -> bool {
    match value {
        Scalar::Text(text) => text.len() <= MAX_TEXT,
        Scalar::Other => false,
        _ => true,
    }
}

fn choices<Below>(schema: &Schema<Below>) -> Option<Vec<Choice>> {
    if let Some(options) = &schema.options {
        return Some(
            options
                .iter()
                .filter(|one| keeps(one))
                .take(MAX_CHOICES)
                .map(|value| Choice {
                    value: value.clone(),
                    title: None,
                })
                .collect(),
        );
    }
    let named = schema.named.as_ref()?;
    if named.is_empty() || named.iter().any(|one| one.value.is_none()) {
        return None;
    }
    Some(
        named
            .iter()
            .filter_map(|one| {
                Some(Choice {
                    value: one.value.clone().filter(keeps)?,
                    title: one.title.as_deref().map(short),
                })
            })
            .take(MAX_CHOICES)
            .collect(),
    )
}

fn shape_of(schema: &RawSchema) -> Shape {
    if let Some(list) = choices(schema) {
        return Shape::Choice(list);
    }
    let nan = |v: Lenient| v.0.map_or(f32::NAN, |n| n as f32);
    match schema.kind.0.as_deref() {
        Some("boolean") => Shape::Bool,
        Some(kind @ ("number" | "integer")) => Shape::Number(Range {
            min: nan(schema.minimum),
            max: nan(schema.maximum),
            step: nan(schema.step),
            whole: kind == "integer",
        }),
        Some("string") => Shape::Text,
        Some("object") => {
            let fields = schema.properties.as_ref();
            match (
                fields.and_then(|f| f.get("hue")),
                fields.and_then(|f| f.get("saturation")),
            ) {
                (Some(hue), Some(saturation)) => {
                    let span = |part: &Flat, top: f32| match (part.minimum.0, part.maximum.0) {
                        (Some(low), Some(high))
                            if high > low && ((high - low) as f32).is_finite() =>
                        {
                            (low as f32, high as f32)
                        }
                        _ => (0.0, top),
                    };
                    Shape::Colour(Palette {
                        hue: span(hue, 360.0),
                        saturation: span(saturation, 100.0),
                    })
                }
                _ => Shape::Other,
            }
        }
        _ => Shape::Other,
    }
}

impl Told {
    pub(crate) fn build(self, pool: &mut Pool) -> Result<Thing, serde_json::Error> {
        let Told {
            plugin,
            level,
            thing,
        } = self;
        if plugin.len() > MAX_TEXT || thing.id.len() > MAX_TEXT {
            return Err(de::Error::custom("a name is too long"));
        }
        let reaches = |needed: Option<Needed>| match needed {
            None => level >= Level::Control,
            Some(Needed(known)) => known.is_some_and(|known| level >= known),
        };
        let mut values = thing.values;
        let mut props = Vec::new();
        let mut entries: Vec<_> = thing
            .properties
            .into_iter()
            .filter(|(name, schema)| !schema.secret && name.len() <= MAX_TEXT)
            .collect();
        if entries.len() > MAX_PROPS {
            entries.sort_by_key(|(_, schema)| {
                !(schema.writable || Means::of(schema.means.as_deref()) != Means::None)
            });
            entries.truncate(MAX_PROPS);
            entries.sort_by(|a, b| a.0.cmp(&b.0));
        }
        for (name, schema) in entries {
            let shape = shape_of(&schema);
            let value = values.remove(&name).map_or(Value::Null, convert);
            let spec = Spec {
                title: schema.title.as_deref().map(short),
                means: Means::of(schema.means.as_deref()),
                unit: Unit::of(schema.unit.as_deref()),
                writable: schema.writable && reaches(schema.level),
                name: name.into(),
                shape,
            };
            props.push(Prop {
                spec: pool.spec(spec),
                value,
            });
        }
        let mut actions = Vec::new();
        for (name, action) in thing.actions {
            if !reaches(action.level) || name.len() > MAX_TEXT {
                continue;
            }
            if actions.len() == MAX_ACTIONS {
                break;
            }
            let input = match &action.input {
                None => Input::None,
                Some(schema) => match choices(schema) {
                    Some(options) => Input::Choice {
                        field: None,
                        title: schema.title.as_deref().map(short),
                        options,
                    },
                    None => one_field(schema).unwrap_or(Input::Other),
                },
            };
            let plan = Plan {
                title: short(&action.title),
                does: match action.means.as_deref() {
                    Some("start") => Does::Start,
                    Some("pause") => Does::Pause,
                    _ => Does::Other,
                },
                name: name.into(),
                input,
            };
            actions.push(Action {
                plan: pool.plan(plan),
                ready: action.ready,
            });
        }
        let icon = thing
            .is
            .iter()
            .find_map(|kind| Icon::of_kind(kind))
            .or_else(|| icon_of(&props))
            .unwrap_or(match thing.is.iter().any(|kind| *kind == "sensor") {
                true => Icon::Gauge,
                false => Icon::Thing,
            });
        let mut built = Thing {
            plugin: pool.text(&plugin),
            id: thing.id.into(),
            title: short(&thing.title),
            area: thing
                .area
                .filter(|area| !area.is_empty())
                .map(|area| pool.text(&short(&area))),
            icon,
            available: thing.available,
            level,
            props,
            actions,
            facets: Vec::new(),
            at: 0,
            picks: Vec::new(),
            fresh: false,
        };
        built.facets = facet::of(&built);
        built.picks = vec![u8::MAX; built.facets.len()];
        Ok(built)
    }
}

fn one_field(schema: &RawSchema) -> Option<Input> {
    let fields = schema
        .properties
        .as_ref()
        .filter(|fields| fields.len() == 1)?;
    let (name, part) = fields.iter().next()?;
    let options = choices(part)?;
    Some(Input::Choice {
        field: Some(name.as_str().into()),
        title: part.title.as_deref().map(short),
        options,
    })
}

impl Thing {
    /// Bytes that a thing holds on the heap, counting 8 bytes for each allocation. What it shares
    /// is counted with the pool.
    pub(crate) fn heap(&self) -> usize {
        let text = |s: &str| {
            if s.is_empty() {
                0
            } else {
                s.len().div_ceil(8) * 8 + 8
            }
        };
        let vec = |len: usize, size: usize| {
            if len == 0 {
                0
            } else {
                (len * size).div_ceil(8) * 8 + 8
            }
        };
        let mut total = text(&self.id) + text(&self.title);
        total += vec(self.props.capacity(), size_of::<Prop>())
            + vec(self.actions.capacity(), size_of::<Action>());
        total += vec(self.facets.capacity(), size_of::<Facet>()) + vec(self.picks.capacity(), 1);
        for prop in &self.props {
            total += match &prop.value {
                Value::Text(t) => text(t),
                Value::Days(days) => vec(days.capacity(), size_of::<Day>()),
                _ => 0,
            };
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read<T: serde::de::DeserializeOwned>(json: &str) -> T {
        serde_json::from_str(json).expect("it reads")
    }

    #[test]
    fn a_thing_that_only_measures_gets_the_icon_of_what_it_measures() {
        let icon = |is: &str, units: &[&str]| {
            let properties: BTreeMap<_, _> = units
                .iter()
                .enumerate()
                .map(|(at, unit)| {
                    let property = serde_json::json!({ "type": "number", "unit": unit });
                    (format!("p{at}"), property)
                })
                .collect();
            let text = serde_json::json!({
                "plugin": "p", "level": "view",
                "thing": { "id": "t", "title": "T", "is": [is], "properties": properties, "values": {} },
            });
            Thing::parse(&text.to_string()).expect("a thing").icon
        };
        assert_eq!(icon("sensor", &["°C", "%", "hPa", "km/h"]), Icon::Weather);
        assert_eq!(icon("sensor", &["°C", "%"]), Icon::Thermometer);
        assert_eq!(icon("sensor", &["Mb/s", "Mb/s", "GB", "%"]), Icon::Router);
        assert_eq!(icon("sensor", &["ppm"]), Icon::Gauge);
        assert_eq!(icon("koi-pond", &["ppm"]), Icon::Thing);
        assert_eq!(icon("switch", &["°C"]), Icon::Plug);
    }

    #[test]
    fn a_level_of_any_other_kind_is_out_of_reach() {
        for odd in [
            "true",
            "-3",
            "3",
            "1.5",
            "null",
            "[1, [2]]",
            "{\"a\": 1}",
            "\"root\"",
        ] {
            assert!(read::<Needed>(odd).0.is_none(), "{odd}");
        }
        assert_eq!(read::<Needed>("\"manage\"").0, Some(Level::Manage));
    }

    #[test]
    fn a_number_that_is_anything_else_is_left_out() {
        for odd in ["true", "\"x\"", "null", "[1, 2]", "{\"a\": [1]}"] {
            assert!(read::<Lenient>(odd).0.is_none(), "{odd}");
        }
        assert_eq!(read::<Lenient>("-2").0, Some(-2.0));
        assert_eq!(read::<Lenient>("2.5").0, Some(2.5));
    }

    #[test]
    fn a_type_is_a_name_or_the_first_name_that_is_not_null() {
        assert_eq!(
            read::<Named>("[\"null\", \"string\"]").0.as_deref(),
            Some("string")
        );
        assert_eq!(read::<Named>("\"integer\"").0.as_deref(), Some("integer"));
    }

    #[test]
    fn a_value_of_a_kind_that_is_not_expected_is_other_and_a_number_is_a_number() {
        for odd in ["null", "[1, 2]", "{\"a\": {}}"] {
            assert!(matches!(read::<Scalar>(odd), Scalar::Other), "{odd}");
        }
        assert!(matches!(read::<Scalar>("-4"), Scalar::Num(n) if n == -4.0));
        assert_eq!(Scalar::Num(f64::NAN).json(), serde_json::Value::Null);
        assert_eq!(Scalar::Other.json(), serde_json::Value::Null);
    }

    #[test]
    fn a_thing_reads_the_same_from_a_text_and_byte_by_byte_from_a_stream() {
        for text in crate::demo::things() {
            let whole = Thing::parse(&text).expect("a thing");
            let told: Told = serde_json::from_reader(text.as_bytes()).expect("a thing");
            let read = told.build(&mut Pool::default()).expect("a thing");
            assert_eq!(format!("{whole:?}"), format!("{read:?}"));
        }
        for (word, level) in [
            ("view", Level::View),
            ("control", Level::Control),
            ("manage", Level::Manage),
            ("owner", Level::View),
        ] {
            let text = format!("\"{word}\"");
            let read: Level = serde_json::from_reader(text.as_bytes()).expect("a level");
            assert_eq!(read, level);
        }
        assert_eq!(read::<Level>("[1]"), Level::View);
    }

    #[test]
    fn fields_of_another_kind_are_empty() {
        for odd in ["null", "true", "1.5", "-1", "3", "\"x\"", "[1, 2]"] {
            let fields = read::<Fields>(odd);
            assert!(fields.hue.is_none() && fields.date.is_none(), "{odd}");
        }
    }
}
