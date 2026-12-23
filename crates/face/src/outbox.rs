//! What was asked of things and has not been answered yet.

use crate::face::{Act, Do};

/// The least time between two values of one property, in milliseconds.
const PACE: u64 = 200;
/// How long an answer is waited for, in milliseconds.
const PATIENCE: u64 = 10_000;
/// How many acts wait at most.
const ROOM: usize = 16;

#[derive(Debug)]
struct Sent {
    plugin: String,
    thing: String,
    what: String,
    at: u64,
    answered: bool,
}

/// Sends one act at a time to each thing, and the next one when the home has answered.
///
/// A thing that is slower than a hand on a key therefore never has a line of old values in front of
/// the last one: a newer value takes the place of the one that waits. A call keeps its place among
/// the values, because it may depend on them.
#[derive(Debug, Default)]
pub(crate) struct Outbox {
    waiting: Vec<Act>,
    sent: Vec<Sent>,
}

fn name(act: &Act) -> &str {
    match &act.action {
        Do::Write { property, .. } => property,
        Do::Call { action, .. } => action,
    }
}

fn is_for(act: &Act, plugin: &str, thing: &str) -> bool {
    act.plugin == plugin && act.thing == thing
}

impl Outbox {
    /// Puts an act in the line of its thing. The answer is `false` when there is no room.
    pub(crate) fn ask(&mut self, act: Act) -> bool {
        if matches!(act.action, Do::Write { .. }) {
            let same = self
                .waiting
                .iter_mut()
                .rev()
                .filter(|one| is_for(one, &act.plugin, &act.thing))
                .take_while(|one| matches!(one.action, Do::Write { .. }))
                .find(|one| name(one) == name(&act));
            if let Some(same) = same {
                *same = act;
                return true;
            }
        }
        if self.waiting.len() >= ROOM {
            return false;
        }
        self.waiting.push(act);
        true
    }

    /// The acts whose turn it is, the first of each thing that is not busy.
    pub(crate) fn due(&mut self, now: u64) -> Vec<Act> {
        self.sent
            .retain(|sent| !sent.answered || now < sent.at + PACE);
        let mut due = Vec::new();
        let mut held: Vec<(String, String)> = Vec::new();
        let mut at = 0;
        while at < self.waiting.len() {
            let act = &self.waiting[at];
            let of_thing = |sent: &&Sent| is_for(act, &sent.plugin, &sent.thing);
            let busy = self.sent.iter().filter(of_thing).any(|sent| {
                let paced = matches!(act.action, Do::Write { .. }) && sent.what == name(act);
                !sent.answered || paced
            });
            let behind = held.iter().any(|(p, t)| is_for(act, p, t));
            if busy || behind {
                held.push((act.plugin.clone(), act.thing.clone()));
                at += 1;
                continue;
            }
            let act = self.waiting.remove(at);
            self.sent.push(Sent {
                plugin: act.plugin.clone(),
                thing: act.thing.clone(),
                what: name(&act).to_owned(),
                at: now,
                answered: false,
            });
            due.push(act);
        }
        due
    }

    /// The home has answered an act, whatever the answer was.
    pub(crate) fn answered(&mut self, plugin: &str, thing: &str, what: &str) {
        let sent = self.sent.iter_mut().find(|sent| {
            !sent.answered && sent.plugin == plugin && sent.thing == thing && sent.what == what
        });
        if let Some(sent) = sent {
            sent.answered = true;
        }
    }

    /// Whether a value of this property waits or is on its way.
    pub(crate) fn has(&self, plugin: &str, thing: &str, property: &str) -> bool {
        self.waiting.iter().any(|act| {
            is_for(act, plugin, thing)
                && matches!(act.action, Do::Write { .. })
                && name(act) == property
        }) || self.sent.iter().any(|sent| {
            !sent.answered && sent.plugin == plugin && sent.thing == thing && sent.what == property
        })
    }

    /// Stops waiting for answers that did not come, and names what they were about.
    pub(crate) fn give_up(&mut self, now: u64) -> Vec<(String, String, String)> {
        let mut late = Vec::new();
        self.sent.retain(|sent| {
            let is_late = !sent.answered && now >= sent.at + PATIENCE;
            if is_late {
                late.push((sent.plugin.clone(), sent.thing.clone(), sent.what.clone()));
            }
            !is_late
        });
        late
    }

    /// Forgets everything about the things that are gone.
    pub(crate) fn keep(&mut self, is_here: impl Fn(&str, &str) -> bool) {
        self.waiting.retain(|act| is_here(&act.plugin, &act.thing));
        self.sent.retain(|sent| is_here(&sent.plugin, &sent.thing));
    }

    pub(crate) fn clear(&mut self) {
        self.waiting.clear();
        self.sent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write(thing: &str, property: &str, value: u32) -> Act {
        Act {
            plugin: "hue".to_owned(),
            thing: thing.to_owned(),
            action: Do::Write {
                property: property.to_owned(),
                value: json!(value),
            },
        }
    }

    fn call(thing: &str) -> Act {
        Act {
            plugin: "hue".to_owned(),
            thing: thing.to_owned(),
            action: Do::Call {
                action: "scene".to_owned(),
                input: json!({}),
            },
        }
    }

    #[test]
    fn a_newer_value_takes_the_place_of_the_one_that_waits() {
        let mut outbox = Outbox::default();
        outbox.ask(write("lamp", "level", 1));
        assert_eq!(outbox.due(0), [write("lamp", "level", 1)]);
        for level in 2..=50 {
            assert!(outbox.ask(write("lamp", "level", level)));
        }
        assert!(outbox.due(5000).is_empty());
        outbox.answered("hue", "lamp", "level");
        assert_eq!(outbox.due(5000), [write("lamp", "level", 50)]);
    }

    #[test]
    fn one_thing_does_not_wait_for_another_and_keeps_its_order() {
        let mut outbox = Outbox::default();
        outbox.ask(write("lamp", "on", 1));
        outbox.ask(write("lamp", "level", 9));
        outbox.ask(call("lamp"));
        outbox.ask(write("lamp", "level", 5));
        outbox.ask(write("plug", "on", 1));
        assert_eq!(
            outbox.due(0),
            [write("lamp", "on", 1), write("plug", "on", 1)]
        );
        outbox.answered("hue", "lamp", "on");
        assert_eq!(outbox.due(10), [write("lamp", "level", 9)]);
        outbox.answered("hue", "lamp", "level");
        assert_eq!(outbox.due(300), [call("lamp")]);
        outbox.answered("hue", "lamp", "scene");
        assert_eq!(outbox.due(301), [write("lamp", "level", 5)]);
    }

    #[test]
    fn an_answer_that_never_comes_does_not_block_the_thing() {
        let mut outbox = Outbox::default();
        outbox.ask(write("lamp", "level", 1));
        outbox.due(0);
        outbox.ask(write("lamp", "level", 2));
        assert!(outbox.give_up(PATIENCE - 1).is_empty());
        assert_eq!(outbox.give_up(PATIENCE).len(), 1);
        assert_eq!(outbox.due(PATIENCE), [write("lamp", "level", 2)]);
    }

    #[test]
    fn there_is_an_end_to_what_waits() {
        let mut outbox = Outbox::default();
        assert!((0..ROOM).all(|_| outbox.ask(call("lamp"))));
        assert!(!outbox.ask(call("lamp")));
        outbox.keep(|_, thing| thing != "lamp");
        assert!(outbox.ask(call("lamp")));
    }
}
