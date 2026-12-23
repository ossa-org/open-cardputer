//! A made-up Open Home. It answers the wishes of the face with news, a little later, as a real one
//! would.

use serde_json::{Value, json};

use open_cardputer_face::demo;
use open_cardputer_face::{Do, News, Thing, Wish};

/// The portal of the simulator.
#[derive(Debug)]
pub struct Portal {
    texts: Vec<Value>,
    queue: Vec<(u64, News)>,
}

fn thing(value: &Value) -> Thing {
    Thing::parse(&value.to_string()).expect("the made-up things are valid")
}

impl Portal {
    /// A portal that has not been met yet, which brings the first networks soon.
    pub fn new(now: u64) -> Self {
        let texts = demo::things()
            .iter()
            .map(|text| serde_json::from_str(text).expect("json"))
            .collect();
        let mut portal = Self {
            texts,
            queue: Vec::new(),
        };
        portal.say(now + 700, News::Networks(demo::networks()));
        portal
    }

    fn say(&mut self, at: u64, news: News) {
        self.queue.push((at, news));
    }

    fn find(&mut self, plugin: &str, id: &str) -> Option<&mut Value> {
        self.texts
            .iter_mut()
            .find(|v| v["plugin"] == plugin && v["thing"]["id"] == id)
    }

    /// Does what the face wished, and tells the news.
    pub fn wish(&mut self, wish: Wish, now: u64) {
        match wish {
            Wish::Scan => self.say(now + 700, News::Networks(demo::networks())),
            Wish::Join { ssid, .. } => {
                self.say(now + 1200, News::Homes(demo::homes()));
                self.say(now, News::Joining(ssid));
                self.say(now + 600, News::Searching);
            }
            Wish::Pair { .. } => {
                self.say(now + 500, News::Waiting);
                self.say(now + 3000, News::Code("7K4 M2P".to_owned()));
                self.say(now + 8000, News::Paired);
                self.say(
                    now + 9500,
                    News::Things(self.texts.iter().map(thing).collect()),
                );
            }
            Wish::Act(act) => self.act(&act.plugin, &act.thing, act.action, now),
            Wish::Forget => {
                self.queue.clear();
                self.say(now + 700, News::Networks(demo::networks()));
            }
            Wish::Brightness(_) => {}
        }
    }

    fn act(&mut self, plugin: &str, id: &str, action: Do, now: u64) {
        let what = match &action {
            Do::Write { property, .. } => property.clone(),
            Do::Call { action, .. } => action.clone(),
        };
        let (plugin, thing_id) = (plugin.to_owned(), id.to_owned());
        if self.find(&plugin, id).is_none() {
            let refused = News::Refused {
                plugin,
                thing: thing_id,
                what,
            };
            return self.say(now + 200, refused);
        }
        let done = News::Done {
            plugin: plugin.clone(),
            thing: thing_id,
            what,
        };
        self.say(now + 200, done);
        let Some(found) = self.find(&plugin, id) else {
            return;
        };
        match action {
            Do::Write { property, value } => found["thing"]["values"][property] = value,
            Do::Call { action, .. } if action == "start" || action == "pause" => {
                let cleaning = action == "start";
                found["thing"]["values"]["status"] =
                    json!(if cleaning { "Cleaning" } else { "Docked" });
                found["thing"]["values"]["tone"] = json!(if cleaning { "active" } else { "ready" });
                found["thing"]["actions"]["start"]["ready"] = json!(!cleaning);
                found["thing"]["actions"]["pause"]["ready"] = json!(cleaning);
            }
            Do::Call { .. } => return,
        }
        let news = News::Thing(thing(found));
        self.say(now + 250, news);
    }

    /// The news that is due at this time.
    pub fn due(&mut self, now: u64) -> Vec<News> {
        let mut due = Vec::new();
        let mut later = Vec::new();
        for (at, news) in self.queue.drain(..) {
            if at <= now {
                due.push((at, news))
            } else {
                later.push((at, news))
            }
        }
        self.queue = later;
        due.sort_by_key(|(at, _)| *at);
        due.into_iter().map(|(_, news)| news).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_cardputer_face::{Act, Face, Key, Settings};

    fn run(portal: &mut Portal, face: &mut Face, until: u64) {
        let mut now = 0;
        while now <= until {
            for news in portal.due(now) {
                for wish in face.hear(news, now) {
                    portal.wish(wish, now);
                }
            }
            for wish in face.tick(now) {
                portal.wish(wish, now);
            }
            now += 100;
        }
    }

    #[test]
    fn pairs_from_the_first_start_to_things() {
        let mut portal = Portal::new(0);
        let mut face = Face::new(Settings::default());
        run(&mut portal, &mut face, 1000);
        assert_eq!(face.screen(), "networks");
        for wish in face.press(Key::Ok, 1000) {
            portal.wish(wish, 1000);
        }
        for c in "pass".chars() {
            face.press(Key::Char(c), 1000);
        }
        for wish in face.press(Key::Ok, 1100) {
            portal.wish(wish, 1100);
        }
        let mut now = 1100;
        while now < 20_000 && face.screen() != "home" {
            now += 100;
            for news in portal.due(now) {
                for wish in face.hear(news, now) {
                    portal.wish(wish, now);
                }
            }
            if face.screen() == "homes" {
                for wish in face.press(Key::Ok, now) {
                    portal.wish(wish, now);
                }
            }
        }
        assert_eq!(face.screen(), "home");
        assert!(face.things().len() >= 8);
    }

    #[test]
    fn writes_come_back_as_news_and_actions_change_the_robot() {
        let mut portal = Portal::new(0);
        portal.queue.clear();
        let act = |action| Act {
            plugin: "robot".into(),
            thing: "vacuum".into(),
            action,
        };
        portal.wish(
            Wish::Act(act(Do::Call {
                action: "start".into(),
                input: Value::Null,
            })),
            0,
        );
        portal.wish(
            Wish::Act(act(Do::Call {
                action: "rooms".into(),
                input: Value::Null,
            })),
            0,
        );
        let unknown = Act {
            plugin: "none".into(),
            thing: "x".into(),
            action: Do::Write {
                property: "on".into(),
                value: json!(true),
            },
        };
        portal.wish(Wish::Act(unknown), 0);
        assert!(
            matches!(portal.due(300).as_slice(), [News::Done { .. }, News::Done { .. }, News::Refused { .. }, News::Thing(t)] if t.title.as_ref() == "Robot")
        );
        let plug = Act {
            plugin: "plugs".into(),
            thing: "plug-Christmas tree".into(),
            action: Do::Write {
                property: "on".into(),
                value: json!(false),
            },
        };
        portal.wish(Wish::Act(plug), 400);
        assert!(
            matches!(portal.due(700).as_slice(), [News::Done { .. }, News::Thing(t)] if !t.is_on())
        );
        portal.wish(Wish::Brightness(30), 800);
        portal.wish(Wish::Forget, 800);
        assert!(matches!(portal.due(2000).as_slice(), [News::Networks(_)]));
        portal.wish(Wish::Scan, 3000);
        assert!(matches!(portal.due(4000).as_slice(), [News::Networks(_)]));
    }
}
