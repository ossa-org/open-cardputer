//! How a facet of a thing looks on a card: what is filled, what it says, and what the keys do.

use crate::colour::Colour;
use crate::facet::{self, Facet};
use crate::model::{
    Choice, Day, Input, Means, Palette, Range, Scalar, Shape, Sky, Thing, Unit, Value,
};
use crate::words::{Words, label_of};

/// The predefined colors of a lamp, with the hue of each. Saturation is always 88.
pub const HUES: [(&str, f32); 8] = [
    ("Red", 0.0),
    ("Orange", 28.0),
    ("Yellow", 50.0),
    ("Green", 130.0),
    ("Turquoise", 175.0),
    ("Blue", 215.0),
    ("Purple", 270.0),
    ("Pink", 325.0),
];
pub const TONE_SATURATION: f32 = 88.0;

/// What the card needs from the rest of the face.
#[derive(Debug, Clone, Copy)]
pub struct Ctx<'a> {
    pub words: &'a Words,
    pub fahrenheit: bool,
    pub charging: bool,
    pub confirm: bool,
}

/// Which sign the OK key shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    None,
    Play,
    Pause,
}

/// One day of a forecast as it is written on the card.
#[derive(Debug, Clone, PartialEq)]
pub struct DayText {
    pub name: String,
    pub sky: Sky,
    pub high: String,
    pub low: String,
}

/// What a card shows for one facet.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub fill: f32,
    pub colour: Option<Colour>,
    pub label: String,
    pub value: String,
    pub dim: bool,
    pub active: bool,
    pub sky: Option<Sky>,
    pub days: Option<Vec<DayText>>,
    pub arrows: bool,
    pub tones: Option<Option<usize>>,
    pub go: bool,
    pub sign: Sign,
}

impl Look {
    fn plain(label: &str, value: String) -> Self {
        Self {
            fill: 0.0,
            colour: None,
            label: label.to_owned(),
            value,
            dim: false,
            active: false,
            sky: None,
            days: None,
            arrows: false,
            tones: None,
            go: false,
            sign: Sign::None,
        }
    }
}

const SKY_COLOURS: [(Sky, u32); 10] = [
    (Sky::Clear, 0x7cc6f7),
    (Sky::Fair, 0x8ccaf2),
    (Sky::Cloudy, 0xc6ccd2),
    (Sky::Fog, 0xcdd0d3),
    (Sky::Drizzle, 0xa9bdce),
    (Sky::Rain, 0x93aec4),
    (Sky::Sleet, 0xb3c3d3),
    (Sky::Snow, 0xc4d6e8),
    (Sky::FreezingRain, 0x9fb8cc),
    (Sky::Thunder, 0x8a9db3),
];

/// The color of the screen for a sky.
pub fn sky_colour(sky: Sky) -> Colour {
    SKY_COLOURS
        .iter()
        .find(|(one, _)| *one == sky)
        .map_or(Colour::GREY, |(_, hex)| Colour::hex(*hex))
}

/// The number of the predefined color that a hue and saturation are, when one is.
pub fn chosen_tone(hue: f32, saturation: f32) -> Option<usize> {
    HUES.iter()
        .position(|(_, h)| (h - hue).abs() < 0.5 && (saturation - TONE_SATURATION).abs() < 0.5)
}

fn range_of(shape: &Shape) -> Range {
    match shape {
        Shape::Number(range) => *range,
        _ => Range::NONE,
    }
}

/// A number as people read it, with the decimal sign of the language and the minus sign.
pub fn number(value: f64, comma: bool) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    let mut text = if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{:.0}", rounded.abs())
    } else {
        format!("{:.1}", rounded.abs())
    };
    if comma {
        text = text.replace('.', ",");
    }
    if rounded < 0.0 {
        format!("−{text}")
    } else {
        text
    }
}

/// What a temperature is in the degrees a person uses.
pub fn degrees(value: f64, unit: &Unit, fahrenheit: bool) -> f64 {
    match (unit, fahrenheit) {
        (Unit::Celsius, true) => value * 1.8 + 32.0,
        (Unit::Fahrenheit, false) => (value - 32.0) / 1.8,
        _ => value,
    }
}

/// A value with its unit. Temperatures follow the degrees of the person, and take their letter
/// only when `letter` is set.
pub fn measured(value: f64, unit: &Unit, ctx: &Ctx, letter: bool) -> String {
    let comma = ctx.words.language().comma();
    if unit.is_temperature() {
        let shown = degrees(value, unit, ctx.fahrenheit);
        let converted = (*unit == Unit::Celsius) == ctx.fahrenheit;
        let text = number(if converted { shown.round() } else { shown }, comma);
        let mark = if letter {
            if ctx.fahrenheit { "°F" } else { "°C" }
        } else {
            "°"
        };
        return format!("{text}{mark}");
    }
    match unit {
        Unit::Percent => format!("{}%", number(value, comma)),
        Unit::Other(other) if other.starts_with('°') => format!("{}{other}", number(value, comma)),
        Unit::Other(other) => format!("{} {other}", number(value, comma)),
        _ => number(value, comma),
    }
}

pub fn title_of(name: &str, title: Option<&str>, words: &Words) -> String {
    title.map_or_else(
        || words.heard(&label_of(name)).to_owned(),
        |text| words.heard(text).to_owned(),
    )
}

/// The text of one choice.
pub fn choice_text(choice: &Choice, words: &Words) -> String {
    if let Some(title) = &choice.title {
        return words.heard(title).to_owned();
    }
    match &choice.value {
        Scalar::Text(text) => words.heard(&label_of(text)).to_owned(),
        Scalar::Num(number_value) => number(*number_value, words.language().comma()),
        Scalar::Bool(true) => words.t("Yes").to_owned(),
        Scalar::Bool(false) => words.t("No").to_owned(),
        Scalar::Other => String::new(),
    }
}

/// The options of a facet that picks, and which one is chosen now.
pub fn options_of(thing: &Thing, facet: Facet) -> Option<(&[Choice], usize)> {
    let picked = |at: usize, start: usize| {
        thing
            .picks
            .get(at)
            .copied()
            .filter(|p| *p != u8::MAX)
            .map_or(start, usize::from)
    };
    let at = thing.facets.iter().position(|f| *f == facet)?;
    match facet {
        Facet::Choose { action } => match &thing.action(action).input {
            Input::Choice { options, .. } => {
                Some((options, picked(at, 0).min(options.len().saturating_sub(1))))
            }
            _ => None,
        },
        Facet::Pick { prop } => {
            let prop = thing.prop(prop);
            let Shape::Choice(options) = &prop.shape else {
                return None;
            };
            let now = options.iter().position(|o| matches!((&o.value, &prop.value), (Scalar::Text(a), Value::Text(b)) if a == b) || matches!((&o.value, &prop.value), (Scalar::Num(a), Value::Num(b)) if a == b) || matches!((&o.value, &prop.value), (Scalar::Bool(a), Value::Bool(b)) if a == b));
            Some((
                options,
                picked(at, now.unwrap_or(0)).min(options.len().saturating_sub(1)),
            ))
        }
        _ => None,
    }
}

/// The color a lamp gives now, or nothing when it is off.
pub fn lit(thing: &Thing) -> Option<Colour> {
    if !thing.is_on() {
        return None;
    }
    for prop in &thing.props {
        if let (Shape::Colour(palette), Value::Colour { hue, saturation }) =
            (&prop.shape, &prop.value)
        {
            let (h, s) = palette.to_view(*hue, *saturation);
            return Some(Colour::lamp(h, s));
        }
    }
    let kelvins = thing.props.iter().find_map(|p| match (p.means, &p.value) {
        (Means::Warmth, Value::Num(k)) => Some(*k as f32),
        _ => None,
    });
    Some(Colour::warm(kelvins.unwrap_or(2900.0)))
}

/// The color that the lamp is set to, as hue and saturation of a view, when it has one.
pub fn colour_of(thing: &Thing, prop: u8) -> (f32, f32) {
    let prop = thing.prop(prop);
    let palette = match &prop.shape {
        Shape::Colour(palette) => *palette,
        _ => Palette::default(),
    };
    match prop.value {
        Value::Colour { hue, saturation } => palette.to_view(hue, saturation),
        _ => (0.0, 0.0),
    }
}

fn day_text(day: &Day, unit: &Unit, ctx: &Ctx) -> DayText {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let whole = |value: f32| {
        let shown = degrees(f64::from(value), unit, ctx.fahrenheit).round();
        format!("{}°", number(shown + 0.0, false))
    };
    DayText {
        name: ctx.words.t(DAYS[usize::from(day.weekday) % 7]).to_owned(),
        sky: day.sky,
        high: whole(day.high),
        low: whole(day.low),
    }
}

/// What the card of a thing shows for one of its facets.
pub fn look(thing: &Thing, at: usize, ctx: &Ctx) -> Look {
    let words = ctx.words;
    let Some(facet) = thing.facets.get(at).copied() else {
        return Look::plain("", String::new());
    };
    let on = lit(thing);
    match facet {
        Facet::Status {
            text,
            tone,
            battery,
            start,
            pause,
        } => {
            let Value::Text(status) = &thing.prop(text).value else {
                return Look::plain("", String::new());
            };
            let tone_word = tone.and_then(|t| match &thing.prop(t).value {
                Value::Text(word) => Some(&**word),
                _ => None,
            });
            let mut look = Look::plain("", words.heard(status).to_owned());
            if facet::is_warning(thing, tone) {
                look.fill = 1.0;
                look.colour = Some(Colour::WARNING);
                look.label = words.t("Warning").to_owned();
                return look;
            }
            if let Some(Value::Num(level)) = battery.map(|b| &thing.prop(b).value) {
                look.label = format!(
                    "{} {}",
                    words.t("Battery"),
                    measured(*level, &Unit::Percent, ctx, false)
                );
            }
            look.active = tone_word == Some("active");
            look.dim = tone_word == Some("off");
            let pause_ready = pause.is_some() && (look.active || start.is_none());
            if pause_ready {
                look.go = true;
                look.sign = Sign::Pause;
            } else if start.is_some() || pause.is_some() {
                look.go = true;
                look.sign = Sign::Play;
            }
            look
        }
        Facet::Sky { sky, temperature } => {
            let kind = match &thing.prop(sky).value {
                Value::Text(word) => crate::model::sky_of(word).unwrap_or(Sky::Cloudy),
                _ => Sky::Cloudy,
            };
            let name = words.t(kind.word()).to_owned();
            let mut look = Look::plain("", name.clone());
            look.fill = 1.0;
            look.colour = Some(sky_colour(kind));
            look.sky = Some(kind);
            if let Some(t) = temperature
                && let Value::Num(value) = thing.prop(t).value
            {
                look.label = name;
                look.value = measured(value, &thing.prop(t).unit, ctx, false);
            }
            look
        }
        Facet::Days { days } => {
            let prop = thing.prop(days);
            let Value::Days(list) = &prop.value else {
                return Look::plain("", String::new());
            };
            let mut look = Look::plain("", String::new());
            look.days = Some(
                list.iter()
                    .take(4)
                    .map(|day| day_text(day, &prop.unit, ctx))
                    .collect(),
            );
            look
        }
        Facet::Level { level, .. } => {
            let prop = thing.prop(level);
            let max = range_of(&prop.shape).max;
            let max = if max.is_finite() && max > 0.0 {
                f64::from(max)
            } else {
                100.0
            };
            let label = title_of(&prop.name, prop.title.as_deref(), words);
            if on.is_none() {
                let mut look = Look::plain("", words.t("Switched off").to_owned());
                look.dim = true;
                return look;
            }
            let Value::Num(value) = prop.value else {
                let mut look = Look::plain(&label, "–".to_owned());
                look.colour = on;
                return look;
            };
            let mut look = Look::plain(&label, measured(value, &prop.unit, ctx, false));
            look.fill = (value / max).clamp(0.0, 1.0) as f32;
            look.colour = on;
            look
        }
        Facet::Switch { .. } => {
            let mut look = Look::plain(
                "",
                words
                    .t(if on.is_some() {
                        "Switched on"
                    } else {
                        "Switched off"
                    })
                    .to_owned(),
            );
            look.fill = if on.is_some() { 1.0 } else { 0.0 };
            look.colour = on;
            look.dim = on.is_none();
            look
        }
        Facet::Choose { .. } | Facet::Pick { .. } => {
            let label = match facet {
                Facet::Choose { action } => match &thing.action(action).input {
                    Input::Choice {
                        title: Some(title), ..
                    } => words.heard(title).to_owned(),
                    _ => words.heard(&thing.action(action).title).to_owned(),
                },
                Facet::Pick { prop } => {
                    let prop = thing.prop(prop);
                    title_of(&prop.name, prop.title.as_deref(), words)
                }
                _ => String::new(),
            };
            let (options, now) = options_of(thing, facet).unwrap_or((&[], 0));
            let value = options
                .get(now)
                .map(|c| choice_text(c, words))
                .unwrap_or_default();
            let mut look = Look::plain(&label, value);
            look.arrows = options.len() > 1;
            look.go = true;
            look
        }
        Facet::Colour { prop, .. } => {
            let (hue, saturation) = colour_of(thing, prop);
            let tone = chosen_tone(hue, saturation);
            let name = tone.map_or("Custom", |t| HUES[t].0);
            let mut look = Look::plain("", words.t(name).to_owned());
            look.fill = 1.0;
            look.colour = Some(Colour::lamp(hue, saturation));
            look.arrows = true;
            look.tones = Some(tone);
            look
        }
        Facet::Warmth { prop, .. } => {
            let prop = thing.prop(prop);
            let kelvins = match prop.value {
                Value::Num(k) => k,
                _ => 2900.0,
            };
            let label = title_of(&prop.name, prop.title.as_deref(), words);
            let mut look = Look::plain(&label, format!("{} K", number(kelvins, false)));
            look.fill = 1.0;
            look.colour = Some(Colour::warm(kelvins as f32));
            look.arrows = true;
            look
        }
        Facet::Number { prop } => {
            let prop = thing.prop(prop);
            let range = range_of(&prop.shape);
            let label = title_of(&prop.name, prop.title.as_deref(), words);
            let Value::Num(value) = prop.value else {
                return Look::plain(&label, "–".to_owned());
            };
            let mut look = Look::plain(&label, measured(value, &prop.unit, ctx, true));
            let (low, high) = (
                degrees(f64::from(range.min), &prop.unit, ctx.fahrenheit),
                degrees(f64::from(range.max), &prop.unit, ctx.fahrenheit),
            );
            let shown = degrees(value, &prop.unit, ctx.fahrenheit);
            look.fill = ((shown - low) / (high - low)).clamp(0.0, 1.0) as f32;
            look.colour = Some(Colour::GREY);
            look.arrows = true;
            look
        }
        Facet::Do { action } => {
            let mut look = Look::plain("", words.heard(&thing.action(action).title).to_owned());
            look.go = true;
            look
        }
        Facet::Reading { prop } => {
            let prop = thing.prop(prop);
            let label = title_of(&prop.name, prop.title.as_deref(), words);
            let value = match (&prop.value, &prop.shape) {
                (Value::Bool(on), _) if prop.means == Means::OnOff => words
                    .t(if *on { "Switched on" } else { "Switched off" })
                    .to_owned(),
                (Value::Bool(on), _) => words.t(if *on { "Yes" } else { "No" }).to_owned(),
                (Value::Num(value), Shape::Choice(options)) => options
                    .iter()
                    .find(|o| o.value == Scalar::Num(*value))
                    .map_or_else(
                        || number(*value, words.language().comma()),
                        |o| choice_text(o, words),
                    ),
                (Value::Num(value), _) => measured(*value, &prop.unit, ctx, true),
                (Value::Text(text), Shape::Choice(options)) => options
                    .iter()
                    .find(|o| matches!(&o.value, Scalar::Text(t) if t == text))
                    .map_or_else(
                        || words.heard(&label_of(text)).to_owned(),
                        |o| choice_text(o, words),
                    ),
                (Value::Text(text), _) => words.heard(&label_of(text)).to_owned(),
                _ => "–".to_owned(),
            };
            Look::plain(&label, value)
        }
        Facet::Battery { prop } => {
            let value = match thing.prop(prop).value {
                Value::Num(level) => measured(level, &Unit::Percent, ctx, false),
                _ => "–".to_owned(),
            };
            Look::plain(
                words.t(if ctx.charging && thing.plugin.is_empty() {
                    "Charging"
                } else {
                    "Battery"
                }),
                value,
            )
        }
        Facet::Screen => {
            let value = match thing.props.get(1).map(|p| &p.value) {
                Some(Value::Num(v)) => *v,
                _ => 100.0,
            };
            let mut look = Look::plain(words.t("Brightness"), format!("{}%", number(value, false)));
            look.fill = (value / 100.0).clamp(0.0, 1.0) as f32;
            look.colour = Some(Colour::GREY);
            look.arrows = true;
            look
        }
        Facet::Disconnect => {
            let mut look = Look::plain(
                words.t("Connection"),
                words
                    .t(if ctx.confirm { "Sure?" } else { "Disconnect" })
                    .to_owned(),
            );
            look.go = true;
            look
        }
    }
}

/// What a temperature in the degrees of a person is in the unit a plugin uses.
pub fn from_degrees(shown: f64, unit: &Unit, fahrenheit: bool) -> f64 {
    match (unit, fahrenheit) {
        (Unit::Celsius, true) => (shown - 32.0) / 1.8,
        (Unit::Fahrenheit, false) => shown * 1.8 + 32.0,
        _ => shown,
    }
}

/// How far one press of an arrow moves a number: what the schema says, a whole degree for a
/// temperature, or a round tenth of the range. A whole number moves by whole steps.
pub fn step_of(range: Range, unit: &Unit) -> f64 {
    let span = f64::from(range.max) - f64::from(range.min);
    let step = if range.step.is_finite() && range.step > 0.0 {
        f64::from(range.step)
    } else if unit.is_temperature() && span >= 10.0 {
        1.0
    } else if span <= 20.0 {
        (span / 20.0).clamp(0.01, 1.0)
    } else {
        let raw = span / 10.0;
        let power = 10f64.powf(raw.log10().floor());
        [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .map(|m| m * power)
            .find(|s| *s >= raw * 0.99)
            .unwrap_or(raw)
    };
    let step = if step.is_finite() && step > 0.0 {
        step
    } else {
        1.0
    };
    if range.whole {
        step.round().max(1.0)
    } else {
        step
    }
}
