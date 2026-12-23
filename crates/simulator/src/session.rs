//! The face with the client of Open Home behind it, on the threads of a computer. The window drives
//! it with the keyboard, and a test drives it without a window.

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use open_cardputer_face::{Canvas, Face, Key, News, Settings, Wish};
use open_cardputer_home::{Config, Home, Running};
use open_cardputer_host::{FileStore, ports};

/// A face and its client.
pub struct Session {
    pub face: Face,
    home: Home,
    running: Option<Running>,
    start: Instant,
    wishes: Vec<Wish>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Session")
    }
}

/// Where the keys of the device are kept when no place is named: outside of any repository.
pub fn keys_path() -> io::Result<PathBuf> {
    FileStore::default_path().ok_or_else(|| io::Error::other("no home folder for the keys"))
}

impl Session {
    /// Starts the client with the keys in `keys`. The Wi-Fi of a computer is always up.
    pub fn new(keys: PathBuf) -> io::Result<Self> {
        Self::with(ports(Arc::new(FileStore::new(keys))), Config::default())
    }

    /// Starts the client on given ports.
    pub fn with(ports: open_cardputer_home::ports::Ports, config: Config) -> io::Result<Self> {
        let settings = Settings::default();
        let (mut home, workers) = Home::new(ports, config, settings);
        let running = workers.spawn()?;
        home.online(Ipv4Addr::LOCALHOST);
        Ok(Self {
            face: Face::new(settings),
            home,
            running: Some(running),
            start: Instant::now(),
            wishes: Vec::new(),
        })
    }

    /// Whether a home was paired in an earlier start.
    pub fn paired(&self) -> bool {
        self.home.paired()
    }

    pub fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn pass(&mut self, wishes: Vec<Wish>) {
        for wish in wishes {
            if let Some(rest) = self.home.wish(wish) {
                self.wishes.push(rest);
            }
        }
    }

    /// Asks to pair with the portal at `address`.
    pub fn pair_with(&mut self, address: &str) {
        self.pass(vec![Wish::Pair {
            home: address.to_owned(),
        }]);
    }

    pub fn press(&mut self, key: Key) {
        self.home.warm(self.now());
        let wishes = self.face.press(key, self.now());
        self.pass(wishes);
    }

    pub fn hear(&mut self, news: News) {
        let wishes = self.face.hear(news, self.now());
        self.pass(wishes);
    }

    /// Takes the news of the client and moves the time of the face.
    pub fn step(&mut self) {
        let now = self.now();
        let wishes = self.home.poll(&mut self.face, now);
        self.wishes.extend(wishes);
        let wishes = self.face.tick(now);
        self.pass(wishes);
    }

    /// The wishes that only a platform can do, such as the brightness, taken once.
    pub fn platform(&mut self) -> Vec<Wish> {
        std::mem::take(&mut self.wishes)
    }

    /// Draws the face if it changed. It returns whether it did.
    pub fn draw(&mut self, canvas: &mut Canvas) -> bool {
        if self.face.changed() {
            self.face.draw(canvas);
            true
        } else {
            false
        }
    }

    /// Stops the client and waits for its threads.
    pub fn close(mut self) {
        let running = self.running.take();
        drop(self);
        if let Some(running) = running {
            running.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_cardputer_home::ports::Ports;
    use open_cardputer_host::{MemoryStore, Os, Rustls, System};

    fn quiet_ports() -> Ports {
        Ports {
            dial: Arc::new(Rustls::new()),
            store: Arc::new(MemoryStore::new()),
            random: Arc::new(Os),
            clock: Arc::new(System::new()),
        }
    }

    #[test]
    fn a_session_without_a_home_asks_the_person_and_forgets_on_close() {
        let mut session = Session::with(
            quiet_ports(),
            Config {
                search_stack: 512 * 1024,
                requests_stack: 512 * 1024,
                stream_stack: 512 * 1024,
                ..Config::default()
            },
        )
        .expect("threads");
        assert!(!session.paired());
        session.pair_with("127.0.0.1:1");
        let until = Instant::now() + std::time::Duration::from_secs(20);
        while session.face.screen() != "no-home" && Instant::now() < until {
            session.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(session.face.screen(), "no-home");
        session.press(Key::Ok);
        assert_eq!(session.face.screen(), "address");
        session.hear(News::Waiting);
        let mut canvas = Canvas::new();
        assert!(session.draw(&mut canvas));
        assert!(!session.draw(&mut canvas));
        assert!(session.platform().is_empty());
        session.close();
    }

    #[test]
    fn the_keys_are_kept_outside_the_repository() {
        let path = keys_path().expect("a path");
        assert!(!path.starts_with(env!("CARGO_MANIFEST_DIR")));
    }
}
