//! The thread of requests: it finds the portal, pairs, gets in, renews the session, and does what the
//! face wishes. It has one of the two connections of the client, and the stream has the other.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

use open_cardputer_face::{Act, Do};

use crate::crypto::{self, DeviceKey, HomeKey, hex};
use crate::find;
use crate::link::{Admitted, Env, Link, Nonce, Target, Trouble};
use crate::ports::{Ports, Slot};
use crate::runtime::{Command, Heard, Inbox};
use crate::stream::{Ended, Follow, Orders, Why, push};
use crate::words;

const READS: usize = 4;
const READ_AGAIN: Duration = Duration::from_millis(50);
const PAUSE: u64 = 2000;
const IDLE: u64 = 20_000;
const LIVED: u64 = 30_000;
const SEARCH_AGAIN: u64 = 10_000;
const FIRST: u64 = 1000;
const LONGEST: u64 = 30_000;
const WINDOW: u64 = 330_000;
const RELOCATE_AFTER: u32 = 3;

struct Kept {
    key: DeviceKey,
    home: HomeKey,
    target: Target,
}

/// What a slot holds. A read that fails is tried again, because a store that is busy for a moment must
/// not look like a device that was never paired.
fn read(ports: &Ports, slot: Slot) -> Option<Vec<u8>> {
    for _ in 1..READS {
        if let Ok(kept) = ports.store.read(slot) {
            return kept;
        }
        std::thread::sleep(READ_AGAIN);
    }
    ports.store.read(slot).ok().flatten()
}

fn load(ports: &Ports) -> Option<Kept> {
    let key = DeviceKey::from_bytes(&read(ports, Slot::Key)?)?;
    let home = HomeKey::parse(&hex(&read(ports, Slot::Home)?))?;
    let address = String::from_utf8(read(ports, Slot::Address)?).ok()?;
    Some(Kept {
        key,
        home,
        target: Target::parse(&address, 8443)?,
    })
}

/// Whether a home was paired and kept.
pub(crate) fn kept(ports: &Ports) -> bool {
    load(ports).is_some()
}

struct Backoff {
    next: u64,
}

impl Backoff {
    fn step(&mut self) -> u64 {
        let wait = self.next;
        self.next = (self.next * 2).min(LONGEST);
        wait
    }

    fn reset(&mut self) {
        self.next = FIRST;
    }
}

struct Session {
    token: String,
}

struct Pairing {
    target: Target,
    link: Option<Link>,
    home: Option<HomeKey>,
    pass: Option<String>,
    since: u64,
    failures: u32,
}

enum Mode {
    Idle,
    Finding,
    Pairing(Box<Pairing>),
    Connecting,
    Connected,
}

/// The thread of requests. Run it on a thread of its own with [`Requests::run`].
pub struct Requests {
    env: Env,
    inbox: Receiver<Inbox>,
    told: SyncSender<Heard>,
    follow: Arc<Orders>,
    key: Option<DeviceKey>,
    kept: Option<(HomeKey, Target)>,
    online: Option<Ipv4Addr>,
    mode: Mode,
    due: Option<u64>,
    link: Option<Link>,
    session: Option<Session>,
    backoff: Backoff,
    failures: u32,
    lost: bool,
    strange: bool,
    unsaved: bool,
    used: u64,
    followed: u64,
    shown: Option<Vec<(String, String)>>,
    thorough: bool,
}

impl std::fmt::Debug for Requests {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Requests")
    }
}

impl Requests {
    pub(crate) fn new(
        env: Env,
        inbox: Receiver<Inbox>,
        told: SyncSender<Heard>,
        follow: Arc<Orders>,
    ) -> Self {
        Self {
            env,
            inbox,
            told,
            follow,
            key: None,
            kept: None,
            online: None,
            mode: Mode::Idle,
            due: None,
            link: None,
            session: None,
            backoff: Backoff { next: FIRST },
            failures: 0,
            lost: false,
            strange: false,
            unsaved: false,
            used: 0,
            followed: 0,
            shown: None,
            thorough: false,
        }
    }

    fn now(&self) -> u64 {
        self.env.ports.clock.now()
    }

    fn stopped(&self) -> bool {
        self.env.stop.load(Ordering::Relaxed)
    }

    fn tell(&self, heard: Heard) {
        let _ = push(&self.told, heard, &self.env.stop);
    }

    fn later(&mut self, milliseconds: u64) {
        self.due = Some(self.now() + milliseconds);
    }

    /// Does the work of the client until the [`crate::Home`] is dropped.
    pub fn run(mut self) {
        if let Some(kept) = load(&self.env.ports) {
            self.key = Some(kept.key);
            self.kept = Some((kept.home, kept.target));
        } else if let Some(bytes) = read(&self.env.ports, Slot::Key) {
            self.key = DeviceKey::from_bytes(&bytes);
        }
        loop {
            if self.stopped() {
                return;
            }
            let wait = self
                .due
                .map_or(500, |at| at.saturating_sub(self.now()).min(500));
            let real = (wait / self.env.ports.clock.speed()).max(1);
            match self.inbox.recv_timeout(Duration::from_millis(real)) {
                Ok(message) => self.on(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.due.is_some_and(|at| self.now() >= at) {
                self.due = None;
                self.tick();
            }
            self.rest();
        }
    }

    /// Lets the connection of requests go when nobody has touched the device for a while, so its TLS is free
    /// at rest. The next request opens a new one, and that one is checked like every new one.
    fn rest(&mut self) {
        if self.link.is_some()
            && matches!(self.mode, Mode::Connected)
            && self.now().saturating_sub(self.used) >= IDLE
        {
            self.link = None;
        }
    }

    fn on(&mut self, message: Inbox) {
        match message {
            Inbox::Face(command) => self.command(command),
            Inbox::Stream(ended) => self.ended(ended),
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Online(own) => {
                self.online = Some(own);
                if matches!(self.mode, Mode::Idle) {
                    self.shown = None;
                    self.begin();
                }
            }
            Command::Offline => {
                self.online = None;
                self.close();
                self.mode = Mode::Idle;
            }
            Command::Pair(home) => {
                if matches!(self.mode, Mode::Finding | Mode::Idle | Mode::Pairing(_))
                    && let Some(target) = Target::parse(&home, self.env.config.port)
                {
                    self.pair_with(target);
                }
            }
            Command::Cancel => {
                if matches!(self.mode, Mode::Finding | Mode::Pairing(_)) {
                    self.thorough |= matches!(self.mode, Mode::Pairing(_));
                    self.close();
                    self.mode = Mode::Idle;
                }
            }
            Command::Act(act) => self.act(&act),
            Command::Warm => self.warm(),
            Command::Forget => self.forget(),
            Command::Words { language, wanted } => self.words(&language, &wanted),
        }
    }

    /// Starts to pair with the portal at `target`. A device without a home gets a new key for it.
    fn pair_with(&mut self, target: Target) {
        self.link = None;
        if self.kept.is_none() {
            self.key = None;
            let _ = self.env.ports.store.erase(Slot::Key);
        }
        self.mode = Mode::Pairing(Box::new(Pairing {
            target,
            link: None,
            home: None,
            pass: None,
            since: self.now(),
            failures: 0,
        }));
        self.later(0);
    }

    fn close(&mut self) {
        self.env.bump();
        self.env.forget_trust();
        self.link = None;
        self.session = None;
        self.due = None;
    }

    fn begin(&mut self) {
        if self.online.is_none() {
            self.mode = Mode::Idle;
            return;
        }
        self.mode = if self.kept.is_some() {
            Mode::Connecting
        } else {
            Mode::Finding
        };
        self.later(0);
    }

    fn tick(&mut self) {
        match self.mode {
            Mode::Finding => self.search(),
            Mode::Pairing(_) => self.pair(),
            Mode::Connecting => self.connect(),
            Mode::Connected => self.renew(),
            Mode::Idle => {}
        }
    }

    /// Looks for a portal and takes the first one that answers. After a person left the pairing with
    /// that one, or when it failed, the whole network is asked, so that they can choose another.
    fn search(&mut self) {
        let Some(own) = self.online else {
            self.mode = Mode::Idle;
            return;
        };
        let epoch = self.env.epoch();
        let env = self.env.clone();
        let cancelled = move || env.epoch() != epoch || env.stop.load(Ordering::Relaxed);
        if self.shown.is_none() {
            self.tell(Heard::Searching);
        }
        let enough = |_: &find::Found| !self.thorough;
        let found = find::search(&self.env, own, self.env.config.port, &enough, &cancelled);
        if cancelled() || !matches!(self.mode, Mode::Finding) {
            return;
        }
        let homes: Vec<(String, String)> = found
            .iter()
            .map(|one| (one.target.id(), one.target.host.clone()))
            .collect();
        if self.shown.as_ref() != Some(&homes) {
            self.shown = Some(homes.clone());
            self.tell(Heard::Homes(homes.clone()));
        }
        if homes.is_empty() {
            self.later(SEARCH_AGAIN);
        }
    }

    fn key(&mut self) -> DeviceKey {
        if self.key.is_none() {
            let key = DeviceKey::make(&*self.env.ports.random);
            let _ = self.env.ports.store.write(Slot::Key, &key.secret());
            self.key = Some(key);
        }
        let secret = self.key.as_ref().map(DeviceKey::secret).unwrap_or_default();
        DeviceKey::from_bytes(&secret).expect("a key that was made is a key")
    }

    fn pair(&mut self) {
        let Mode::Pairing(mut pairing) = std::mem::replace(&mut self.mode, Mode::Idle) else {
            return;
        };
        let outcome = if pairing.home.is_none() {
            self.pair_begin(&mut pairing)
        } else {
            self.pair_poll(&mut pairing)
        };
        match outcome {
            Next::Again(wait) => {
                self.mode = Mode::Pairing(pairing);
                self.later(wait);
            }
            Next::Paired(admitted, home) => {
                self.paired(admitted, &pairing.target, home, pairing.link.take())
            }
            Next::Failed => {
                pairing.failures += 1;
                if pairing.failures >= RELOCATE_AFTER {
                    self.thorough = true;
                    self.shown = None;
                    self.tell(Heard::Homes(Vec::new()));
                    self.env.forget_trust();
                    self.begin();
                } else {
                    pairing.link = None;
                    pairing.home = None;
                    pairing.pass = None;
                    self.mode = Mode::Pairing(pairing);
                    self.later(PAUSE);
                }
            }
            Next::Stopped => {}
        }
    }

    fn pair_begin(&mut self, pairing: &mut Pairing) -> Next {
        if pairing.link.is_none() {
            match self.env.open(&pairing.target) {
                Ok(link) => pairing.link = Some(link),
                Err(_) => return Next::Failed,
            }
        }
        let key = self.key();
        let name = self.env.config.name.clone();
        let Some(link) = pairing.link.as_mut() else {
            return Next::Failed;
        };
        if !link.reusable() {
            pairing.link = None;
            return Next::Again(0);
        }
        let begun = match link.begin(&key, Nonce::draw(&self.env)) {
            Ok(begun) => begun,
            Err(Trouble::Nobody | Trouble::Crowded) => return Next::Again(PAUSE),
            Err(Trouble::Net(crate::http::Fail::Stopped)) => return Next::Stopped,
            Err(_) => return Next::Failed,
        };
        let joined = match link.join(&key, &name, begun) {
            Ok(joined) => joined,
            Err(Trouble::Nobody | Trouble::Crowded | Trouble::TooSlow) => {
                pairing.link = None;
                return Next::Again(PAUSE);
            }
            Err(Trouble::Net(crate::http::Fail::Stopped)) => return Next::Stopped,
            Err(_) => return Next::Failed,
        };
        self.tell(Heard::Code(joined.code));
        pairing.home = Some(joined.home);
        pairing.pass = None;
        pairing.since = self.now();
        Next::Again(PAUSE)
    }

    fn pair_poll(&mut self, pairing: &mut Pairing) -> Next {
        if self.now().saturating_sub(pairing.since) > WINDOW {
            pairing.home = None;
            pairing.pass = None;
            pairing.link = None;
            return Next::Again(0);
        }
        let key = self.key();
        let Some(home) = pairing.home.clone() else {
            return Next::Failed;
        };
        if pairing.link.is_none() {
            match self.env.open(&pairing.target) {
                Ok(link) => pairing.link = Some(link),
                Err(_) => return Next::Again(PAUSE),
            }
        }
        let Some(link) = pairing.link.as_mut() else {
            return Next::Failed;
        };
        if !link.reusable() {
            pairing.link = None;
            pairing.pass = None;
            return Next::Again(0);
        }
        if pairing.pass.is_none() {
            match link.hello(&self.env, Some(&home)) {
                Ok(hello) => pairing.pass = Some(hello.pass),
                Err(Trouble::Net(crate::http::Fail::Stopped)) => return Next::Stopped,
                Err(_) => {
                    pairing.link = None;
                    return Next::Again(PAUSE);
                }
            }
        }
        let Some(pass) = pairing.pass.clone() else {
            return Next::Again(PAUSE);
        };
        match link.session(&self.env, &key, &home, &pass) {
            Ok(admitted) => Next::Paired(admitted, home),
            Err(Trouble::NotPaired) => Next::Again(PAUSE),
            Err(Trouble::TooSlow) => {
                pairing.pass = None;
                Next::Again(0)
            }
            Err(Trouble::Net(crate::http::Fail::Stopped)) => Next::Stopped,
            Err(_) => {
                pairing.link = None;
                pairing.pass = None;
                Next::Again(PAUSE)
            }
        }
    }

    /// Keeps the key, the address and the home, the home last: a pairing is there only when all of
    /// it is. Each write is tried three times, and what still fails is tried again with the next
    /// session, so a store that is full for a while does not lose the pairing at the next start.
    fn save(&mut self) {
        if !self.unsaved {
            return;
        }
        let Some((home, target)) = self.kept.clone() else {
            return;
        };
        let secret = self.key.as_ref().map(DeviceKey::secret);
        let home = crypto::unhex(home.text(), 33).unwrap_or_default();
        let store = &self.env.ports.store;
        let write = |slot, bytes: &[u8]| (0..3).any(|_| store.write(slot, bytes).is_ok());
        let kept = secret.is_none_or(|secret| write(Slot::Key, &secret))
            && write(Slot::Address, target.id().as_bytes())
            && write(Slot::Home, &home);
        self.unsaved = !kept;
    }

    fn paired(&mut self, admitted: Admitted, target: &Target, home: HomeKey, link: Option<Link>) {
        self.kept = Some((home.clone(), target.clone()));
        self.unsaved = true;
        self.save();
        self.link = link;
        self.thorough = false;
        self.backoff.reset();
        self.tell(Heard::Paired);
        self.admitted(admitted);
    }

    fn admitted(&mut self, admitted: Admitted) {
        self.strange = false;
        self.used = self.now();
        self.save();
        let Admitted {
            token,
            seconds,
            language,
            fahrenheit,
        } = admitted;
        self.tell(Heard::Settings {
            language,
            fahrenheit,
        });
        self.session = Some(Session {
            token: token.clone(),
        });
        self.mode = Mode::Connected;
        self.lost = false;
        self.failures = 0;
        let renew = seconds.saturating_mul(900).clamp(1000, 86_400_000);
        self.later(renew);
        if let Some((home, target)) = self.kept.clone() {
            let epoch = self.env.bump();
            self.followed = self.now();
            self.follow.put(Follow {
                target,
                token,
                home,
                epoch,
            });
        }
    }

    fn ensure_link(&mut self) -> Result<(), Trouble> {
        let Some((_, target)) = self.kept.clone() else {
            return Err(Trouble::NotPaired);
        };
        if self.link.as_ref().is_none_or(|link| !link.reusable()) {
            self.link = Some(self.env.open(&target)?);
        }
        self.used = self.now();
        Ok(())
    }

    fn sign_in(&mut self) -> Result<Admitted, Trouble> {
        self.ensure_link()?;
        let Some((home, _)) = self.kept.clone() else {
            return Err(Trouble::NotPaired);
        };
        let key = self.key();
        let link = self
            .link
            .as_mut()
            .ok_or(Trouble::Net(crate::http::Fail::Closed))?;
        let result = link.sign_in(&self.env, &key, &home);
        if result.is_err() && !link.reusable() {
            self.link = None;
        }
        result
    }

    fn connect(&mut self) {
        match self.sign_in() {
            Ok(admitted) => self.admitted(admitted),
            Err(Trouble::Stranger) => self.stranger(),
            Err(Trouble::NotPaired) => self.unpaired(),
            Err(Trouble::Net(crate::http::Fail::Stopped)) => {}
            Err(_) => {
                self.link = None;
                self.failures += 1;
                if !self.lost && !self.strange {
                    self.lost = true;
                    self.tell(Heard::Lost);
                }
                if self.failures >= RELOCATE_AFTER {
                    self.failures = 0;
                    self.relocate();
                }
                let wait = self.backoff.step();
                self.mode = Mode::Connecting;
                self.later(wait);
            }
        }
    }

    fn relocate(&mut self) {
        let (Some(own), Some((home, target))) = (self.online, self.kept.clone()) else {
            return;
        };
        let epoch = self.env.epoch();
        let env = self.env.clone();
        let cancelled = move || env.epoch() != epoch || env.stop.load(Ordering::Relaxed);
        let enough = |one: &find::Found| one.home == home;
        let found = find::search(&self.env, own, target.port, &enough, &cancelled);
        if let Some(moved) = found.into_iter().find(|one| one.home == home)
            && moved.target != target
        {
            let _ = self
                .env
                .ports
                .store
                .write(Slot::Address, moved.target.id().as_bytes());
            self.kept = Some((home, moved.target));
        }
    }

    fn renew(&mut self) {
        match self.sign_in() {
            Ok(admitted) => self.admitted(admitted),
            Err(Trouble::Stranger) => self.stranger(),
            Err(Trouble::NotPaired) => self.unpaired(),
            Err(Trouble::Net(crate::http::Fail::Stopped)) => {}
            Err(_) => {
                self.link = None;
                self.mode = Mode::Connecting;
                self.later(0);
            }
        }
    }

    fn ended(&mut self, ended: Ended) {
        if ended.epoch != self.env.epoch() || !matches!(self.mode, Mode::Connected) {
            return;
        }
        let lived = self.now().saturating_sub(self.followed) >= LIVED;
        if lived {
            self.backoff.reset();
        }
        match ended.why {
            Why::Stranger => self.stranger(),
            Why::Ended | Why::Unauthorized => {
                self.session = None;
                self.mode = Mode::Connecting;
                let wait = if lived { 0 } else { self.backoff.step() };
                self.later(wait);
            }
            Why::Failed => {
                self.session = None;
                self.link = None;
                if !self.lost {
                    self.lost = true;
                    self.tell(Heard::Lost);
                }
                self.mode = Mode::Connecting;
                let wait = self.backoff.step();
                self.later(wait);
            }
        }
    }

    fn stranger(&mut self) {
        self.close();
        if !self.strange {
            self.strange = true;
            self.tell(Heard::Stranger);
        }
        self.failures += 1;
        if self.failures >= RELOCATE_AFTER {
            self.failures = 0;
            self.relocate();
        }
        self.mode = Mode::Connecting;
        let wait = self.backoff.step();
        self.later(wait);
    }

    /// The portal removed this device. The home is forgotten, and the pairing starts again with the
    /// same portal, which waits there until a person adds a device.
    fn unpaired(&mut self) {
        self.close();
        self.strange = false;
        let _ = self.env.ports.store.erase(Slot::Home);
        let _ = self.env.ports.store.erase(Slot::Address);
        let kept = self.kept.take();
        self.shown = None;
        self.tell(Heard::Unpaired);
        match kept {
            Some((_, target)) if self.online.is_some() => self.pair_with(target),
            _ => self.begin(),
        }
    }

    fn forget(&mut self) {
        self.strange = false;
        if self.session.is_some() {
            let _ = self.authed_once("DELETE", "/api/device", None);
        }
        self.close();
        for slot in [Slot::Key, Slot::Home, Slot::Address] {
            let _ = self.env.ports.store.erase(slot);
        }
        self.key = None;
        self.kept = None;
        self.unsaved = false;
        self.shown = None;
        let _ = self.env.ports.store.sweep();
        self.begin();
    }

    fn authed_once(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<(u16, Vec<u8>), Trouble> {
        self.ensure_link().map_err(unsent)?;
        let (home, _) = self.kept.clone().ok_or(Trouble::NotPaired)?;
        let token = self
            .session
            .as_ref()
            .map(|session| session.token.clone())
            .ok_or(Trouble::Unauthorized)?;
        let link = self
            .link
            .as_mut()
            .ok_or(Trouble::Net(crate::http::Fail::Unsent))?;
        let result = link
            .vouch(&self.env, &home)
            .map_err(unsent)
            .and_then(|()| link.with_token(&self.env, method, path, &token, body));
        if result.is_err() || self.link.as_ref().is_some_and(|link| !link.reusable()) {
            self.link = None;
        }
        result
    }

    /// A request with the token. It is sent again after a failure only when `again` says that doing
    /// it twice is harmless, or when the request surely never reached the portal, or after a 401.
    fn authed(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&str>,
        again: bool,
    ) -> Result<(u16, Vec<u8>), Trouble> {
        let mut last = Trouble::Unauthorized;
        for _ in 0..3 {
            match self.authed_once(method, path, body) {
                Err(Trouble::Unauthorized) => match self.sign_in() {
                    Ok(admitted) => self.admitted(admitted),
                    Err(Trouble::Stranger) => {
                        self.stranger();
                        return Err(Trouble::Stranger);
                    }
                    Err(Trouble::NotPaired) => {
                        self.unpaired();
                        return Err(Trouble::NotPaired);
                    }
                    Err(trouble) => last = trouble,
                },
                Err(Trouble::Net(crate::http::Fail::Stopped)) => {
                    return Err(Trouble::Net(crate::http::Fail::Stopped));
                }
                Err(Trouble::Stranger) => {
                    self.stranger();
                    return Err(Trouble::Stranger);
                }
                Err(trouble @ Trouble::Net(crate::http::Fail::Unsent)) => last = trouble,
                Err(trouble @ (Trouble::Net(_) | Trouble::Unchecked)) if again => last = trouble,
                Err(trouble @ Trouble::Unchecked) => last = trouble,
                other => return other,
            }
        }
        Err(last)
    }

    /// Opens the connection of requests before it is needed, and checks it like every new one. A
    /// failure is left to the request that comes after it.
    fn warm(&mut self) {
        if !matches!(self.mode, Mode::Connected) {
            return;
        }
        let Some((home, _)) = self.kept.clone() else {
            return;
        };
        let ready = self.ensure_link().and_then(|()| match self.link.as_mut() {
            Some(link) => link.vouch(&self.env, &home),
            None => Ok(()),
        });
        if ready.is_err() {
            self.link = None;
        }
    }

    fn act(&mut self, act: &Act) {
        let what = match &act.action {
            Do::Write { property, .. } => property.clone(),
            Do::Call { action, .. } => action.clone(),
        };
        let refused = |this: &Self| {
            this.tell(Heard::Refused {
                plugin: act.plugin.clone(),
                thing: act.thing.clone(),
                what: what.clone(),
            });
        };
        let Ok(body) = serde_json::to_string(act) else {
            return refused(self);
        };
        if !matches!(self.mode, Mode::Connected) {
            return refused(self);
        }
        match self.authed("POST", "/api/act", Some(&body), false) {
            Ok((status, _)) if (200..300).contains(&status) => self.tell(Heard::Done {
                plugin: act.plugin.clone(),
                thing: act.thing.clone(),
                what,
            }),
            _ => refused(self),
        }
    }

    fn words(&mut self, language: &str, wanted: &[(String, String)]) {
        if !matches!(self.mode, Mode::Connected) {
            self.tell(Heard::NotAsked(wanted.to_vec()));
            return;
        }
        for body in words::bodies(language, wanted) {
            match self.authed("POST", "/api/words", Some(&body), true) {
                Ok((200, text)) => {
                    let list = words::answers(&text);
                    if !list.is_empty() {
                        self.tell(Heard::Words(list));
                    }
                }
                Ok(_) => {}
                Err(_) => {
                    self.tell(Heard::NotAsked(wanted.to_vec()));
                    return;
                }
            }
        }
    }
}

/// A failure before the request was sent whole means that the portal has not seen it.
fn unsent(trouble: Trouble) -> Trouble {
    match trouble {
        Trouble::Net(crate::http::Fail::Stopped) => trouble,
        Trouble::Net(_) => Trouble::Net(crate::http::Fail::Unsent),
        other => other,
    }
}

enum Next {
    Again(u64),
    Paired(Admitted, HomeKey),
    Failed,
    Stopped,
}
