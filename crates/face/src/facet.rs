//! The facets of a thing: what the screen can show and change, found from its properties and
//! actions alone. A person turns through them with Tab.

use crate::model::{Does, Input, Means, Shape, Thing, Unit, Value};

/// One thing the screen can show of a thing, with the places of its properties and actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Status {
        text: u8,
        tone: Option<u8>,
        battery: Option<u8>,
        start: Option<u8>,
        pause: Option<u8>,
    },
    Sky {
        sky: u8,
        temperature: Option<u8>,
    },
    Days {
        days: u8,
    },
    Level {
        level: u8,
        on: Option<u8>,
    },
    Switch {
        on: u8,
    },
    Choose {
        action: u8,
    },
    Colour {
        prop: u8,
        on: Option<u8>,
    },
    Warmth {
        prop: u8,
        on: Option<u8>,
    },
    Pick {
        prop: u8,
    },
    Number {
        prop: u8,
    },
    Do {
        action: u8,
    },
    Reading {
        prop: u8,
    },
    Battery {
        prop: u8,
    },
    Screen,
    Disconnect,
}

fn at(index: usize) -> u8 {
    u8::try_from(index).unwrap_or(u8::MAX)
}

/// Whether the status of a thing is a warning.
pub fn is_warning(thing: &Thing, tone: Option<u8>) -> bool {
    tone.is_some_and(
        |at| matches!(&thing.prop(at).value, Value::Text(text) if &**text == "warning"),
    )
}

/// Finds the facets, in the order a person meets them.
pub fn of(thing: &Thing) -> Vec<Facet> {
    let props = &thing.props;
    let mut used = vec![false; props.len()];
    let mut used_actions = vec![false; thing.actions.len()];
    let first = |means: Means, fits: &dyn Fn(&Value) -> bool| {
        props
            .iter()
            .position(|p| p.means == means && fits(&p.value))
    };
    let mut early = Vec::new();
    let mut rest = Vec::new();
    let mut warning = None;

    if let Some(text) = first(
        Means::Status,
        &|v| matches!(v, Value::Text(t) if !t.is_empty()),
    ) {
        let tone = first(Means::Tone, &|v| matches!(v, Value::Text(_)));
        let battery = first(Means::Battery, &|v| matches!(v, Value::Num(_)));
        let find = |does: Does| {
            thing
                .actions
                .iter()
                .position(|a| a.does == does && a.input == Input::None)
        };
        let (start, pause) = (find(Does::Start), find(Does::Pause));
        for found in [start, pause].into_iter().flatten() {
            used_actions[found] = true;
        }
        let ready = |found: Option<usize>| found.filter(|a| thing.actions[*a].ready).map(at);
        for found in [Some(text), tone, battery].into_iter().flatten() {
            used[found] = true;
        }
        let status = Facet::Status {
            text: at(text),
            tone: tone.map(at),
            battery: battery.map(at),
            start: ready(start),
            pause: ready(pause),
        };
        if is_warning(thing, tone.map(at)) {
            warning = Some(status);
        } else {
            rest.push(status);
        }
    }

    if let Some(sky) = first(
        Means::Sky,
        &|v| matches!(v, Value::Text(t) if crate::model::sky_of(t).is_some()),
    ) {
        used[sky] = true;
        let temperature = props.iter().position(|p| {
            !p.writable && p.unit.is_temperature() && matches!(p.value, Value::Num(_))
        });
        if let Some(found) = temperature {
            used[found] = true;
        }
        early.push(Facet::Sky {
            sky: at(sky),
            temperature: temperature.map(at),
        });
    }
    if let Some(days) = first(Means::Days, &|v| matches!(v, Value::Days(_))) {
        used[days] = true;
        early.push(Facet::Days { days: at(days) });
    }

    let power = thing.power();
    let level = props.iter().position(|p| {
        p.means == Means::Level
            && p.writable
            && matches!(&p.shape, Shape::Number(range) if range.is_set())
    });
    if let Some(level) = level {
        used[level] = true;
        rest.push(Facet::Level {
            level: at(level),
            on: power,
        });
        if let Some(on) = power {
            used[usize::from(on)] = true;
        }
    } else if let Some(on) = power {
        used[usize::from(on)] = true;
        rest.push(Facet::Switch { on });
    }

    for (index, action) in thing.actions.iter().enumerate() {
        if action.ready
            && matches!(&action.input, Input::Choice { options, .. } if !options.is_empty())
            && !used_actions[index]
        {
            used_actions[index] = true;
            rest.push(Facet::Choose { action: at(index) });
        }
    }
    for (index, prop) in props.iter().enumerate() {
        if (prop.writable && !used[index]) && matches!(prop.shape, Shape::Colour(_)) {
            used[index] = true;
            rest.push(Facet::Colour {
                prop: at(index),
                on: power,
            });
        }
    }
    for (index, prop) in props.iter().enumerate() {
        let ranged = matches!(&prop.shape, Shape::Number(range) if range.is_set());
        if (prop.writable && !used[index]) && prop.means == Means::Warmth && ranged {
            used[index] = true;
            rest.push(Facet::Warmth {
                prop: at(index),
                on: power,
            });
        }
    }
    for (index, prop) in props.iter().enumerate() {
        if (prop.writable && !used[index])
            && matches!(&prop.shape, Shape::Choice(options) if !options.is_empty())
        {
            used[index] = true;
            rest.push(Facet::Pick { prop: at(index) });
        }
    }
    for (index, prop) in props.iter().enumerate() {
        let ranged = matches!(&prop.shape, Shape::Number(range) if range.is_set());
        if (prop.writable && !used[index]) && ranged {
            used[index] = true;
            rest.push(Facet::Number { prop: at(index) });
        }
    }
    for (index, action) in thing.actions.iter().enumerate() {
        if action.ready && action.input == Input::None && !used_actions[index] {
            rest.push(Facet::Do { action: at(index) });
        }
    }

    let mut readings: Vec<usize> = Vec::new();
    for (index, prop) in props.iter().enumerate() {
        let hidden_means = matches!(
            prop.means,
            Means::Battery | Means::Status | Means::Tone | Means::Sky | Means::Days
        );
        let hidden_shape = matches!(prop.shape, Shape::Colour(_) | Shape::Other)
            || (prop.writable && prop.shape == Shape::Text);
        let has_value = !matches!(
            prop.value,
            Value::Null | Value::Colour { .. } | Value::Days(_) | Value::Other
        );
        let shown = !used[index] && !hidden_means && !hidden_shape && has_value;
        if shown {
            readings.push(index);
        }
    }
    readings.sort_by_key(|index| !matches!(props[*index].unit, Unit::Celsius | Unit::Fahrenheit));
    rest.extend(
        readings
            .into_iter()
            .map(|index| Facet::Reading { prop: at(index) }),
    );
    let battery = props.iter().enumerate().find(|(index, p)| {
        p.means == Means::Battery && !used[*index] && matches!(p.value, Value::Num(_))
    });
    if let Some((index, _)) = battery {
        rest.push(Facet::Battery { prop: at(index) });
    }

    let mut all = Vec::new();
    all.extend(warning);
    all.extend(early);
    all.extend(rest);
    all
}
