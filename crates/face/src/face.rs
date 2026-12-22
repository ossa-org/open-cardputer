//! The face of the Cardputer: what it shows and what its keys do. It has no clock, no network and
//! no threads. The runtime tells it the time with every call, tells it the news, and does what it
//! wishes.

use std::rc::Rc;

use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::canvas::{Canvas, HEIGHT, WIDTH};
use crate::colour::Colour;
use crate::draw::{Card, Pen};
use crate::facet::Facet;
use crate::icons::Icon;
use crate::look::{self, Ctx, HUES, Look, TONE_SATURATION};
use crate::model::{Input, Palette, Pool, Range, Shape, Thing, Unit, Value};
use crate::text::Type;
use crate::words::{Language, Words, plain};

/// A key, as the runtime found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Tab,
    Esc,
    Del,
    Char(char),
}

/// What the person has chosen for the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub language: Language,
    pub fahrenheit: bool,
    pub brightness: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::En,
            fahrenheit: false,
            brightness: 60,
        }
    }
}

/// A Wi-Fi network that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub name: String,
    pub strength: u8,
    pub secured: bool,
}

/// An Open Home that was found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    pub id: String,
    pub name: String,
}

/// What happened outside, as the runtime tells it.
#[derive(Debug)]
pub enum News {
    Settings(Settings),
    Networks(Vec<Network>),
    Joining(String),
    JoinFailed,
    Homes(Vec<Home>),
    Waiting,
    Code(String),
    Paired,
    Things(Vec<Thing>),
    Thing(Thing),
    Gone {
        plugin: String,
        thing: String,
    },
    Lost,
    Refused {
        plugin: String,
        thing: String,
        what: String,
    },
    Battery {
        percent: u8,
        charging: bool,
    },
    Words(Vec<(String, String)>),
}

/// What to do to a thing, in the form the portal takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Do {
    Write { property: String, value: Json },
    Call { action: String, input: Json },
}

/// A request to a thing of a plugin.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Act {
    pub plugin: String,
    pub thing: String,
    #[serde(rename = "do")]
    pub action: Do,
}

/// What the face asks the runtime to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Scan,
    Join { ssid: String, password: String },
    Pair { home: String },
    Act(Act),
    Forget,
    Brightness(u8),
}

/// What the face holds in memory, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footprint {
    pub things: usize,
    pub words: usize,
    pub glyphs: usize,
}

const GLIDE: u64 = 180;
const SLIDE: u64 = 170;
const NOTICE: u64 = 900;
const HOLD: u64 = 2000;
const PACE: u64 = 200;

#[derive(Debug)]
enum Screen {
    Connecting,
    Scanning,
    NoWifi,
    Networks {
        list: Vec<Network>,
        selected: usize,
    },
    Password {
        list: Vec<Network>,
        selected: usize,
        text: String,
        failed: bool,
    },
    Joining(String),
    Homes {
        list: Vec<Home>,
        selected: usize,
    },
    NoHome,
    Waiting,
    Code(String),
    Paired,
    Home,
}

#[derive(Debug)]
struct Search {
    text: String,
    selected: usize,
    hits: Vec<usize>,
}

#[derive(Debug)]
struct Glide {
    from: f32,
    to: f32,
    start: u64,
}

#[derive(Debug)]
struct Slide {
    from: usize,
    direction: i32,
    start: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notice {
    Done,
    Refused,
}

#[derive(Debug)]
struct Hold {
    plugin: Rc<str>,
    thing: Box<str>,
    prop: Box<str>,
    old: Value,
    until: u64,
    sent: Option<u64>,
    pending: Option<Json>,
    ignored: Option<Value>,
}

struct State {
    words: Words,
    fahrenheit: bool,
    screen: Screen,
    lost: bool,
    network: Option<Network>,
    pool: Pool,
    things: Vec<Thing>,
    device: Thing,
    charging: bool,
    confirm: bool,
    at: usize,
    glide: Option<Glide>,
    fill: Option<f32>,
    slide: Option<Slide>,
    slide_progress: f32,
    search: Option<Search>,
    palette: bool,
    notice: Option<(Notice, u64)>,
    holds: Vec<Hold>,
    dirty: bool,
}

/// The whole face. See the module for how a runtime uses it.
pub struct Face {
    ty: Type,
    state: State,
}

impl std::fmt::Debug for Face {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Face")
            .field("things", &self.state.things.len())
            .finish()
    }
}

fn ease(progress: f32) -> f32 {
    1.0 - (1.0 - progress).powi(3)
}

fn number_json(value: f64) -> Json {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn value_json(value: &Value) -> Json {
    match value {
        Value::Num(number) => number_json(*number),
        Value::Bool(on) => json!(on),
        Value::Text(text) => json!(&**text),
        Value::Colour { hue, saturation } => {
            json!({ "hue": number_json(f64::from(*hue)), "saturation": number_json(f64::from(*saturation)) })
        }
        _ => Json::Null,
    }
}

/// The next stop of a grid in a direction, from where a value is now.
fn snap(value: f64, step: f64, direction: f64) -> f64 {
    let at = value / step;
    let near = at.round();
    let base = if (at - near).abs() < 1e-6 {
        near
    } else if direction > 0.0 {
        at.floor()
    } else {
        at.ceil()
    };
    (base + direction) * step
}

fn rank(thing: &Thing, words: &Words) -> (u8, String, String, Rc<str>, Box<str>) {
    let title = plain(words.heard(&thing.title));
    let area = thing.area.as_deref().map(|a| plain(words.heard(a)));
    match area {
        Some(area) if area != title => (1, area, title, thing.plugin.clone(), thing.id.clone()),
        _ => (
            0,
            String::new(),
            title,
            thing.plugin.clone(),
            thing.id.clone(),
        ),
    }
}

impl Face {
    pub fn new(settings: Settings) -> Self {
        let state = State {
            words: Words::new(settings.language),
            fahrenheit: settings.fahrenheit,
            screen: Screen::Connecting,
            lost: false,
            network: None,
            pool: Pool::default(),
            things: Vec::new(),
            device: Thing::device(settings.brightness.clamp(10, 100)),
            charging: false,
            confirm: false,
            at: 0,
            glide: None,
            fill: None,
            slide: None,
            slide_progress: 1.0,
            search: None,
            palette: false,
            notice: None,
            holds: Vec::new(),
            dirty: true,
        };
        Self {
            ty: Type::new(),
            state,
        }
    }

    /// Reads one thing as the portal tells it, sharing what repeats with the others. Prefer it to
    /// [`Thing::parse`] when many things come, as it keeps the most at any moment small.
    pub fn read(&mut self, json: &str) -> Result<Thing, serde_json::Error> {
        Thing::parse_in(json, &mut self.state.pool)
    }

    /// A key was pressed, or repeated while it is held.
    pub fn press(&mut self, key: Key, now: u64) -> Vec<Wish> {
        let mut wishes = Vec::new();
        self.state.press(key, now, &mut wishes);
        wishes
    }

    /// Something happened outside.
    pub fn hear(&mut self, news: News, now: u64) -> Vec<Wish> {
        let mut wishes = Vec::new();
        self.state.hear(news, now, &mut wishes);
        wishes
    }

    /// Time went on. Call it about as often as the screen is drawn.
    pub fn tick(&mut self, now: u64) -> Vec<Wish> {
        let mut wishes = Vec::new();
        self.state.tick(now, &mut wishes);
        wishes
    }

    /// Whether the screen looks different from when it was last drawn, or is moving.
    pub fn changed(&self) -> bool {
        let s = &self.state;
        s.dirty || s.glide.is_some() || s.slide.is_some()
    }

    /// Draws the screen into the canvas.
    pub fn draw(&mut self, canvas: &mut Canvas) {
        canvas.clear(Colour::BLACK);
        let mut pen = Pen {
            c: canvas,
            t: &mut self.ty,
        };
        self.state.paint(&mut pen);
        self.state.dirty = false;
    }

    /// What the face keeps, so that a runtime knows what is left for TLS.
    pub fn footprint(&self) -> Footprint {
        let s = &self.state;
        let things = s.things.capacity() * size_of::<Thing>()
            + s.things.iter().map(Thing::heap).sum::<usize>()
            + s.device.heap();
        Footprint {
            things,
            words: s.words.heap() + s.pool.heap(),
            glyphs: self.ty.cached().0,
        }
    }

    /// The thing on the card now, or nothing when it is the device itself.
    pub fn current(&self) -> Option<&Thing> {
        self.state.things.get(self.state.at)
    }

    /// The things in the order they are met, the device not included.
    pub fn things(&self) -> &[Thing] {
        &self.state.things
    }

    /// Which facet of the thing on the card is shown.
    pub fn facet(&self) -> usize {
        usize::from(self.state.card(self.state.at).at)
    }

    /// The name of the screen, for tests and logs.
    pub fn screen(&self) -> &'static str {
        let s = &self.state;
        match &s.screen {
            Screen::Connecting => "connecting",
            Screen::Scanning => "scanning",
            Screen::NoWifi => "no-wifi",
            Screen::Networks { .. } => "networks",
            Screen::Password { .. } => "password",
            Screen::Joining(_) => "joining",
            Screen::Homes { .. } => "homes",
            Screen::NoHome => "no-home",
            Screen::Waiting => "waiting",
            Screen::Code(_) => "code",
            Screen::Paired => "paired",
            Screen::Home if s.lost => "lost",
            Screen::Home if s.search.is_some() => "search",
            Screen::Home if s.palette => "palette",
            Screen::Home => "home",
        }
    }
}

impl State {
    fn on_device(&self) -> bool {
        !self.things.is_empty() && self.at >= self.things.len()
    }

    fn count(&self) -> usize {
        self.things.len() + 1
    }

    fn card(&self, at: usize) -> &Thing {
        self.things.get(at).unwrap_or(&self.device)
    }

    fn card_mut(&mut self, at: usize) -> &mut Thing {
        if at < self.things.len() {
            &mut self.things[at]
        } else {
            &mut self.device
        }
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            words: &self.words,
            fahrenheit: self.fahrenheit,
            charging: self.charging,
            confirm: self.confirm,
        }
    }

    fn look_of(&self, at: usize) -> Look {
        let thing = self.card(at);
        look::look(thing, usize::from(thing.at), &self.ctx())
    }

    fn title_of(&self, at: usize) -> String {
        let thing = self.card(at);
        if at >= self.things.len() {
            self.words.t("This Cardputer").to_owned()
        } else {
            self.words.heard(&thing.title).to_owned()
        }
    }

    fn visible_fill(&self, at: usize) -> f32 {
        self.fill.unwrap_or_else(|| self.look_of(at).fill)
    }

    fn start_glide(&mut self, before: f32, now: u64) {
        let after = self.look_of(self.at).fill;
        self.fill = Some(before);
        self.glide = ((before - after).abs() > f32::EPSILON).then_some(Glide {
            from: before,
            to: after,
            start: now,
        });
        if self.glide.is_none() {
            self.fill = None;
        }
        self.dirty = true;
    }

    fn key_of(&self) -> Option<(Rc<str>, Box<str>)> {
        self.things
            .get(self.at)
            .map(|t| (t.plugin.clone(), t.id.clone()))
    }

    fn reposition(&mut self, key: Option<(Rc<str>, Box<str>)>, was_device: bool) {
        self.at = if was_device {
            self.things.len()
        } else {
            key.and_then(|(plugin, id)| self.things.iter().position(|t| t.same(&plugin, &id)))
                .unwrap_or(self.at.min(self.things.len()))
        };
        self.glide = None;
        self.fill = None;
        self.dirty = true;
        self.refresh_search();
    }

    fn arrange(&mut self) {
        let words = &self.words;
        self.things.sort_by_cached_key(|t| rank(t, words));
    }

    fn upsert(&mut self, mut new: Thing) {
        let (key, device) = (self.key_of(), self.on_device());
        if let Some(found) = self
            .things
            .iter()
            .position(|t| t.same(&new.plugin, &new.id))
        {
            let old = self.things.remove(found);
            new.keep_view_of(&old);
            for hold in self
                .holds
                .iter_mut()
                .filter(|h| old.same(&h.plugin, &h.thing))
            {
                let local = old
                    .props
                    .iter()
                    .find(|p| *p.name == *hold.prop)
                    .map(|p| p.value.clone());
                if let (Some(prop), Some(local)) =
                    (new.props.iter_mut().find(|p| *p.name == *hold.prop), local)
                {
                    hold.ignored = Some(std::mem::replace(&mut prop.value, local));
                }
            }
        }
        let wanted = rank(&new, &self.words);
        let at = self
            .things
            .partition_point(|t| rank(t, &self.words) < wanted);
        self.things.insert(at, new);
        self.reposition(key, device);
    }

    fn hear(&mut self, news: News, now: u64, wishes: &mut Vec<Wish>) {
        match news {
            News::Settings(settings) => {
                self.words.speak(settings.language);
                self.fahrenheit = settings.fahrenheit;
                let brightness = f64::from(settings.brightness.clamp(10, 100));
                self.device.props[1].value = Value::Num(brightness);
                self.arrange();
                self.dirty = true;
            }
            News::Networks(list) => {
                if self.in_setup() {
                    self.screen = if list.is_empty() {
                        Screen::NoWifi
                    } else {
                        Screen::Networks { list, selected: 0 }
                    };
                }
            }
            News::Joining(name) => {
                if self.in_setup() {
                    self.screen = Screen::Joining(name);
                }
            }
            News::JoinFailed => {
                if let Some(network) = self.network.clone() {
                    let list = vec![network];
                    self.screen = Screen::Password {
                        list,
                        selected: 0,
                        text: String::new(),
                        failed: true,
                    };
                } else {
                    self.screen = Screen::Scanning;
                    wishes.push(Wish::Scan);
                }
            }
            News::Homes(mut list) => {
                if self.in_setup() {
                    if list.len() == 1 {
                        wishes.push(Wish::Pair {
                            home: list.remove(0).id,
                        });
                        self.screen = Screen::Waiting;
                    } else {
                        self.screen = if list.is_empty() {
                            Screen::NoHome
                        } else {
                            Screen::Homes { list, selected: 0 }
                        };
                    }
                }
            }
            News::Waiting => self.screen = Screen::Waiting,
            News::Code(code) => self.screen = Screen::Code(code),
            News::Paired => self.screen = Screen::Paired,
            News::Things(mut list) => {
                list.iter_mut().for_each(|thing| self.pool.share(thing));
                let (key, device) = (self.key_of(), self.on_device());
                self.things = list;
                self.arrange();
                self.screen = Screen::Home;
                self.lost = false;
                self.reposition(key, device);
            }
            News::Thing(mut thing) => {
                self.pool.share(&mut thing);
                self.screen = Screen::Home;
                self.lost = false;
                self.upsert(thing);
            }
            News::Gone { plugin, thing } => {
                let (key, device) = (self.key_of(), self.on_device());
                self.things.retain(|t| !t.same(&plugin, &thing));
                self.holds
                    .retain(|h| !(*h.plugin == *plugin && *h.thing == *thing));
                self.reposition(key, device);
            }
            News::Lost => {
                if matches!(self.screen, Screen::Home) {
                    self.lost = true;
                    self.dirty = true;
                }
            }
            News::Refused {
                plugin,
                thing,
                what,
            } => self.refuse(&plugin, &thing, &what, now),
            News::Battery { percent, charging } => {
                self.device.props[0].value = Value::Num(f64::from(percent.min(100)));
                self.charging = charging;
                self.dirty = true;
            }
            News::Words(list) => {
                self.words.learn(list);
                self.arrange();
                self.dirty = true;
            }
        }
    }

    fn in_setup(&self) -> bool {
        !matches!(self.screen, Screen::Home)
    }

    fn refuse(&mut self, plugin: &str, thing: &str, what: &str, now: u64) {
        if let Some(found) = self
            .holds
            .iter()
            .position(|h| *h.plugin == *plugin && *h.thing == *thing && *h.prop == *what)
        {
            let hold = self.holds.remove(found);
            if let Some(thing) = self.things.iter_mut().find(|t| t.same(plugin, &hold.thing))
                && let Some(prop) = thing.props.iter_mut().find(|p| *p.name == *hold.prop)
            {
                prop.value = hold.old;
            }
        }
        self.fill = None;
        self.glide = None;
        self.notice = Some((Notice::Refused, now + NOTICE));
        self.dirty = true;
    }

    fn tick(&mut self, now: u64, wishes: &mut Vec<Wish>) {
        if let Some(glide) = &self.glide {
            let progress = (now.saturating_sub(glide.start) as f32 / GLIDE as f32).min(1.0);
            if progress >= 1.0 {
                self.glide = None;
                self.fill = None;
            } else {
                self.fill = Some(glide.from + (glide.to - glide.from) * ease(progress));
            }
            self.dirty = true;
        }
        if let Some(slide) = &self.slide {
            let progress = (now.saturating_sub(slide.start) as f32 / SLIDE as f32).min(1.0);
            self.slide_progress = progress;
            if progress >= 1.0 {
                self.slide = None;
            }
            self.dirty = true;
        }
        if self.notice.is_some_and(|(_, until)| now >= until) {
            self.notice = None;
            self.dirty = true;
        }
        let mut finished = Vec::new();
        for (index, hold) in self.holds.iter_mut().enumerate() {
            if let Some(json) = hold
                .pending
                .take_if(|_| hold.sent.is_none_or(|sent| now >= sent + PACE))
            {
                hold.sent = Some(now);
                wishes.push(Wish::Act(Act {
                    plugin: hold.plugin.to_string(),
                    thing: hold.thing.to_string(),
                    action: Do::Write {
                        property: hold.prop.to_string(),
                        value: json,
                    },
                }));
            }
            if now >= hold.until && hold.pending.is_none() {
                finished.push(index);
            }
        }
        for index in finished.into_iter().rev() {
            let hold = self.holds.remove(index);
            if let Some(value) = hold.ignored
                && let Some(thing) = self
                    .things
                    .iter_mut()
                    .find(|t| t.same(&hold.plugin, &hold.thing))
                && let Some(prop) = thing.props.iter_mut().find(|p| *p.name == *hold.prop)
            {
                prop.value = value;
                self.dirty = true;
            }
        }
    }

    fn press(&mut self, key: Key, now: u64, wishes: &mut Vec<Wish>) {
        self.dirty = true;
        match &mut self.screen {
            Screen::Networks { list, selected } => match key {
                Key::Up => *selected = selected.saturating_sub(1),
                Key::Down => *selected = (*selected + 1).min(list.len().saturating_sub(1)),
                Key::Esc => {
                    self.screen = Screen::Scanning;
                    wishes.push(Wish::Scan);
                }
                Key::Ok => {
                    let network = list[*selected].clone();
                    self.network = Some(network.clone());
                    if network.secured {
                        let list = std::mem::take(list);
                        self.screen = Screen::Password {
                            list,
                            selected: *selected,
                            text: String::new(),
                            failed: false,
                        };
                    } else {
                        wishes.push(Wish::Join {
                            ssid: network.name.clone(),
                            password: String::new(),
                        });
                        self.screen = Screen::Joining(network.name);
                    }
                }
                _ => {}
            },
            Screen::Password {
                list,
                selected,
                text,
                ..
            } => match key {
                Key::Char(c) if !c.is_control() && text.chars().count() < 63 => text.push(c),
                Key::Del => {
                    text.pop();
                }
                Key::Esc => {
                    let (list, selected) = (std::mem::take(list), *selected);
                    self.screen = Screen::Networks { list, selected };
                }
                Key::Ok => {
                    if let Some(network) = self.network.clone() {
                        wishes.push(Wish::Join {
                            ssid: network.name.clone(),
                            password: std::mem::take(text),
                        });
                        self.screen = Screen::Joining(network.name);
                    }
                }
                _ => {}
            },
            Screen::Homes { list, selected } => match key {
                Key::Up => *selected = selected.saturating_sub(1),
                Key::Down => *selected = (*selected + 1).min(list.len().saturating_sub(1)),
                Key::Esc => {
                    self.screen = Screen::Scanning;
                    wishes.push(Wish::Scan);
                }
                Key::Ok => {
                    wishes.push(Wish::Pair {
                        home: list[*selected].id.clone(),
                    });
                    self.screen = Screen::Waiting;
                }
                _ => {}
            },
            Screen::Waiting | Screen::Code(_) | Screen::NoHome | Screen::NoWifi => {
                if key == Key::Esc {
                    self.screen = Screen::Scanning;
                    wishes.push(Wish::Scan);
                }
            }
            Screen::Home => self.press_home(key, now, wishes),
            Screen::Connecting | Screen::Scanning | Screen::Joining(_) | Screen::Paired => {}
        }
    }

    fn refresh_search(&mut self) {
        let Some(search) = &self.search else { return };
        let query = plain(&search.text);
        let rank_of = |title: &str| {
            let title = plain(title);
            if title.starts_with(&query) {
                0
            } else if title.contains(&query) {
                1
            } else {
                9
            }
        };
        let mut hits: Vec<(u8, String, usize)> = (0..self.count())
            .map(|at| {
                let title = self.title_of(at);
                (rank_of(&title), plain(&title), at)
            })
            .filter(|(rank, ..)| *rank < 9)
            .collect();
        hits.sort();
        let hits: Vec<usize> = hits.into_iter().take(3).map(|(.., at)| at).collect();
        if let Some(search) = &mut self.search {
            search.selected = search.selected.min(hits.len().saturating_sub(1));
            search.hits = hits;
        }
    }

    fn press_search(&mut self, key: Key) {
        let Some(search) = &mut self.search else {
            return;
        };
        match key {
            Key::Up => search.selected = search.selected.saturating_sub(1),
            Key::Down => {
                search.selected = (search.selected + 1).min(search.hits.len().saturating_sub(1))
            }
            Key::Ok => {
                if let Some(at) = search.hits.get(search.selected).copied() {
                    self.at = at;
                    self.search = None;
                    self.fill = None;
                }
            }
            Key::Esc => self.search = None,
            Key::Del => {
                search.text.pop();
                search.selected = 0;
                if search.text.is_empty() {
                    self.search = None;
                }
            }
            Key::Char(c) if search.text.chars().count() < 14 && !c.is_control() => {
                search.text.push(c);
                search.selected = 0;
            }
            _ => {}
        }
        self.refresh_search();
    }

    fn press_home(&mut self, key: Key, now: u64, wishes: &mut Vec<Wish>) {
        if self.lost {
            return;
        }
        if self.search.is_some() {
            return self.press_search(key);
        }
        if self.palette {
            return self.press_palette(key, now, wishes);
        }
        let n = self.count();
        let was_confirming = std::mem::take(&mut self.confirm);
        match key {
            Key::Up | Key::Down => {
                let direction = if key == Key::Down { 1 } else { -1 };
                self.slide = Some(Slide {
                    from: self.at,
                    direction,
                    start: now,
                });
                self.slide_progress = 0.0;
                self.at = (self.at + n).wrapping_add_signed(direction as isize) % n;
                self.fill = None;
                self.glide = None;
                self.notice = None;
            }
            Key::Tab => {
                let at = self.at;
                let count = self.card(at).facets.len();
                if count > 1 {
                    let thing = self.card_mut(at);
                    thing.at = (thing.at + 1) % count as u8;
                }
                self.fill = None;
                self.glide = None;
                self.notice = None;
            }
            Key::Esc => {
                let at = self.at;
                self.card_mut(at).at = 0;
                self.fill = None;
                self.glide = None;
            }
            Key::Left | Key::Right => {
                self.arrow(if key == Key::Right { 1.0 } else { -1.0 }, now, wishes)
            }
            Key::Ok => self.confirm_key(was_confirming, now, wishes),
            Key::Char(c) if c.is_alphanumeric() => {
                self.search = Some(Search {
                    text: c.to_string(),
                    selected: 0,
                    hits: Vec::new(),
                });
                self.fill = None;
                self.refresh_search();
            }
            Key::Char(_) | Key::Del => {}
        }
    }

    fn facet_now(&self) -> Option<Facet> {
        let thing = self.card(self.at);
        thing
            .available
            .then(|| thing.facets.get(usize::from(thing.at)).copied())
            .flatten()
    }

    fn press_palette(&mut self, key: Key, now: u64, wishes: &mut Vec<Wish>) {
        let Some(Facet::Colour { prop, on }) = self.facet_now() else {
            self.palette = false;
            return;
        };
        let (hue, saturation) = look::colour_of(self.card(self.at), prop);
        let (hue, saturation) = match key {
            Key::Left => ((hue - 6.0).rem_euclid(360.0), saturation),
            Key::Right => ((hue + 6.0).rem_euclid(360.0), saturation),
            Key::Up => (hue, (saturation + 8.0).min(100.0)),
            Key::Down => (hue, (saturation - 8.0).max(0.0)),
            Key::Ok | Key::Esc | Key::Tab => {
                self.palette = false;
                return;
            }
            _ => return,
        };
        self.set_colour(prop, on, hue, saturation, now, wishes);
    }

    fn set_colour(
        &mut self,
        prop: u8,
        on: Option<u8>,
        hue: f32,
        saturation: f32,
        now: u64,
        wishes: &mut Vec<Wish>,
    ) {
        let palette = match &self.card(self.at).prop(prop).shape {
            Shape::Colour(palette) => *palette,
            _ => Palette::default(),
        };
        let (hue, saturation) = palette.of_view(hue, saturation);
        self.switch_on(on, now, wishes);
        self.write(prop, Value::Colour { hue, saturation }, now, wishes);
    }

    fn switch_on(&mut self, on: Option<u8>, now: u64, wishes: &mut Vec<Wish>) {
        if let Some(on) = on
            && !self.card(self.at).is_on()
        {
            self.write(on, Value::Bool(true), now, wishes);
        }
    }

    /// Shows a new value at once and asks for it, at most 5 times a second.
    fn write(&mut self, prop: u8, value: Value, now: u64, wishes: &mut Vec<Wish>) {
        let at = self.at;
        let thing = self.card_mut(at);
        let (plugin, id) = (thing.plugin.clone(), thing.id.clone());
        let slot = &mut thing.props[usize::from(prop)];
        let (name, old) = (slot.name.clone(), slot.value.clone());
        slot.value = value.clone();
        let json = value_json(&value);
        let found = self
            .holds
            .iter()
            .position(|h| h.plugin == plugin && h.thing == id && h.prop == name);
        let hold = match found {
            Some(found) => &mut self.holds[found],
            None => {
                self.holds.push(Hold {
                    plugin: plugin.clone(),
                    thing: id.clone(),
                    prop: name.clone(),
                    old,
                    until: 0,
                    sent: None,
                    pending: None,
                    ignored: None,
                });
                self.holds.last_mut().expect("just pushed")
            }
        };
        hold.until = now + HOLD;
        hold.ignored = None;
        if hold.sent.is_none_or(|sent| now >= sent + PACE) {
            hold.sent = Some(now);
            hold.pending = None;
            wishes.push(Wish::Act(Act {
                plugin: plugin.to_string(),
                thing: id.to_string(),
                action: Do::Write {
                    property: name.to_string(),
                    value: json,
                },
            }));
        } else {
            hold.pending = Some(json);
        }
    }

    fn call(&mut self, action: u8, input: Json, wishes: &mut Vec<Wish>) {
        let thing = self.card(self.at);
        wishes.push(Wish::Act(Act {
            plugin: thing.plugin.to_string(),
            thing: thing.id.to_string(),
            action: Do::Call {
                action: thing.action(action).name.to_string(),
                input,
            },
        }));
    }

    fn range_of(&self, prop: u8) -> (Range, f64, f64) {
        let range = match &self.card(self.at).prop(prop).shape {
            Shape::Number(range) => *range,
            _ => Range {
                min: f32::NAN,
                max: f32::NAN,
                step: f32::NAN,
            },
        };
        let low = if range.min.is_finite() {
            f64::from(range.min)
        } else {
            0.0
        };
        let high = if range.max.is_finite() {
            f64::from(range.max)
        } else {
            100.0
        };
        (range, low, high)
    }

    fn current(&self, prop: u8) -> Option<f64> {
        match self.card(self.at).prop(prop).value {
            Value::Num(value) => Some(value),
            _ => None,
        }
    }

    fn arrow(&mut self, direction: f64, now: u64, wishes: &mut Vec<Wish>) {
        let Some(facet) = self.facet_now() else {
            return;
        };
        let before = self.visible_fill(self.at);
        let mut moved = true;
        match facet {
            Facet::Level { level, on } => {
                let thing = self.card(self.at);
                if !thing.is_on() && direction < 0.0 {
                    return;
                }
                let (range, low, high) = self.range_of(level);
                let unit = &thing.prop(level).unit;
                let step = look::step_of(
                    Range {
                        min: low as f32,
                        max: high as f32,
                        step: range.step,
                    },
                    unit,
                );
                let value =
                    snap(self.current(level).unwrap_or(low), step, direction).clamp(low, high);
                self.switch_on(on, now, wishes);
                self.write(level, Value::Num(value), now, wishes);
            }
            Facet::Number { prop } => {
                let (range, low, high) = self.range_of(prop);
                let unit = self.card(self.at).prop(prop).unit.clone();
                let f = self.fahrenheit;
                let converted = unit.is_temperature() && (unit == Unit::Celsius) == f;
                let shown = look::degrees(self.current(prop).unwrap_or(low), &unit, f);
                let (low_shown, high_shown) =
                    (look::degrees(low, &unit, f), look::degrees(high, &unit, f));
                let each = if converted { f32::NAN } else { range.step };
                let step = look::step_of(
                    Range {
                        min: low_shown as f32,
                        max: high_shown as f32,
                        step: each,
                    },
                    &unit,
                );
                let raw = look::from_degrees(snap(shown, step, direction), &unit, f);
                self.write(prop, Value::Num(raw.clamp(low, high)), now, wishes);
            }
            Facet::Warmth { prop, on } => {
                let (_, low, high) = self.range_of(prop);
                let step = ((high - low) / 15.0).round().max(1.0);
                let value =
                    (self.current(prop).unwrap_or(2900.0) + direction * step).clamp(low, high);
                self.switch_on(on, now, wishes);
                self.write(prop, Value::Num(value), now, wishes);
            }
            Facet::Colour { prop, on } => {
                let (hue, saturation) = look::colour_of(self.card(self.at), prop);
                let chosen = look::chosen_tone(hue, saturation);
                let n = HUES.len();
                let next = match chosen {
                    Some(i) => (i + n).wrapping_add_signed(direction as isize) % n,
                    None if direction > 0.0 => 0,
                    None => n - 1,
                };
                self.set_colour(prop, on, HUES[next].1, TONE_SATURATION, now, wishes);
            }
            Facet::Choose { .. } | Facet::Pick { .. } => {
                if let Some((options, now_at)) = look::options_of(self.card(self.at), facet) {
                    let n = options.len();
                    let next = (now_at + n).wrapping_add_signed(direction as isize) % n;
                    let at = self.at;
                    let thing = self.card_mut(at);
                    if let Some(slot) = thing.facets.iter().position(|f| *f == facet) {
                        thing.picks[slot] = next as u8;
                    }
                }
                moved = false;
            }
            Facet::Screen => {
                let value = self.current(1).unwrap_or(100.0);
                let next = (value + direction * 10.0).clamp(10.0, 100.0);
                self.device.props[1].value = Value::Num(next);
                wishes.push(Wish::Brightness(next as u8));
            }
            _ => moved = false,
        }
        if moved {
            self.start_glide(before, now);
        }
        self.dirty = true;
    }

    fn confirm_key(&mut self, was_confirming: bool, now: u64, wishes: &mut Vec<Wish>) {
        let Some(facet) = self.facet_now() else {
            return;
        };
        let before = self.visible_fill(self.at);
        let done = |s: &mut Self| s.notice = Some((Notice::Done, now + NOTICE));
        match facet {
            Facet::Status { .. } => {
                if let Facet::Status { start, pause, .. } = facet {
                    let look = self.look_of(self.at);
                    let action = if look.sign == look::Sign::Pause {
                        pause
                    } else {
                        start
                    }
                    .or(pause)
                    .or(start);
                    if let Some(action) = action.filter(|_| look.go) {
                        self.call(action, Json::Null, wishes);
                        done(self);
                    }
                }
            }
            Facet::Do { action } => {
                self.call(action, Json::Null, wishes);
                done(self);
            }
            Facet::Choose { action } => {
                if let Some((options, chosen)) = look::options_of(self.card(self.at), facet) {
                    let value = options[chosen].value.json();
                    let input = match &self.card(self.at).action(action).input {
                        Input::Choice {
                            field: Some(field), ..
                        } => json!({ field.to_string(): value }),
                        _ => value,
                    };
                    self.call(action, input, wishes);
                    done(self);
                }
            }
            Facet::Pick { prop } => {
                if let Some((options, chosen)) = look::options_of(self.card(self.at), facet) {
                    let value = match &options[chosen].value {
                        crate::model::Scalar::Text(text) => Value::Text(text.clone()),
                        crate::model::Scalar::Num(number) => Value::Num(*number),
                        crate::model::Scalar::Bool(on) => Value::Bool(*on),
                        crate::model::Scalar::Other => return,
                    };
                    self.write(prop, value, now, wishes);
                    let at = self.at;
                    let thing = self.card_mut(at);
                    if let Some(slot) = thing.facets.iter().position(|f| *f == facet) {
                        thing.picks[slot] = u8::MAX;
                    }
                    done(self);
                }
            }
            Facet::Level { on, .. } | Facet::Warmth { on, .. } => {
                self.toggle(on, before, now, wishes)
            }
            Facet::Switch { on } => self.toggle(Some(on), before, now, wishes),
            Facet::Colour { prop, on } => {
                self.switch_on(on, now, wishes);
                let _ = prop;
                self.fill = None;
                self.glide = None;
                self.palette = true;
            }
            Facet::Disconnect => {
                if was_confirming {
                    wishes.push(Wish::Forget);
                    self.things.clear();
                    self.holds.clear();
                    self.at = 0;
                    self.screen = Screen::Connecting;
                } else {
                    self.confirm = true;
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn toggle(&mut self, on: Option<u8>, before: f32, now: u64, wishes: &mut Vec<Wish>) {
        let Some(on) = on else { return };
        let next = !self.card(self.at).is_on();
        self.write(on, Value::Bool(next), now, wishes);
        self.start_glide(before, now);
    }

    fn paint(&self, pen: &mut Pen) {
        let words = &self.words;
        match &self.screen {
            Screen::Connecting => pen.say(Icon::Off, words.t("Connecting"), "", Colour::SOFT),
            Screen::Scanning => {
                pen.say(Icon::Router, words.t("Looking for Wi-Fi"), "", Colour::SOFT)
            }
            Screen::NoWifi => pen.say(
                Icon::Off,
                words.t("No Wi-Fi found"),
                words.t("Looking again"),
                Colour::ORANGE,
            ),
            Screen::Networks { list, selected } => {
                let rows: Vec<_> = list
                    .iter()
                    .map(|n| (n.name.clone(), String::new()))
                    .collect();
                pen.rows(
                    words.t("Choose Wi-Fi"),
                    &rows,
                    *selected,
                    false,
                    Colour::WHITE,
                );
            }
            Screen::Password { text, failed, .. } => {
                let name = self.network.as_ref().map_or("", |n| n.name.as_str());
                let ask = words.t("Password for “{name}”").replace("{name}", name);
                if *failed {
                    pen.typing(words.t("Wrong password"), Colour::ORANGE, text);
                } else {
                    pen.typing(&ask, Colour::SOFT, text);
                }
            }
            Screen::Joining(name) => {
                pen.say(Icon::Router, words.t("Connecting"), name, Colour::SOFT)
            }
            Screen::Homes { list, selected } => {
                let rows: Vec<_> = list
                    .iter()
                    .map(|h| (h.name.clone(), String::new()))
                    .collect();
                pen.rows(
                    words.t("Choose home"),
                    &rows,
                    *selected,
                    false,
                    Colour::WHITE,
                );
            }
            Screen::NoHome => pen.say(
                Icon::Off,
                words.t("No home found"),
                words.t("Looking again"),
                Colour::ORANGE,
            ),
            Screen::Waiting => pen.say(
                Icon::Phone,
                words.t("Open Add device"),
                words.t("Settings, You, Add"),
                Colour::SOFT,
            ),
            Screen::Code(code) => pen.code(
                words.t("Enter in Open Home"),
                code,
                words.t("Settings, You, Add"),
            ),
            Screen::Paired => pen.say(Icon::Check, words.t("Connected"), "", Colour::WHITE),
            Screen::Home => self.paint_home(pen),
        }
    }

    fn paint_home(&self, pen: &mut Pen) {
        let words = &self.words;
        if self.lost {
            return pen.say(
                Icon::Off,
                words.t("No connection"),
                words.t("Reconnecting"),
                Colour::ORANGE,
            );
        }
        if let Some(search) = &self.search {
            let rows: Vec<_> = search
                .hits
                .iter()
                .map(|at| (self.title_of(*at), self.short(*at)))
                .collect();
            pen.rows(&search.text, &rows, search.selected, true, Colour::WHITE);
            if rows.is_empty() {
                pen.put(
                    words.t("No such thing"),
                    14.0,
                    74.0,
                    18,
                    crate::text::Weight::Regular,
                    Colour::SOFT,
                    crate::text::Align::Left,
                );
            }
            return;
        }
        if self.palette {
            let thing = self.card(self.at);
            if let Some(Facet::Colour { prop, .. }) = thing.facets.get(usize::from(thing.at)) {
                let (hue, saturation) = look::colour_of(thing, *prop);
                return pen.palette(hue, saturation);
            }
        }
        match &self.slide {
            Some(slide) if slide.from < self.count() => {
                let e = ease(self.slide_progress);
                let (height, d) = (HEIGHT as f32, slide.direction as f32);
                let saved = pen.c.state();
                pen.c.translate(0, (-d * height * e).round() as i32);
                self.paint_card(pen, slide.from, None);
                pen.c.restore(saved);
                pen.c.translate(0, (d * height * (1.0 - e)).round() as i32);
                pen.c.rect(0.0, 0.0, WIDTH as f32, height, Colour::BLACK);
                self.paint_card(pen, self.at, None);
                pen.c.restore(saved);
            }
            _ => self.paint_card(pen, self.at, self.fill),
        }
    }

    fn short(&self, at: usize) -> String {
        let thing = self.card(at);
        if !thing.is_on() {
            self.words.t("Off").to_owned()
        } else if matches!(
            thing.facets.first(),
            Some(crate::facet::Facet::Switch { .. })
        ) {
            self.words.t("On").to_owned()
        } else {
            self.look_of(at).value
        }
    }

    fn paint_card(&self, pen: &mut Pen, at: usize, fill: Option<f32>) {
        let thing = self.card(at);
        let title = self.title_of(at);
        if !thing.available {
            return pen.unreachable(&title, self.words.t("Not responding"));
        }
        let look = self.look_of(at);
        let notice = self.notice.filter(|_| at == self.at).map(|(kind, _)| kind);
        let card = Card {
            title: &title,
            icon: thing.icon,
            count: thing.facets.len(),
            now: usize::from(thing.at),
            done: notice == Some(Notice::Done),
            refused: notice == Some(Notice::Refused),
        };
        pen.card(&card, &look, fill);
    }
}
