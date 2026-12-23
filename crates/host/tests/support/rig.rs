//! A face with a client on the thread of the test, the way the firmware runs them.

use std::collections::HashMap;
use std::io;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use open_cardputer_face::{Canvas, Face, Key, News, Settings, Wish};
use open_cardputer_home::ports::{Connection, Dial, Ports, Store, Within};
use open_cardputer_home::{Config, Home, Running};
use open_cardputer_host::{MemoryStore, Os, Rustls, Scaled};

/// Dials like rustls, but a name can be mapped to another address, a handshake there can be said to
/// take long, an address without a host can take a while to say so, and every ask is written down.
#[derive(Debug)]
pub struct Remap {
    inner: Rustls,
    pub map: Mutex<HashMap<String, (String, u16)>>,
    pub asked: Mutex<Vec<(String, u16)>>,
    pub direct: bool,
    pub handshake: Mutex<Duration>,
    pub nobody: Mutex<Duration>,
}

impl Remap {
    pub fn new(direct: bool) -> Self {
        Self {
            inner: Rustls::new(),
            map: Mutex::new(HashMap::new()),
            asked: Mutex::new(Vec::new()),
            direct,
            handshake: Mutex::new(Duration::ZERO),
            nobody: Mutex::new(Duration::ZERO),
        }
    }

    pub fn put(&self, host: &str, to: std::net::SocketAddr) {
        self.map
            .lock()
            .expect("map")
            .insert(host.to_owned(), (to.ip().to_string(), to.port()));
    }

    pub fn asked(&self) -> Vec<(String, u16)> {
        self.asked.lock().expect("asked").clone()
    }
}

impl Dial for Remap {
    fn connect(&self, host: &str, port: u16, within: Within) -> io::Result<Box<dyn Connection>> {
        self.asked
            .lock()
            .expect("asked")
            .push((host.to_owned(), port));
        let handshake = *self.handshake.lock().expect("handshake");
        let mapped = self.map.lock().expect("map").get(host).cloned();
        match mapped {
            Some(_) if handshake > within.all => Err(io::ErrorKind::TimedOut.into()),
            Some((real, port)) => self.inner.connect(&real, port, within),
            None if self.direct => self.inner.connect(host, port, within),
            None => {
                let wait = *self.nobody.lock().expect("nobody");
                std::thread::sleep(wait);
                Err(io::ErrorKind::ConnectionRefused.into())
            }
        }
    }
}

/// A face, a client, and the ports under them.
pub struct Rig {
    pub face: Face,
    pub home: Home,
    pub store: Arc<MemoryStore>,
    pub remap: Option<Arc<Remap>>,
    pub clock: Arc<Scaled>,
    pub running: Option<Running>,
    pub wishes: Vec<Wish>,
    start: Instant,
}

pub const SPEED: u64 = 10;

/// Stacks that a debug build of a test is happy with. The stacks of the device are in
/// `Config::default()`, and `memory.rs` runs with them in a release build.
pub fn roomy() -> Config {
    Config {
        search_stack: 512 * 1024,
        requests_stack: 512 * 1024,
        stream_stack: 512 * 1024,
        ..Config::default()
    }
}

impl Rig {
    pub fn new() -> Self {
        Self::with(
            Arc::new(MemoryStore::new()),
            Arc::new(Remap::new(true)),
            SPEED,
            roomy(),
        )
    }

    pub fn new_with(store: Arc<MemoryStore>) -> Self {
        Self::with(store, Arc::new(Remap::new(true)), SPEED, roomy())
    }

    pub fn with(store: Arc<MemoryStore>, dial: Arc<Remap>, speed: u64, config: Config) -> Self {
        Self::with_dial(
            store,
            Arc::clone(&dial) as Arc<dyn Dial>,
            Some(dial),
            speed,
            config,
        )
    }

    pub fn with_dial(
        store: Arc<MemoryStore>,
        dial: Arc<dyn Dial>,
        remap: Option<Arc<Remap>>,
        speed: u64,
        config: Config,
    ) -> Self {
        let clock = Arc::new(Scaled::new(speed));
        let ports = Ports {
            dial,
            store: Arc::clone(&store) as Arc<dyn Store>,
            random: Arc::new(Os),
            clock: Arc::clone(&clock) as Arc<dyn open_cardputer_home::ports::Clock>,
        };
        let settings = Settings::default();
        let (home, workers) = Home::new(ports, config, settings);
        let running = workers.spawn().expect("threads");
        Self {
            face: Face::new(settings),
            home,
            store,
            remap,
            clock,
            running: Some(running),
            wishes: Vec::new(),
            start: Instant::now(),
        }
    }

    pub fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// Hands the wishes of the face to the client, and keeps the ones for the platform.
    pub fn pass(&mut self, wishes: Vec<Wish>) {
        for wish in wishes {
            if let Some(rest) = self.home.wish(wish) {
                self.wishes.push(rest);
            }
        }
    }

    pub fn pump(&mut self) {
        let now = self.now();
        let wishes = self.home.poll(&mut self.face, now);
        self.wishes.extend(wishes);
        let wishes = self.face.tick(now);
        self.pass(wishes);
    }

    pub fn press(&mut self, key: Key) {
        let now = self.now();
        self.home.warm(now);
        let wishes = self.face.press(key, now);
        self.pass(wishes);
    }

    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(Key::Char(c));
        }
    }

    pub fn hear(&mut self, news: News) {
        let now = self.now();
        let wishes = self.face.hear(news, now);
        self.pass(wishes);
    }

    pub fn screen(&self) -> &'static str {
        self.face.screen()
    }

    /// Pumps until the condition holds, or fails after `seconds` of real time.
    pub fn until(&mut self, what: &str, seconds: u64, done: impl Fn(&Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            self.pump();
            if done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        panic!(
            "it did not happen in {seconds} s: {what}; the screen is {}",
            self.screen()
        );
    }

    pub fn for_a_while(&mut self, milliseconds: u64) {
        let end = Instant::now() + Duration::from_millis(milliseconds);
        while Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    pub fn online(&mut self) {
        self.home.online(Ipv4Addr::new(127, 0, 0, 1));
    }

    pub fn online_as(&mut self, own: Ipv4Addr) {
        self.home.online(own);
    }

    pub fn picture(&mut self) -> Vec<[u8; 3]> {
        let mut canvas = Canvas::new();
        self.face.draw(&mut canvas);
        (0..open_cardputer_face::HEIGHT)
            .flat_map(|y| (0..open_cardputer_face::WIDTH).map(move |x| (x, y)))
            .map(|(x, y)| canvas.rgb(x, y))
            .collect()
    }

    /// Stops the client and waits for its threads.
    pub fn stop(self) -> Arc<MemoryStore> {
        let Self {
            home,
            running,
            store,
            ..
        } = self;
        drop(home);
        if let Some(running) = running {
            running.join();
        }
        store
    }
}

/// What a face with this code on its screen looks like.
pub fn picture_of_code(code: &str) -> Vec<[u8; 3]> {
    let mut face = Face::new(Settings::default());
    face.hear(News::Code(code.to_owned()), 0);
    let mut canvas = Canvas::new();
    face.draw(&mut canvas);
    (0..open_cardputer_face::HEIGHT)
        .flat_map(|y| (0..open_cardputer_face::WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| canvas.rgb(x, y))
        .collect()
}

/// The event that carries all things, as the portal writes it.
pub fn things_event(things: &[String]) -> Vec<u8> {
    format!("event: things\ndata: [{}]\n\n", things.join(",")).into_bytes()
}

/// Keeps a device key, the home and its address, as if pairing had been done, and adds the device
/// to the portal.
pub fn prefill(store: &MemoryStore, home_key: &str, address: &str, portal: &super::portal::Portal) {
    use open_cardputer_home::crypto::{DeviceKey, unhex};
    use open_cardputer_home::ports::Slot;
    let key = DeviceKey::from_bytes(&[0x11; 32]).expect("a key");
    store.write(Slot::Key, &key.secret()).expect("write");
    store
        .write(Slot::Home, &unhex(home_key, 33).expect("hex"))
        .expect("write");
    store
        .write(Slot::Address, address.as_bytes())
        .expect("write");
    portal.state().approve_key(&key.public());
}

/// Pairs a rig with a portal the way a person does: types the address, opens the window, types the code.
pub fn pair(rig: &mut Rig, portal: &super::portal::Portal) {
    rig.online();
    rig.until("no home found", 10, |rig| rig.screen() == "no-home");
    rig.press(Key::Ok);
    rig.type_text(&portal.url());
    rig.press(Key::Ok);
    portal.open_window();
    rig.until("the code", 10, |rig| rig.screen() == "code");
    let code = portal.waiting_code().expect("waiting");
    assert!(portal.approve(&code));
    rig.until("the home", 10, |rig| rig.screen() == "home");
}

/// As [`prefill`], for a state without a listening portal.
pub fn prefill_keys(
    store: &MemoryStore,
    home_key: &str,
    address: &str,
    state: &std::sync::Mutex<super::portal::State>,
) {
    use open_cardputer_home::crypto::{DeviceKey, unhex};
    use open_cardputer_home::ports::Slot;
    let key = DeviceKey::from_bytes(&[0x11; 32]).expect("a key");
    store.write(Slot::Key, &key.secret()).expect("write");
    store
        .write(Slot::Home, &unhex(home_key, 33).expect("hex"))
        .expect("write");
    store
        .write(Slot::Address, address.as_bytes())
        .expect("write");
    state.lock().expect("state").approve_key(&key.public());
}
