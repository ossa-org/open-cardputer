//! One connection to a portal and the requests of `docs/devices.md`. Nothing that is secret goes on
//! a connection before its leaf certificate has been vouched for, and the check is made again for
//! every request: the list that vouches is the last one that the home signed, so a connection that
//! kept its old certificate across a renewal stops being used.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::crypto::{self, DeviceKey, HomeKey, hex, unhex};
use crate::http::{Fail, Http, Request};
use crate::ports::{Ports, Within};
use crate::runtime::Config;

const CONNECT: Within = Within {
    reach: Duration::from_millis(5000),
    all: Duration::from_millis(8000),
};
const SMALL: usize = 8 * 1024;
const ANSWER: u64 = 10_000;

/// Where a portal is: a host and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub host: String,
    pub port: u16,
}

impl Target {
    /// Reads `192.168.1.20`, `192.168.1.20:8443` or `home.local:9000`.
    pub fn parse(text: &str, port: u16) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix("https://").unwrap_or(text);
        let text = text.trim_end_matches('/');
        if text.is_empty() || text.len() > 253 || text.contains(['/', ' ', '@', '?']) {
            return None;
        }
        let (host, port) = match text.rsplit_once(':') {
            Some((host, number)) if !host.contains(':') => (host, number.parse().ok()?),
            _ => (text, port),
        };
        (!host.is_empty() && port != 0).then(|| Self {
            host: host.to_owned(),
            port,
        })
    }

    pub fn id(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Why a step with the portal did not work, in the words of the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    Net(Fail),
    Unchecked,
    Stranger,
    NotPaired,
    TooSlow,
    Nobody,
    Crowded,
    Cannot,
    Unauthorized,
    Status(u16),
    Bad(&'static str),
}

impl From<Fail> for Trouble {
    fn from(fail: Fail) -> Self {
        Self::Net(fail)
    }
}

/// What the threads share about the portal.
#[derive(Debug)]
pub(crate) struct Env {
    pub ports: Ports,
    pub config: Config,
    pub stop: Arc<AtomicBool>,
    pub epoch: Arc<AtomicU32>,
    pub trust: Arc<std::sync::Mutex<Vec<[u8; 32]>>>,
}

impl Clone for Env {
    fn clone(&self) -> Self {
        Self {
            ports: self.ports.clone(),
            config: self.config.clone(),
            stop: Arc::clone(&self.stop),
            epoch: Arc::clone(&self.epoch),
            trust: Arc::clone(&self.trust),
        }
    }
}

/// What a hello brought, after its signature fit.
pub(crate) struct Hello {
    pub home: HomeKey,
    pub pass: String,
}

/// What a session gave.
pub(crate) struct Admitted {
    pub token: String,
    pub seconds: u64,
    pub language: Option<String>,
    pub fahrenheit: Option<bool>,
}

/// The nonce of the device for one attempt of pairing. It is drawn for that attempt, goes into
/// [`Link::begin`] and from there into [`Link::join`], which consumes it, so it cannot be sent twice.
/// It is not `Clone`, and it is never shown.
pub(crate) struct Nonce(String);

impl Nonce {
    pub fn draw(env: &Env) -> Self {
        Self(env.nonce())
    }
}

/// What the first step of pairing gave, after its signature fit. It owns the nonce of the device.
pub(crate) struct Begun {
    home: HomeKey,
    nonce: String,
    ticket: String,
    list: Vec<[u8; 32]>,
    mine: Nonce,
}

/// What a join that the portal took leaves: the home, and the code to show.
pub(crate) struct Joined {
    pub home: HomeKey,
    pub code: String,
}

#[derive(Deserialize)]
struct HelloAnswer {
    home: String,
    certificates: String,
    pass: String,
    signature: String,
}

#[derive(Deserialize)]
struct BeginAnswer {
    home: String,
    certificates: String,
    nonce: String,
    ticket: String,
    signature: String,
}

#[derive(Deserialize)]
struct SessionAnswer {
    token: String,
    seconds: u64,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    degrees: Option<String>,
}

#[derive(Deserialize)]
struct Refusal {
    #[serde(default)]
    message: String,
}

/// The leaves in a list of `certificates`, or `None` when the list is not one.
pub(crate) fn leaves(text: &str) -> Option<Vec<[u8; 32]>> {
    let list: Option<Vec<[u8; 32]>> = text
        .split(',')
        .map(|one| unhex(one, 32).and_then(|bytes| bytes.try_into().ok()))
        .collect();
    list.filter(|list| !list.is_empty() && list.len() <= 8)
}

/// A connection to a portal.
pub(crate) struct Link {
    http: Http,
    host: String,
    answer: u64,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Link")
    }
}

impl Env {
    /// Connects. Nothing is sent yet.
    pub fn open(&self, target: &Target) -> Result<Link, Trouble> {
        self.open_within(target, CONNECT, ANSWER)
    }

    /// Connects within `connect`, and waits at most `answer` for each answer.
    pub fn open_within(
        &self,
        target: &Target,
        connect: Within,
        answer: u64,
    ) -> Result<Link, Trouble> {
        let conn = self
            .ports
            .dial
            .connect(&target.host, target.port, connect)
            .map_err(Fail::from)?;
        Ok(Link {
            http: Http::new(conn, Arc::clone(&self.ports.clock), Arc::clone(&self.stop)),
            host: target.id(),
            answer,
        })
    }

    pub fn epoch(&self) -> u64 {
        u64::from(self.epoch.load(std::sync::atomic::Ordering::SeqCst))
    }

    pub fn bump(&self) -> u64 {
        u64::from(
            self.epoch
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                .wrapping_add(1),
        )
    }

    pub fn nonce(&self) -> String {
        let mut bytes = [0u8; 32];
        self.ports.random.fill(&mut bytes);
        hex(&bytes)
    }

    fn known(&self) -> Vec<[u8; 32]> {
        self.trust
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    fn remember(&self, list: Vec<[u8; 32]>) {
        if let Ok(mut trust) = self.trust.lock() {
            *trust = list;
        }
    }

    pub fn forget_trust(&self) {
        self.remember(Vec::new());
    }
}

fn refusal(status: u16, body: &[u8]) -> Trouble {
    if status == 401 {
        return Trouble::Unauthorized;
    }
    let message = serde_json::from_slice::<Refusal>(body)
        .map(|refusal| refusal.message)
        .unwrap_or_default();
    match status {
        403 if message.contains("not paired") => Trouble::NotPaired,
        403 if message.contains("took too long") => Trouble::TooSlow,
        403 if message.contains("nobody is adding") => Trouble::Nobody,
        403 if message.contains("too many devices") => Trouble::Crowded,
        403 if message.contains("cannot be added") => Trouble::Cannot,
        other => Trouble::Status(other),
    }
}

impl Link {
    pub fn reusable(&self) -> bool {
        self.http.reusable()
    }

    /// Whether the leaf of this connection is vouched for by the platform or by the last list.
    pub fn vouched(&self, env: &Env) -> bool {
        self.http.trusted() || env.known().contains(&self.http.leaf())
    }

    fn call(
        &mut self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<&str>,
    ) -> Result<(u16, Vec<u8>), Trouble> {
        self.http.within(self.answer);
        let status = self.http.send(
            &self.host,
            &Request {
                method,
                path,
                token,
                body,
            },
        )?;
        let text = self.http.text(SMALL)?;
        Ok((status, text))
    }

    /// A request with nothing secret in it.
    fn open_call(&mut self, path: &str, body: &str) -> Result<Vec<u8>, Trouble> {
        let (status, text) = self.call("POST", path, None, Some(body))?;
        if status == 200 {
            Ok(text)
        } else {
            Err(refusal(status, &text))
        }
    }

    /// A request with a secret in it: it goes only when the leaf is in `allowed`, or the platform
    /// trusts the chain.
    pub fn secret_call(
        &mut self,
        allowed: &[[u8; 32]],
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<&str>,
    ) -> Result<(u16, Vec<u8>), Trouble> {
        if !self.http.trusted() && !allowed.contains(&self.http.leaf()) {
            return Err(Trouble::Unchecked);
        }
        self.call(method, path, token, body)
    }

    /// Asks for a pass. With the key of the home that this device is paired with, a home that signs with
    /// another key is a stranger, but only after its signature fits: an answer that anybody could forge
    /// is a failure and nothing more. The list of certificates that the home signed becomes the one that vouches,
    /// and a connection whose leaf is not in it is `Unchecked`.
    pub fn hello(&mut self, env: &Env, paired: Option<&HomeKey>) -> Result<Hello, Trouble> {
        let nonce = env.nonce();
        let text = self.open_call("/api/device/hello", &json!({ "nonce": nonce }).to_string())?;
        let answer: HelloAnswer =
            serde_json::from_slice(&text).map_err(|_| Trouble::Bad("hello"))?;
        let home = HomeKey::parse(&answer.home).ok_or(Trouble::Bad("hello"))?;
        let signed = crypto::hello_text(&nonce, &answer.certificates, &answer.pass);
        if !home.verifies(&signed, &answer.signature) {
            return Err(Trouble::Bad("signature"));
        }
        if let Some(paired) = paired
            && paired.text() != home.text()
        {
            return Err(Trouble::Stranger);
        }
        let list = leaves(&answer.certificates).ok_or(Trouble::Bad("certificates"))?;
        let holds = list.contains(&self.http.leaf());
        if paired.is_some() {
            env.remember(list);
        }
        if !holds && !self.http.trusted() {
            return Err(Trouble::Unchecked);
        }
        Ok(Hello {
            home,
            pass: answer.pass,
        })
    }

    /// Makes sure that this connection is vouched for before a token goes on it.
    pub fn vouch(&mut self, env: &Env, home: &HomeKey) -> Result<(), Trouble> {
        if self.vouched(env) {
            return Ok(());
        }
        self.hello(env, Some(home))?;
        if self.vouched(env) {
            Ok(())
        } else {
            Err(Trouble::Unchecked)
        }
    }

    /// A hello, and with its pass a session.
    pub fn sign_in(
        &mut self,
        env: &Env,
        key: &DeviceKey,
        home: &HomeKey,
    ) -> Result<Admitted, Trouble> {
        let greeting = self.hello(env, Some(home))?;
        self.session(env, key, home, &greeting.pass)
    }

    /// A session with a pass that was given before. A device that waits for its code asks again with
    /// the same pass.
    pub fn session(
        &mut self,
        env: &Env,
        key: &DeviceKey,
        home: &HomeKey,
        pass: &str,
    ) -> Result<Admitted, Trouble> {
        let signature = key.sign(&crypto::session_text(home.text(), pass));
        let body = json!({ "key": key.public(), "pass": pass, "signature": signature }).to_string();
        let (status, text) = self.secret_call(
            &env.known(),
            "POST",
            "/api/device/session",
            None,
            Some(&body),
        )?;
        if status != 200 {
            return Err(refusal(status, &text));
        }
        let answer: SessionAnswer =
            serde_json::from_slice(&text).map_err(|_| Trouble::Bad("session"))?;
        let fahrenheit = answer
            .degrees
            .as_deref()
            .map(|degrees| degrees == "fahrenheit");
        Ok(Admitted {
            token: answer.token,
            seconds: answer.seconds,
            language: answer.language,
            fahrenheit,
        })
    }

    /// Step 1 of pairing. The answer is signed by the home that it names, and the leaf of this
    /// connection has to be in the list that it signed.
    pub fn begin(&mut self, key: &DeviceKey, mine: Nonce) -> Result<Begun, Trouble> {
        let commitment = crypto::commitment(&key.public(), &mine.0);
        let body = json!({ "commitment": commitment }).to_string();
        let text = self.open_call("/api/device/pair", &body)?;
        let answer: BeginAnswer =
            serde_json::from_slice(&text).map_err(|_| Trouble::Bad("pair"))?;
        let home = HomeKey::parse(&answer.home).ok_or(Trouble::Bad("pair"))?;
        let signed = crypto::pair_text(
            &commitment,
            &answer.nonce,
            &answer.certificates,
            &answer.ticket,
        );
        if !home.verifies(&signed, &answer.signature) {
            return Err(Trouble::Bad("signature"));
        }
        if unhex(&answer.nonce, 32).is_none() {
            return Err(Trouble::Bad("nonce"));
        }
        let list = leaves(&answer.certificates).ok_or(Trouble::Bad("certificates"))?;
        if !self.http.trusted() && !list.contains(&self.http.leaf()) {
            return Err(Trouble::Unchecked);
        }
        Ok(Begun {
            home,
            nonce: answer.nonce,
            ticket: answer.ticket,
            list,
            mine,
        })
    }

    /// Step 2 of pairing: the ticket goes only on a connection that `begin` checked. It takes the
    /// `Begun` and with it the nonce, which leaves in this request, so what a failure leaves is
    /// nothing that could be used again.
    pub fn join(&mut self, key: &DeviceKey, name: &str, begun: Begun) -> Result<Joined, Trouble> {
        let signature = key.sign(&crypto::join_text(begun.home.text(), &begun.ticket, name));
        let body = json!({
            "ticket": begun.ticket,
            "key": key.public(),
            "nonce": begun.mine.0,
            "name": name,
            "signature": signature,
        })
        .to_string();
        let (status, text) =
            self.secret_call(&begun.list, "PUT", "/api/device/pair", None, Some(&body))?;
        if status != 204 {
            return Err(refusal(status, &text));
        }
        let code = crypto::code(
            &key.public(),
            begun.home.text(),
            &begun.mine.0,
            &begun.nonce,
        );
        Ok(Joined {
            home: begun.home,
            code,
        })
    }

    /// A request with the token of the device.
    pub fn with_token(
        &mut self,
        env: &Env,
        method: &str,
        path: &str,
        token: &str,
        body: Option<&str>,
    ) -> Result<(u16, Vec<u8>), Trouble> {
        let (status, text) = self.secret_call(&env.known(), method, path, Some(token), body)?;
        if status == 401 {
            return Err(Trouble::Unauthorized);
        }
        Ok((status, text))
    }

    /// The stream of changes. The body is read with `body`.
    pub fn follow(&mut self, env: &Env, token: &str) -> Result<&mut Http, Trouble> {
        if !self.http.trusted() && !env.known().contains(&self.http.leaf()) {
            return Err(Trouble::Unchecked);
        }
        self.http.within(self.answer);
        let status = self.http.send(
            &self.host,
            &Request {
                method: "GET",
                path: "/api/changes",
                token: Some(token),
                body: None,
            },
        )?;
        match status {
            200 => Ok(&mut self.http),
            401 => Err(Trouble::Unauthorized),
            other => Err(Trouble::Status(other)),
        }
    }

    pub fn body(&mut self) -> &mut Http {
        &mut self.http
    }

    /// Reads the body of the stream, with the time that a quiet stream may take, and an end as soon
    /// as the epoch moves on.
    pub fn watch(&mut self, quiet: u64, env: &Env, epoch: u64) {
        self.http.quiet(quiet);
        self.http.watch(Arc::clone(&env.epoch), epoch);
    }
}
