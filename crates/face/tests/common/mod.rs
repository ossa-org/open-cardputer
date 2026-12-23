#![allow(dead_code)]

use open_cardputer_face::demo;
use open_cardputer_face::{Act, Do, Face, Key, Language, News, Thing, Wish};
use serde_json::Value;

pub struct Rig {
    pub face: Face,
    pub now: u64,
    pub wishes: Vec<Wish>,
}

impl Rig {
    pub fn home() -> Self {
        Self {
            face: demo::face(Language::En),
            now: 10_000,
            wishes: Vec::new(),
        }
    }

    pub fn press(&mut self, key: Key) -> Vec<Wish> {
        let wishes = self.face.press(key, self.now);
        self.wishes.extend(wishes.clone());
        wishes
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
        self.wishes.extend(wishes.clone());
        wishes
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
