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
use crate::model::{Input, Palette, Pool, Range, Shape, Thing, Told, Unit, Value};
use crate::outbox::Outbox;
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
    Online,
    Searching,
    Homes(Vec<Home>),
    Waiting,
    Code(String),
    Paired,
    Unpaired,
    Stranger,
    Things(Vec<Thing>),
    ListBegin,
    ListItem(Thing),
    ListEnd,
    ListAbort,
    Thing(Thing),
    Gone {
        plugin: String,
        thing: String,
    },
    Lost,
    Done {
        plugin: String,
        thing: String,
        what: String,
    },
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

/// What the face asks the runtime to do. Its `Debug` leaves out the password of a Wi-Fi.
#[derive(Clone, PartialEq)]
pub enum Wish {
    Scan,
    Join { ssid: String, password: String },
    Pair { home: String },
    Act(Act),
    Forget,
    Brightness(u8),
}

impl std::fmt::Debug for Wish {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scan => formatter.write_str("Scan"),
            Self::Join { ssid, .. } => formatter
                .debug_struct("Join")
                .field("ssid", ssid)
                .field("password", &"<hidden>")
                .finish(),
            Self::Pair { home } => formatter.debug_struct("Pair").field("home", home).finish(),
            Self::Act(act) => formatter.debug_tuple("Act").field(act).finish(),
            Self::Forget => formatter.write_str("Forget"),
            Self::Brightness(percent) => {
                formatter.debug_tuple("Brightness").field(percent).finish()
            }
        }
    }
}

/// A text that is never printed: the password of a Wi-Fi while it is typed.
#[derive(Default)]
struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("<hidden>")
    }
}

impl std::ops::Deref for Secret {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl std::ops::DerefMut for Secret {
    fn deref_mut(&mut self) -> &mut String {
        &mut self.0
    }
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
const MAX_LIST: usize = 32;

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
        text: Secret,
        failed: bool,
    },
    Joining(String),
    Searching,
    Homes {
        list: Vec<Home>,
        selected: usize,
    },
    NoHome,
    Address {
        text: String,
    },
    Stranger,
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

/// Which thing the person was on, and whether it was the card of the device, when a list began.
type Anchor = (Option<(Rc<str>, Box<str>)>, bool);

#[derive(Debug)]
struct Hold {
    plugin: Rc<str>,
    thing: Box<str>,
    prop: Box<str>,
    told: Value,
    heard: bool,
    until: Option<u64>,
}

impl Hold {
    fn is_of(&self, plugin: &str, thing: &str, prop: &str) -> bool {
        *self.plugin == *plugin && *self.thing == *thing && *self.prop == *prop
    }

    fn is_over(&self, now: u64) -> bool {
        self.until.is_some_and(|until| now >= until)
    }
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
    outbox: Outbox,
    anchor: Option<Anchor>,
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

/// A number that a schema allows, or nothing when no number does: inside the range, whole when
/// the schema says so, and finite.
fn settle(value: f64, low: f64, high: f64, whole: bool) -> Option<f64> {
    let (low, high) = if whole {
        (low.ceil(), high.floor())
    } else {
        (low, high)
    };
    if !(value.is_finite() && low.is_finite() && high.is_finite() && low <= high) {
        return None;
    }
    let value = if whole { value.round() } else { value };
    Some(value.max(low).min(high))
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
            outbox: Outbox::default(),
            anchor: None,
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

    /// Builds a thing that was read on another thread, sharing what repeats with the others. It fails
    /// for a thing whose id or plugin is too long to be asked for.
    pub fn build(&mut self, told: Told) -> Result<Thing, serde_json::Error> {
        told.build(&mut self.state.pool)
    }

    /// The texts of the thing on the card that a plugin wrote and that have no translation yet, each
    /// with the id of its plugin. A runtime asks the portal for them.
    pub fn unheard(&self) -> Vec<(String, String)> {
        let s = &self.state;
        let Some(thing) = s.things.get(s.at) else {
            return Vec::new();
        };
        let mut texts: Vec<&str> = vec![&thing.title];
        texts.extend(thing.area.as_deref());
        for prop in &thing.props {
            texts.extend(prop.title.as_deref());
            if let Shape::Choice(options) = &prop.shape {
                texts.extend(options.iter().filter_map(|c| c.title.as_deref()));
            }
        }
        for action in &thing.actions {
            texts.push(&action.title);
            if let Input::Choice { title, options, .. } = &action.input {
                texts.extend(title.as_deref());
                texts.extend(options.iter().filter_map(|c| c.title.as_deref()));
            }
        }
        let mut wanted: Vec<(String, String)> = Vec::new();
        for text in texts {
            let pair = (thing.plugin.to_string(), text.to_owned());
            if !text.is_empty() && !s.words.knows(text) && !wanted.contains(&pair) {
                wanted.push(pair);
            }
        }
        wanted
    }

    /// A key was pressed, or repeated while it is held.
    pub fn press(&mut self, key: Key, now: u64) -> Vec<Wish> {
        let mut wishes = Vec::new();
        self.state.press(key, now, &mut wishes);
        if self.state.anchor.is_some() {
            self.state.anchor = Some((self.state.key_of(), self.state.on_device()));
        }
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

    /// The pairing code on the screen, as the person types it at the portal.
    pub fn code(&self) -> Option<&str> {
        match &self.state.screen {
            Screen::Code(code) => Some(code),
            _ => None,
        }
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
            Screen::Searching => "searching",
            Screen::Homes { .. } => "homes",
            Screen::NoHome => "no-home",
            Screen::Address { .. } => "address",
            Screen::Stranger => "stranger",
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

    fn place(&self, key: Option<(Rc<str>, Box<str>)>, was_device: bool) -> usize {
        if was_device {
            self.things.len()
        } else {
            key.and_then(|(plugin, id)| self.things.iter().position(|t| t.same(&plugin, &id)))
                .unwrap_or(self.at.min(self.things.len()))
        }
    }

    fn reposition(&mut self, key: Option<(Rc<str>, Box<str>)>, was_device: bool) {
        self.at = self.place(key, was_device);
        self.glide = None;
        self.fill = None;
        self.dirty = true;
        self.refresh_search();
    }

    fn arrange(&mut self) {
        let words = &self.words;
        self.things.sort_by_cached_key(|t| rank(t, words));
    }

    fn upsert(&mut self, new: Thing, now: u64) {
        let (key, device) = (self.key_of(), self.on_device());
        self.insert(new, now);
        self.reposition(key, device);
    }

    fn insert(&mut self, mut new: Thing, now: u64) {
        if let Some(found) = self
            .things
            .iter()
            .position(|t| t.same(&new.plugin, &new.id))
        {
            let old = self.things.remove(found);
            new.keep_view_of(&old);
            Self::guard(&mut self.holds, &old, &mut new, now);
        }
        let wanted = rank(&new, &self.words);
        let at = self
            .things
            .partition_point(|t| rank(t, &self.words) < wanted);
        self.things.insert(at, new);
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
            News::Networks(mut list) => {
                self.dirty = true;
                list.retain(|network| network.name.len() <= 32);
                list.truncate(MAX_LIST);
                if self.in_setup() {
                    self.screen = if list.is_empty() {
                        Screen::NoWifi
                    } else {
                        Screen::Networks { list, selected: 0 }
                    };
                }
            }
            News::Joining(name) => {
                self.dirty = true;
                if self.in_setup() {
                    self.screen = Screen::Joining(name);
                }
            }
            News::JoinFailed => {
                self.dirty = true;
                if let Some(network) = self.network.clone() {
                    let list = vec![network];
                    self.screen = Screen::Password {
                        list,
                        selected: 0,
                        text: Secret::default(),
                        failed: true,
                    };
                } else {
                    self.screen = Screen::Scanning;
                    wishes.push(Wish::Scan);
                }
            }
            News::Online => {
                if matches!(self.screen, Screen::Joining(_)) {
                    self.dirty = true;
                    self.screen = Screen::Connecting;
                }
            }
            News::Searching => {
                if self.in_setup() && !matches!(self.screen, Screen::Address { .. }) {
                    self.dirty = true;
                    self.screen = Screen::Searching;
                }
            }
            News::Homes(mut list) => {
                self.dirty = true;
                list.retain(|home| home.id.len() <= crate::model::MAX_TEXT);
                list.truncate(MAX_LIST);
                for home in &mut list {
                    home.name = crate::model::short(&home.name).into();
                }
                if self.in_setup() && !matches!(self.screen, Screen::Address { .. }) {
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
            News::Waiting => {
                self.dirty = true;
                self.screen = Screen::Waiting;
            }
            News::Code(code) => {
                self.dirty = true;
                self.screen = Screen::Code(code.chars().take(16).collect());
            }
            News::Paired => {
                self.dirty = true;
                self.screen = Screen::Paired;
            }
            News::Unpaired => {
                self.dirty = true;
                self.things.clear();
                self.holds.clear();
                self.outbox.clear();
                self.at = 0;
                self.lost = false;
                self.confirm = false;
                self.screen = Screen::Waiting;
            }
            News::Stranger => {
                self.dirty = true;
                self.things.clear();
                self.holds.clear();
                self.outbox.clear();
                self.at = 0;
                self.lost = false;
                self.screen = Screen::Stranger;
            }
            News::Things(mut list) => {
                list.iter_mut().for_each(|thing| self.pool.share(thing));
                let (key, device) = (self.key_of(), self.on_device());
                let old = std::mem::take(&mut self.things);
                for new in &mut list {
                    if let Some(before) = old.iter().find(|t| t.same(&new.plugin, &new.id)) {
                        new.keep_view_of(before);
                        Self::guard(&mut self.holds, before, new, now);
                    }
                }
                self.things = list;
                self.forget_gone();
                drop(old);
                self.pool.prune();
                self.arrange();
                self.screen = Screen::Home;
                self.lost = false;
                self.reposition(key, device);
            }
            News::ListBegin => {
                self.things.iter_mut().for_each(|thing| thing.fresh = false);
                self.anchor = Some((self.key_of(), self.on_device()));
            }
            News::ListItem(mut thing) => {
                self.pool.share(&mut thing);
                thing.fresh = true;
                self.insert(thing, now);
                if let Some((key, device)) = self.anchor.clone() {
                    self.at = self.place(key, device);
                }
                self.dirty = true;
                self.refresh_search();
            }
            News::ListEnd => {
                let (key, device) = self
                    .anchor
                    .take()
                    .unwrap_or_else(|| (self.key_of(), self.on_device()));
                self.things.retain(|thing| thing.fresh);
                self.things.shrink_to_fit();
                self.forget_gone();
                self.pool.prune();
                self.arrange();
                self.screen = Screen::Home;
                self.lost = false;
                self.reposition(key, device);
            }
            News::ListAbort => {
                self.anchor = None;
                self.pool.prune();
            }
            News::Thing(mut thing) => {
                self.pool.share(&mut thing);
                self.screen = Screen::Home;
                self.lost = false;
                self.upsert(thing, now);
                self.pool.prune();
            }
            News::Gone { plugin, thing } => {
                let (key, device) = (self.key_of(), self.on_device());
                self.things.retain(|t| !t.same(&plugin, &thing));
                self.forget_gone();
                self.pool.prune();
                self.reposition(key, device);
            }
            News::Lost => {
                if matches!(self.screen, Screen::Home) {
                    self.lost = true;
                    self.dirty = true;
                }
            }
            News::Done {
                plugin,
                thing,
                what,
            } => {
                self.outbox.answered(&plugin, &thing, &what);
                self.release(&plugin, &thing, &what, now);
                self.send(now, wishes);
            }
            News::Refused {
                plugin,
                thing,
                what,
            } => {
                self.outbox.answered(&plugin, &thing, &what);
                if !self.outbox.has(&plugin, &thing, &what) {
                    self.refuse(&plugin, &thing, &what, now);
                }
                self.send(now, wishes);
            }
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

    fn forget_gone(&mut self) {
        let things = &self.things;
        let is_here = |plugin: &str, thing: &str| things.iter().any(|t| t.same(plugin, thing));
        self.holds.retain(|h| is_here(&h.plugin, &h.thing));
        self.outbox.keep(is_here);
    }

    fn send(&mut self, now: u64, wishes: &mut Vec<Wish>) {
        wishes.extend(self.outbox.due(now).into_iter().map(Wish::Act));
    }

    /// The home has taken a change. When no newer one is behind it, the value is held a little
    /// longer, until the news of it has come.
    fn release(&mut self, plugin: &str, thing: &str, what: &str, now: u64) {
        if self.outbox.has(plugin, thing, what) {
            return;
        }
        let hold = self.holds.iter_mut().find(|h| h.is_of(plugin, thing, what));
        if let Some(hold) = hold {
            hold.until = Some(now + HOLD);
        }
    }

    fn take_back(&mut self, plugin: &str, thing: &str, what: &str) {
        let found = self.holds.iter().position(|h| h.is_of(plugin, thing, what));
        if let Some(found) = found {
            let hold = self.holds.remove(found);
            self.show_again(&hold.plugin, &hold.thing, &hold.prop, hold.told);
        }
    }

    fn refuse(&mut self, plugin: &str, thing: &str, what: &str, now: u64) {
        self.take_back(plugin, thing, what);
        self.fill = None;
        self.glide = None;
        self.notice = Some((Notice::Refused, now + NOTICE));
        self.dirty = true;
    }

    /// Shows again the last value that the home told, when a change did not stay.
    fn show_again(&mut self, plugin: &str, thing: &str, prop: &str, told: Value) {
        if let Some(thing) = self.things.iter_mut().find(|t| t.same(plugin, thing))
            && let Some(prop) = thing.props.iter_mut().find(|p| *p.name == *prop)
        {
            prop.value = told;
        }
        self.dirty = true;
    }

    /// Lets news of a thing in without undoing a change that is being made. A change is held until
    /// the home has answered it and had the time to tell the result. News after that is the home
    /// telling what is true, and ends the hold.
    fn guard(holds: &mut Vec<Hold>, old: &Thing, new: &mut Thing, now: u64) {
        holds.retain_mut(|hold| {
            if !old.same(&hold.plugin, &hold.thing) {
                return true;
            }
            let Some(told) = new.props.iter_mut().find(|p| *p.name == *hold.prop) else {
                return true;
            };
            if hold.is_over(now) {
                return false;
            }
            let Some(local) = old.props.iter().find(|p| *p.name == *hold.prop) else {
                return true;
            };
            hold.told = std::mem::replace(&mut told.value, local.value.clone());
            hold.heard = true;
            true
        });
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
        for (plugin, thing, what) in self.outbox.give_up(now) {
            if !self.outbox.has(&plugin, &thing, &what) {
                self.take_back(&plugin, &thing, &what);
            }
        }
        self.send(now, wishes);
        self.hold_palette(now);
        let (over, holds) = std::mem::take(&mut self.holds)
            .into_iter()
            .partition(|hold| hold.is_over(now));
        self.holds = holds;
        let over: Vec<Hold> = over;
        for hold in over.into_iter().filter(|hold| hold.heard) {
            self.show_again(&hold.plugin, &hold.thing, &hold.prop, hold.told);
        }
    }

    /// Holds the colour for as long as the palette is open, because the home rounds a colour to what
    /// a lamp can show, and that would move the mark under the hand.
    fn hold_palette(&mut self, now: u64) {
        let Some(Facet::Colour { prop, .. }) = self.facet_now().filter(|_| self.palette) else {
            return;
        };
        let thing = self.card(self.at);
        let (plugin, id) = (thing.plugin.clone(), thing.id.clone());
        let name = thing.prop(prop).name.clone();
        let hold = self.holds.iter_mut().find(|h| h.is_of(&plugin, &id, &name));
        if let Some(until) = hold.and_then(|hold| hold.until.as_mut()) {
            *until = now + HOLD;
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
                            text: Secret::default(),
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
                Key::Char(c) if !c.is_control() && text.len() + c.len_utf8() <= 63 => text.push(c),
                Key::Del => {
                    text.pop();
                }
                Key::Esc => {
                    text.clear();
                    let (list, selected) = (std::mem::take(list), *selected);
                    self.screen = Screen::Networks { list, selected };
                }
                Key::Ok => {
                    if let Some(network) = self.network.clone() {
                        wishes.push(Wish::Join {
                            ssid: network.name.clone(),
                            password: std::mem::take(text).0,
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
            Screen::NoHome => match key {
                Key::Esc => {
                    self.screen = Screen::Scanning;
                    wishes.push(Wish::Scan);
                }
                Key::Ok => {
                    self.screen = Screen::Address {
                        text: String::new(),
                    }
                }
                Key::Char(c) if !c.is_control() => {
                    self.screen = Screen::Address {
                        text: c.to_string(),
                    }
                }
                _ => {}
            },
            Screen::Address { text } => match key {
                Key::Char(c) if !c.is_control() && !c.is_whitespace() && text.len() < 80 => {
                    text.push(c)
                }
                Key::Del => {
                    text.pop();
                }
                Key::Esc => self.screen = Screen::NoHome,
                Key::Ok if !text.is_empty() => {
                    wishes.push(Wish::Pair {
                        home: std::mem::take(text),
                    });
                    self.screen = Screen::Waiting;
                }
                _ => {}
            },
            Screen::Stranger => {
                if key == Key::Esc {
                    wishes.push(Wish::Forget);
                    self.screen = Screen::Connecting;
                }
            }
            Screen::Searching | Screen::Waiting | Screen::Code(_) | Screen::NoWifi => {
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

    /// Shows a new value at once and asks for it.
    fn write(&mut self, prop: u8, value: Value, now: u64, wishes: &mut Vec<Wish>) {
        let bad = match value {
            Value::Num(number) => !number.is_finite(),
            Value::Colour { hue, saturation } => !(hue.is_finite() && saturation.is_finite()),
            _ => false,
        };
        if bad {
            return;
        }
        let at = self.at;
        let thing = self.card_mut(at);
        let (plugin, id) = (thing.plugin.clone(), thing.id.clone());
        let slot = &mut thing.props[usize::from(prop)];
        let (name, told) = (slot.name.clone(), slot.value.clone());
        slot.value = value.clone();
        let act = Act {
            plugin: plugin.to_string(),
            thing: id.to_string(),
            action: Do::Write {
                property: name.to_string(),
                value: value_json(&value),
            },
        };
        let held = self.holds.iter_mut().find(|h| h.is_of(&plugin, &id, &name));
        if let Some(hold) = held {
            hold.until = None;
        } else {
            self.holds.push(Hold {
                plugin,
                thing: id,
                prop: name,
                told,
                heard: false,
                until: None,
            });
        }
        self.ask(act, now, wishes);
    }

    fn ask(&mut self, act: Act, now: u64, wishes: &mut Vec<Wish>) {
        let (plugin, thing) = (act.plugin.clone(), act.thing.clone());
        let what = match &act.action {
            Do::Write { property, .. } => property.clone(),
            Do::Call { action, .. } => action.clone(),
        };
        if !self.outbox.ask(act) {
            self.refuse(&plugin, &thing, &what, now);
        }
        self.send(now, wishes);
    }

    fn call(&mut self, action: u8, input: Json, now: u64, wishes: &mut Vec<Wish>) {
        let thing = self.card(self.at);
        let act = Act {
            plugin: thing.plugin.to_string(),
            thing: thing.id.to_string(),
            action: Do::Call {
                action: thing.action(action).name.to_string(),
                input,
            },
        };
        self.ask(act, now, wishes);
    }

    fn range_of(&self, prop: u8) -> Range {
        match &self.card(self.at).prop(prop).shape {
            Shape::Number(range) if range.is_set() => *range,
            _ => Range::NONE,
        }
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
                let range = self.range_of(level);
                let (low, high) = (f64::from(range.min), f64::from(range.max));
                let step = look::step_of(range, &thing.prop(level).unit);
                let from = self.current(level).unwrap_or(low);
                let Some(value) = settle(snap(from, step, direction), low, high, range.whole)
                else {
                    return;
                };
                self.switch_on(on, now, wishes);
                self.write(level, Value::Num(value), now, wishes);
            }
            Facet::Number { prop } => {
                let range = self.range_of(prop);
                let (low, high) = (f64::from(range.min), f64::from(range.max));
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
                        whole: range.whole,
                    },
                    &unit,
                );
                let raw = look::from_degrees(snap(shown, step, direction), &unit, f);
                let Some(value) = settle(raw, low, high, range.whole) else {
                    return;
                };
                self.write(prop, Value::Num(value), now, wishes);
            }
            Facet::Warmth { prop, on } => {
                let range = self.range_of(prop);
                let (low, high) = (f64::from(range.min), f64::from(range.max));
                let step = ((high - low) / 15.0).round().max(1.0);
                let from = self.current(prop).unwrap_or(2900.0);
                let Some(value) = settle(from + direction * step, low, high, range.whole) else {
                    return;
                };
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
                        self.call(action, Json::Null, now, wishes);
                        done(self);
                    }
                }
            }
            Facet::Do { action } => {
                self.call(action, Json::Null, now, wishes);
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
                    self.call(action, input, now, wishes);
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
                    self.outbox.clear();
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
            Screen::Connecting => pen.say(Icon::Router, words.t("Connecting"), "", Colour::SOFT),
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
            Screen::Searching => pen.say(
                Icon::Router,
                words.t("Looking for Open Home"),
                "",
                Colour::SOFT,
            ),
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
            Screen::Address { text } => {
                pen.typing(words.t("Address of Open Home"), Colour::SOFT, text)
            }
            Screen::Stranger => pen.say(
                Icon::Off,
                words.t("Not your home"),
                words.t("Esc to forget it"),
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
