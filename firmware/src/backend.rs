//! What stands behind the face on the screen thread: the client of Open Home, or with the feature
//! `demo` a made-up portal. Both take the wishes of the face first and give back what only the
//! platform can do, and both are told about the Wi-Fi in the same words.

use std::net::Ipv4Addr;

use open_cardputer_face::{Face, Wish};

#[cfg(not(feature = "demo"))]
mod behind {
    use super::*;
    use open_cardputer_face::News;
    use open_cardputer_home::Home;

    /// The client of Open Home. Its two threads run apart from the screen.
    pub struct Backend {
        home: Home,
    }

    impl Backend {
        pub fn new(home: Home) -> Self {
            Self { home }
        }

        pub fn wish(&mut self, wish: Wish, _now: u64) -> Option<Wish> {
            self.home.wish(wish)
        }

        pub fn poll(&mut self, face: &mut Face, now: u64) -> Vec<Wish> {
            self.home.poll(face, now)
        }

        pub fn joined(&mut self, _ssid: String, face: &mut Face, now: u64) -> Vec<Wish> {
            face.hear(News::Online, now)
        }

        pub fn online(&mut self, address: Ipv4Addr, _now: u64) {
            self.home.online(address);
        }

        pub fn offline(&mut self) {
            self.home.offline();
        }

        /// A key was pressed, so something may be asked soon.
        pub fn warm(&mut self, now: u64) {
            self.home.warm(now);
        }
    }
}

#[cfg(feature = "demo")]
mod behind {
    use super::*;
    use crate::portal::Portal;
    use open_cardputer_face::News;

    /// The made-up portal of the simulator.
    pub struct Backend {
        portal: Portal,
    }

    impl Backend {
        pub fn new(now: u64) -> Self {
            let mut portal = Portal::new(now);
            portal.due(u64::MAX);
            Self { portal }
        }

        pub fn wish(&mut self, wish: Wish, now: u64) -> Option<Wish> {
            match wish {
                kept @ (Wish::Scan | Wish::Join { .. } | Wish::Brightness(_)) => Some(kept),
                other => {
                    self.portal.wish(other, now);
                    None
                }
            }
        }

        pub fn poll(&mut self, face: &mut Face, now: u64) -> Vec<Wish> {
            let mut rest = Vec::new();
            for news in self.portal.due(now) {
                if matches!(news, News::Joining(_)) {
                    continue;
                }
                for wish in face.hear(news, now) {
                    rest.extend(self.wish(wish, now));
                }
            }
            rest
        }

        pub fn joined(&mut self, _ssid: String, _face: &mut Face, now: u64) -> Vec<Wish> {
            self.portal.wish(
                Wish::Join {
                    ssid: String::new(),
                    password: String::new(),
                },
                now,
            );
            Vec::new()
        }

        pub fn online(&mut self, _address: Ipv4Addr, _now: u64) {}

        pub fn offline(&mut self) {}

        pub fn warm(&mut self, _now: u64) {}
    }
}

pub use behind::Backend;
