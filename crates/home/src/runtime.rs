//! The two sides of the client: [`Home`] on the thread of the face, and [`Workers`] for the network.

use std::collections::HashSet;
use std::io;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};

use open_cardputer_face::{Act, Do, Face, Home as Found, Language, News, Settings, Told, Wish};

use crate::link::Env;
use crate::ports::Ports;
use crate::requests::Requests;
use crate::stream::{Ended, Orders, Stream};

/// How the client is set up. The defaults fit the Cardputer.
#[derive(Debug, Clone)]
pub struct Config {
    /// How people know the device: 1 to 40 characters.
    pub name: String,
    /// The port of the portal.
    pub port: u16,
    /// How many addresses are asked at the same time while a home is searched. Each one may hold a
    /// TLS handshake, so on the device it is 2 by default.
    pub parallel: usize,
    /// The stack of a thread of the search, in bytes.
    pub search_stack: usize,
    /// The stack of the thread of requests, in bytes.
    pub requests_stack: usize,
    /// The stack of the thread of the stream, in bytes.
    pub stream_stack: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "Cardputer".to_owned(),
            port: 8443,
            parallel: 2,
            search_stack: 12 * 1024,
            requests_stack: 16 * 1024,
            stream_stack: 16 * 1024,
        }
    }
}

/// What the face side asks of the workers.
#[derive(Debug)]
pub(crate) enum Command {
    Online(Ipv4Addr),
    Offline,
    Pair(String),
    Cancel,
    Act(Act),
    Warm,
    Forget,
    Words {
        language: String,
        wanted: Vec<(String, String)>,
    },
}

/// What the workers tell the face side. All of it is owned and `Send`.
#[derive(Debug)]
pub(crate) enum Heard {
    Searching,
    Homes(Vec<(String, String)>),
    Code(String),
    Paired,
    Settings {
        language: Option<String>,
        fahrenheit: Option<bool>,
    },
    Begin,
    Item(Told),
    End,
    Abort,
    Thing(Told),
    Gone {
        plugin: String,
        thing: String,
    },
    Lost,
    Unpaired,
    Stranger,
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
    Words(Vec<(String, String)>),
    NotAsked(Vec<(String, String)>),
}

/// What the thread of requests waits for: the face side, or the thread of the stream.
#[derive(Debug)]
pub(crate) enum Inbox {
    Face(Command),
    Stream(Ended),
}

/// The side of the face. It lives on the thread of the face, turns wishes into commands, and turns
/// what the workers heard into news.
#[derive(Debug)]
pub struct Home {
    commands: SyncSender<Inbox>,
    heard: Receiver<Heard>,
    stop: Arc<AtomicBool>,
    epoch: Arc<AtomicU32>,
    paired: bool,
    settings: Settings,
    asked: HashSet<(String, String)>,
    looked: Option<(String, String)>,
    ask_again: bool,
    listing: bool,
    owed: Vec<Command>,
    refused: Vec<(String, String, String)>,
    warmed: Option<u64>,
}

/// The threads of the network: the one of requests and the one of the stream. Hand each to a thread
/// of its own, or call [`Workers::spawn`].
#[derive(Debug)]
pub struct Workers {
    pub requests: Requests,
    pub stream: Stream,
    config: Config,
}

/// The threads that [`Workers::spawn`] started.
#[derive(Debug)]
pub struct Running {
    handles: Vec<JoinHandle<()>>,
}

impl Running {
    /// Waits until both threads have ended, which they do when the [`Home`] is dropped.
    pub fn join(self) {
        for handle in self.handles {
            let _ = handle.join();
        }
    }
}

impl Workers {
    /// Starts the two threads with the stacks of the [`Config`].
    pub fn spawn(self) -> io::Result<Running> {
        let Self {
            requests,
            stream,
            config,
        } = self;
        let first = Builder::new()
            .name("home-requests".to_owned())
            .stack_size(config.requests_stack)
            .spawn(move || requests.run())?;
        let second = Builder::new()
            .name("home-stream".to_owned())
            .stack_size(config.stream_stack)
            .spawn(move || stream.run())?;
        Ok(Running {
            handles: vec![first, second],
        })
    }
}

const BACKLOG: usize = 1;
const COMMANDS: usize = 16;
const REFUSED: usize = 64;
const WARM: u64 = 5000;

impl Home {
    /// Makes the two sides. Nothing goes on the network until [`Home::online`].
    pub fn new(ports: Ports, config: Config, settings: Settings) -> (Self, Workers) {
        let (commands, inbox) = mpsc::sync_channel(COMMANDS);
        let (told, heard) = mpsc::sync_channel(BACKLOG);
        let follow = Arc::new(Orders::default());
        let paired = crate::requests::kept(&ports);
        let stop = Arc::new(AtomicBool::new(false));
        let epoch = Arc::new(AtomicU32::new(0));
        let env = Env {
            ports,
            config: config.clone(),
            stop: Arc::clone(&stop),
            epoch: Arc::clone(&epoch),
            trust: Arc::new(Mutex::new(Vec::new())),
        };
        let requests = Requests::new(env.clone(), inbox, told.clone(), follow.clone());
        let stream = Stream::new(env, Arc::clone(&follow), commands.clone(), told);
        let home = Self {
            commands,
            heard,
            stop,
            epoch,
            paired,
            settings,
            asked: HashSet::new(),
            looked: None,
            ask_again: false,
            listing: false,
            owed: Vec::new(),
            refused: Vec::new(),
            warmed: None,
        };
        (
            home,
            Workers {
                requests,
                stream,
                config,
            },
        )
    }

    /// Whether a home was paired in an earlier start. The client then connects to it by itself.
    pub fn paired(&self) -> bool {
        self.paired
    }

    /// The Wi-Fi is up and this is the address of the device. Call it again after each join.
    pub fn online(&mut self, own: Ipv4Addr) {
        self.give(Command::Online(own), true);
    }

    /// The Wi-Fi is gone. The connections close, and the client waits for [`Home::online`].
    pub fn offline(&mut self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.give(Command::Offline, true);
    }

    /// Hands a command to the thread of requests without ever waiting for it. What changes the state
    /// (`must`) is kept when the queue is full and handed over later, so it is never lost: the list of
    /// what is owed holds the last one of each kind, in the order of their last asking, which ends
    /// the same as all of them. An Offline is never put together with an Online after it, because the
    /// stream has ended by then and only the Offline tells the thread of requests. An act or a request
    /// for words is not kept, and the answer is `false`.
    fn give(&mut self, command: Command, must: bool) -> bool {
        self.flush();
        if self.owed.is_empty() {
            match self.commands.try_send(Inbox::Face(command)) {
                Ok(()) => return true,
                Err(TrySendError::Full(Inbox::Face(command))) if must => self.owe(command),
                Err(_) => return false,
            }
        } else if must {
            self.owe(command);
        } else {
            return false;
        }
        true
    }

    fn owe(&mut self, command: Command) {
        let kind = |command: &Command| match command {
            Command::Online(_) => 0,
            Command::Offline => 1,
            Command::Pair(_) => 2,
            Command::Cancel => 3,
            _ => 4,
        };
        let new = kind(&command);
        self.owed.retain(|owed| kind(owed) != new);
        self.owed.push(command);
    }

    fn flush(&mut self) {
        while !self.owed.is_empty() {
            match self.commands.try_send(Inbox::Face(self.owed.remove(0))) {
                Ok(()) => {}
                Err(TrySendError::Full(Inbox::Face(command))) => {
                    self.owed.insert(0, command);
                    return;
                }
                Err(_) => return,
            }
        }
    }

    /// A person has pressed a key, so something may be asked soon. The connection of requests is
    /// opened now, and what is asked does not wait for a handshake. Call it for every key.
    pub fn warm(&mut self, now: u64) {
        if self.warmed.is_none_or(|at| now >= at + WARM) && self.give(Command::Warm, false) {
            self.warmed = Some(now);
        }
    }

    /// Takes the wishes of the face that are for the home: pairing, acts and forgetting. Any other
    /// wish comes back for the platform to do.
    pub fn wish(&mut self, wish: Wish) -> Option<Wish> {
        match wish {
            Wish::Pair { home } => {
                self.epoch.fetch_add(1, Ordering::SeqCst);
                self.give(Command::Pair(home), true);
            }
            Wish::Act(act) => {
                let what = match &act.action {
                    Do::Write { property, .. } => property.clone(),
                    Do::Call { action, .. } => action.clone(),
                };
                let (plugin, thing) = (act.plugin.clone(), act.thing.clone());
                if !self.give(Command::Act(act), false) {
                    let refusal = (plugin, thing, what);
                    if !self.refused.contains(&refusal) && self.refused.len() < REFUSED {
                        self.refused.push(refusal);
                    }
                }
            }
            Wish::Forget => {
                self.epoch.fetch_add(1, Ordering::SeqCst);
                self.asked.clear();
                self.give(Command::Forget, true);
            }
            Wish::Scan => {
                self.epoch.fetch_add(1, Ordering::SeqCst);
                self.give(Command::Cancel, true);
                return Some(Wish::Scan);
            }
            Wish::Brightness(percent) => {
                self.settings.brightness = percent;
                return Some(Wish::Brightness(percent));
            }
            other @ Wish::Join { .. } => return Some(other),
        }
        None
    }

    /// Hands the face what the network brought, and asks for the translations of what it shows.
    /// Call it as often as the face is ticked. It returns the wishes for the platform.
    pub fn poll(&mut self, face: &mut Face, now: u64) -> Vec<Wish> {
        let mut rest = Vec::new();
        self.flush();
        for (plugin, thing, what) in std::mem::take(&mut self.refused) {
            let news = News::Refused {
                plugin,
                thing,
                what,
            };
            for wish in face.hear(news, now) {
                rest.extend(self.wish(wish));
            }
        }
        while let Ok(heard) = self.heard.try_recv() {
            for wish in self.hear(face, heard, now) {
                if let Some(wish) = self.wish(wish) {
                    rest.push(wish);
                }
            }
        }
        self.translate(face);
        rest
    }

    fn hear(&mut self, face: &mut Face, heard: Heard, now: u64) -> Vec<Wish> {
        let news = match heard {
            Heard::Homes(list) => News::Homes(
                list.into_iter()
                    .map(|(id, name)| Found { id, name })
                    .collect(),
            ),
            Heard::Searching => News::Searching,
            Heard::Code(code) => News::Code(code),
            Heard::Paired => News::Paired,
            Heard::Settings {
                language,
                fahrenheit,
            } => {
                if let Some(tag) = language {
                    let language = Language::from_tag(&tag);
                    if language != self.settings.language {
                        self.asked.clear();
                        self.looked = None;
                    }
                    self.settings.language = language;
                }
                if let Some(fahrenheit) = fahrenheit {
                    self.settings.fahrenheit = fahrenheit;
                }
                self.ask_again = true;
                News::Settings(self.settings)
            }
            Heard::Begin => {
                self.listing = true;
                News::ListBegin
            }
            Heard::Item(told) => match face.build(told) {
                Ok(thing) => News::ListItem(thing),
                Err(_) => return Vec::new(),
            },
            Heard::End => {
                self.listing = false;
                self.ask_again = true;
                News::ListEnd
            }
            Heard::Abort => {
                self.listing = false;
                News::ListAbort
            }
            Heard::Thing(told) => match face.build(told) {
                Ok(thing) => {
                    self.ask_again = true;
                    News::Thing(thing)
                }
                Err(_) => return Vec::new(),
            },
            Heard::Gone { plugin, thing } => News::Gone { plugin, thing },
            Heard::Lost => News::Lost,
            Heard::Unpaired => News::Unpaired,
            Heard::Stranger => News::Stranger,
            Heard::Done {
                plugin,
                thing,
                what,
            } => News::Done {
                plugin,
                thing,
                what,
            },
            Heard::Refused {
                plugin,
                thing,
                what,
            } => News::Refused {
                plugin,
                thing,
                what,
            },
            Heard::NotAsked(list) => {
                for pair in &list {
                    self.asked.remove(pair);
                }
                return Vec::new();
            }
            Heard::Words(list) => {
                self.ask_again = false;
                News::Words(list)
            }
        };
        face.hear(news, now)
    }

    fn translate(&mut self, face: &Face) {
        if self.settings.language == Language::En || self.listing {
            return;
        }
        let now = face
            .current()
            .map(|thing| (thing.plugin.to_string(), thing.id.to_string()));
        let moved = now != self.looked;
        if !moved && !self.ask_again {
            return;
        }
        self.looked = now;
        self.ask_again = false;
        let wanted: Vec<_> = face
            .unheard()
            .into_iter()
            .filter(|pair| self.asked.len() < crate::words::MOST && self.asked.insert(pair.clone()))
            .collect();
        if !wanted.is_empty() {
            let language = self.settings.language.tag().to_owned();
            let retry = wanted.clone();
            if !self.give(Command::Words { language, wanted }, false) {
                for pair in &retry {
                    self.asked.remove(pair);
                }
                self.ask_again = true;
            }
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
