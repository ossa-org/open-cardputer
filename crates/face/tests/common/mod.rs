#![allow(dead_code)]

use open_cardputer_face::demo;
use open_cardputer_face::{Act, Do, Face, Key, Language, News, Thing, Wish};
use serde_json::Value;

pub struct Rig {
    pub face: Face,
    pub now: u64,
    pub wishes: Vec<Wish>,
    pub answers: bool,
}

impl Rig {
    pub fn home() -> Self {
        Self {
            face: demo::face(Language::En),
            now: 10_000,
            wishes: Vec::new(),
            answers: true,
        }
    }

    /// A home that says nothing by itself, so that a test decides when it answers.
    pub fn slow() -> Self {
        Self {
            answers: false,
            ..Self::home()
        }
    }

    pub fn done(&mut self, thing: &str, what: &str) -> Vec<Wish> {
        self.hear(News::Done {
            plugin: "hue".into(),
            thing: thing.into(),
            what: what.into(),
        })
    }

    fn answered(&mut self, mut wishes: Vec<Wish>) -> Vec<Wish> {
        let mut at = 0;
        while self.answers && at < wishes.len() {
            if let Wish::Act(act) = &wishes[at] {
                let what = match &act.action {
                    Do::Write { property, .. } => property.clone(),
                    Do::Call { action, .. } => action.clone(),
                };
                let done = News::Done {
                    plugin: act.plugin.clone(),
                    thing: act.thing.clone(),
                    what,
                };
                wishes.extend(self.face.hear(done, self.now));
            }
            at += 1;
        }
        self.wishes.extend(wishes.clone());
        wishes
    }

    pub fn press(&mut self, key: Key) -> Vec<Wish> {
        let wishes = self.face.press(key, self.now);
        self.answered(wishes)
    }

    pub fn keys(&mut self, keys: &[Key]) {
        for key in keys {
            self.press(*key);
        }
    }

    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(Key::Char(c));
        }
    }

    pub fn wait(&mut self, millis: u64) -> Vec<Wish> {
        self.now += millis;
        let wishes = self.face.tick(self.now);
        self.answered(wishes)
    }

    pub fn hear(&mut self, news: News) -> Vec<Wish> {
        self.face.hear(news, self.now)
    }

    pub fn go_to(&mut self, title: &str) {
        demo::go_to(&mut self.face, title, &mut self.now);
    }

    pub fn thing(&self, title: &str) -> &Thing {
        self.face
            .things()
            .iter()
            .find(|t| &*t.title == title)
            .expect("thing")
    }
}

pub fn writes(wishes: &[Wish]) -> Vec<(String, String, Value)> {
    wishes
        .iter()
        .filter_map(|w| match w {
            Wish::Act(Act {
                thing,
                action: Do::Write { property, value },
                ..
            }) => Some((thing.clone(), property.clone(), value.clone())),
            _ => None,
        })
        .collect()
}

pub fn calls(wishes: &[Wish]) -> Vec<(String, String, Value)> {
    wishes
        .iter()
        .filter_map(|w| match w {
            Wish::Act(Act {
                thing,
                action: Do::Call { action, input },
                ..
            }) => Some((thing.clone(), action.clone(), input.clone())),
            _ => None,
        })
        .collect()
}
