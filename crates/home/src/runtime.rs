//! The two sides of the client: [`Home`] on the thread of the face, and [`Workers`] for the network.

use std::collections::HashSet;
use std::io;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};

use open_cardputer_face::{Act, Face, Home as Found, Language, News, Settings, Thing, Told, Wish};

use crate::link::Env;
use crate::ports::Ports;
use crate::requests::Requests;
use crate::stream::{Ended, Stream};

/// How the client is set up. The defaults fit the Cardputer.
#[derive(Debug, Clone)]
pub struct Config {
    /// How people know the device: 1 to 40 characters.
    pub name: String,
    /// The port of the portal.
    pub port: u16,
    /// How many addresses are asked at the same time while a home is searched. Each one may hold a
    /// TLS handshake, so on the device keep it small.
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
            parallel: 4,
            search_stack: 12 * 1024,
            requests_stack: 16 * 1024,
            stream_stack: 12 * 1024,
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
    Forget,
    Words {
        language: String,
        wanted: Vec<(String, String)>,
    },
}

/// What the workers tell the face side. All of it is owned and `Send`.
#[derive(Debug)]
pub(crate) enum Heard {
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
    Refused {
        plugin: String,
        thing: String,
        what: String,
    },
    Words(Vec<(String, String)>),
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
    commands: Sender<Inbox>,
    heard: Receiver<Heard>,
    stop: Arc<AtomicBool>,
    epoch: Arc<AtomicU64>,
    paired: bool,
    settings: Settings,
    building: Option<Vec<Thing>>,
    asked: HashSet<(String, String)>,
    looked: Option<(String, String)>,
    ask_again: bool,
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

const BACKLOG: usize = 8;

impl Home {
    /// Makes the two sides. Nothing goes on the network until [`Home::online`].
    pub fn new(ports: Ports, config: Config, settings: Settings) -> (Self, Workers) {
        let (commands, inbox) = mpsc::channel();
        let (told, heard) = mpsc::sync_channel(BACKLOG);
        let (follow, followed) = mpsc::channel();
        let paired = crate::requests::kept(&ports);
        let stop = Arc::new(AtomicBool::new(false));
        let epoch = Arc::new(AtomicU64::new(0));
        let env = Env {
            ports,
            config: config.clone(),
            stop: Arc::clone(&stop),
            epoch: Arc::clone(&epoch),
            trust: Arc::new(Mutex::new(Vec::new())),
        };
        let requests = Requests::new(env.clone(), inbox, told.clone(), follow);
        let stream = Stream::new(env, followed, commands.clone(), told);
        let home = Self {
            commands,
            heard,
            stop,
            epoch,
            paired,
            settings,
            building: None,
            asked: HashSet::new(),
            looked: None,
            ask_again: false,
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
        let _ = self.commands.send(Inbox::Face(Command::Online(own)));
    }

    /// The Wi-Fi is gone. The connections close, and the client waits for [`Home::online`].
    pub fn offline(&mut self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let _ = self.commands.send(Inbox::Face(Command::Offline));
    }

    /// Takes the wishes of the face that are for the home: pairing, acts and forgetting. Any other
    /// wish comes back for the platform to do.
    pub fn wish(&mut self, wish: Wish) -> Option<Wish> {
        let send = |commands: &Sender<Inbox>, command| {
            let _ = commands.send(Inbox::Face(command));
        };
        match wish {
            Wish::Pair { home } => {
                self.epoch.fetch_add(1, Ordering::SeqCst);
                send(&self.commands, Command::Pair(home));
            }
            Wish::Act(act) => send(&self.commands, Command::Act(act)),
            Wish::Forget => {
                self.epoch.fetch_add(1, Ordering::SeqCst);
                self.asked.clear();
                send(&self.commands, Command::Forget);
            }
            Wish::Scan => {
                self.epoch.fetch_add(1, Ordering::SeqCst);
                send(&self.commands, Command::Cancel);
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
            Heard::Code(code) => News::Code(code),
            Heard::Paired => News::Paired,
            Heard::Settings {
                language,
                fahrenheit,
            } => {
                if let Some(tag) = language {
                    self.settings.language = Language::from_tag(&tag);
                }
                if let Some(fahrenheit) = fahrenheit {
                    self.settings.fahrenheit = fahrenheit;
                }
                self.ask_again = true;
                News::Settings(self.settings)
            }
            Heard::Begin => {
                self.building = Some(Vec::new());
                return Vec::new();
            }
            Heard::Item(told) => {
                if let (Some(list), Ok(thing)) = (&mut self.building, face.build(told)) {
                    list.push(thing);
                }
                return Vec::new();
            }
            Heard::End => match self.building.take() {
                Some(list) => {
                    self.ask_again = true;
                    News::Things(list)
                }
                None => return Vec::new(),
            },
            Heard::Abort => {
                self.building = None;
                return Vec::new();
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
            Heard::Refused {
                plugin,
                thing,
                what,
            } => News::Refused {
                plugin,
                thing,
                what,
            },
            Heard::Words(list) => {
                self.ask_again = false;
                News::Words(list)
            }
        };
        face.hear(news, now)
    }

    fn translate(&mut self, face: &Face) {
        if self.settings.language == Language::En {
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
            let _ = self
                .commands
                .send(Inbox::Face(Command::Words { language, wanted }));
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
