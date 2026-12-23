//! A stub of the portal over real TLS 1.3: it speaks the requests of `docs/devices.md` that the
//! client uses, signs with a home key, and records every request with the leaf of its connection.
//! Tests turn its faults on: another leaf, a list that lacks it, a bad signature, another home key.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use open_cardputer_home::crypto::{self, DeviceKey, HomeKey, hex, sha256_hex};
use rustls::crypto::ring::sign::any_supported_type;
use rustls::pki_types::PrivateKeyDer;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

type Request = (String, String, Vec<(String, String)>, String);
type Chunk = Option<Vec<u8>>;

/// A certificate with its key.
#[derive(Clone)]
pub struct Leaf {
    pub hash: [u8; 32],
    key: Arc<CertifiedKey>,
}

impl std::fmt::Debug for Leaf {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Leaf({})", &hex(&self.hash)[..8])
    }
}

/// A new self-signed leaf for the names of the tests.
pub fn leaf() -> Leaf {
    let made =
        rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_owned(), "localhost".to_owned()])
            .expect("a certificate");
    let der = made.cert.der().clone();
    let private = PrivateKeyDer::try_from(made.signing_key.serialize_der()).expect("a key");
    let signer = any_supported_type(&private).expect("a signing key");
    Leaf {
        hash: Sha256::digest(der.as_ref()).into(),
        key: Arc::new(CertifiedKey::new(vec![der], signer)),
    }
}

/// One request as the stub saw it.
#[derive(Debug, Clone)]
pub struct Seen {
    pub order: usize,
    pub connection: usize,
    pub leaf: [u8; 32],
    pub method: String,
    pub path: String,
    pub token: Option<String>,
    pub body: String,
}

impl Seen {
    /// Whether this request carries something that must go only to a checked connection.
    pub fn secret(&self) -> bool {
        self.token.is_some()
            || (self.method == "PUT" && self.path == "/api/device/pair")
            || self.path == "/api/device/session"
    }
}

#[derive(Debug)]
struct Waiting {
    key: String,
    code: String,
}

#[derive(Debug)]
pub struct State {
    pub leaf: Leaf,
    pub list: Vec<[u8; 32]>,
    pub home: DeviceKey,
    pub signer: Option<DeviceKey>,
    pub window: bool,
    pub seconds: u64,
    pub name: String,
    pub language: Option<String>,
    pub degrees: Option<String>,
    pub refuse_acts: bool,
    pub join_refusals: Vec<&'static str>,
    pub record: bool,
    pub slow_acts: u64,
    pub slow_words: u64,
    pub switch_leaf_after_hellos: Option<(usize, Leaf)>,
    pub hellos: usize,
    pub events: Vec<Vec<u8>>,
    pub chunk: usize,
    tickets: HashMap<String, (String, String)>,
    waiting: Vec<Waiting>,
    approved: HashSet<String>,
    tokens: HashMap<String, String>,
    serial: usize,
    pub seen: Vec<Seen>,
    streams: Vec<Sender<Chunk>>,
    sockets: Vec<TcpStream>,
    pub open: usize,
    pub most_open: usize,
}

impl State {
    fn certificates(&self) -> String {
        self.list
            .iter()
            .map(|hash| hex(hash))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn signer(&self) -> &DeviceKey {
        self.signer.as_ref().unwrap_or(&self.home)
    }

    fn next(&mut self, what: &str) -> String {
        self.serial += 1;
        sha256_hex(&format!("{what} {}", self.serial))
    }
}

struct Resolver(Arc<Mutex<State>>);

impl std::fmt::Debug for Resolver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Resolver")
    }
}

impl ResolvesServerCert for Resolver {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.lock().ok().map(|state| Arc::clone(&state.leaf.key))
    }
}

/// The state of a portal, without a transport.
pub fn new_state(first: Leaf, home: DeviceKey) -> Arc<Mutex<State>> {
    Arc::new(Mutex::new(State {
        list: vec![first.hash],
        leaf: first,
        home,
        signer: None,
        window: false,
        seconds: 3600,
        name: "Pocket".to_owned(),
        language: None,
        degrees: None,
        refuse_acts: false,
        join_refusals: Vec::new(),
        record: true,
        slow_acts: 0,
        slow_words: 0,
        switch_leaf_after_hellos: None,
        hellos: 0,
        events: Vec::new(),
        chunk: 0,
        tickets: HashMap::new(),
        waiting: Vec::new(),
        approved: HashSet::new(),
        tokens: HashMap::new(),
        serial: 0,
        seen: Vec::new(),
        streams: Vec::new(),
        sockets: Vec::new(),
        open: 0,
        most_open: 0,
    }))
}

/// The stub.
pub struct Portal {
    pub address: SocketAddr,
    pub state: Arc<Mutex<State>>,
    config: Arc<ServerConfig>,
    stop: Arc<AtomicBool>,
    connections: Arc<AtomicUsize>,
}

impl std::fmt::Debug for Portal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Portal({})", self.address)
    }
}

fn plain(body: &Value) -> Vec<u8> {
    body.to_string().into_bytes()
}

impl Portal {
    pub fn start() -> Self {
        Self::start_with(
            leaf(),
            DeviceKey::from_bytes(&[0x22; 32]).expect("a key"),
            None,
        )
    }

    pub fn start_with(first: Leaf, home: DeviceKey, address: Option<SocketAddr>) -> Self {
        Self::serve(new_state(first, home), address)
    }

    #[allow(deprecated)]
    fn serve(state: Arc<Mutex<State>>, address: Option<SocketAddr>) -> Self {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("versions")
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(Resolver(Arc::clone(&state))));
        let config = Arc::new(config);
        let listener =
            TcpListener::bind(address.unwrap_or_else(|| "127.0.0.1:0".parse().expect("address")))
                .expect("bind");
        let address = listener.local_addr().expect("address");
        listener.set_nonblocking(true).expect("nonblocking");
        let stop = Arc::new(AtomicBool::new(false));
        let connections = Arc::new(AtomicUsize::new(0));
        let portal = Self {
            address,
            state: Arc::clone(&state),
            config: Arc::clone(&config),
            stop: Arc::clone(&stop),
            connections: Arc::clone(&connections),
        };
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((socket, _)) => {
                        let id = connections.fetch_add(1, Ordering::SeqCst) + 1;
                        let state = Arc::clone(&state);
                        let config = Arc::clone(&config);
                        std::thread::spawn(move || {
                            let _ = socket.set_nonblocking(false);
                            handle(socket, config, state, id);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(2)),
                }
            }
        });
        portal
    }

    pub fn url(&self) -> String {
        self.address.to_string()
    }

    pub fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("state")
    }

    pub fn home_key(&self) -> String {
        self.state().home.public()
    }

    /// Opens the window and says what a person types for a code.
    pub fn open_window(&self) {
        self.state().window = true;
    }

    /// The code of the first device that waits.
    pub fn waiting_code(&self) -> Option<String> {
        self.state()
            .waiting
            .first()
            .map(|waiting| waiting.code.replace(' ', ""))
    }

    /// What a person does when they type the code: the device is added. `false` for a wrong code.
    pub fn approve(&self, typed: &str) -> bool {
        let mut state = self.state();
        let typed = typed.replace([' ', '-'], "").to_uppercase();
        let found = state
            .waiting
            .iter()
            .position(|waiting| waiting.code.replace(' ', "") == typed);
        match found {
            Some(at) => {
                let waiting = state.waiting.remove(at);
                state.approved.insert(waiting.key);
                state.window = false;
                true
            }
            None => false,
        }
    }

    /// What a person does under You, Devices, Remove.
    pub fn remove_devices(&self) {
        let mut state = self.state();
        state.approved.clear();
        state.tokens.clear();
        for stream in state.streams.drain(..) {
            let _ = stream.send(None);
        }
    }

    /// Makes the tokens end, as an hour does.
    pub fn end_tokens(&self) {
        self.state().tokens.clear();
    }

    /// Closes every connection from outside, as a restart does.
    pub fn cut(&self) {
        let mut state = self.state();
        for socket in state.sockets.drain(..) {
            let _ = socket.shutdown(Shutdown::Both);
        }
        state.streams.clear();
    }

    /// Writes bytes into the open streams as one chunk each.
    pub fn push(&self, bytes: &[u8]) {
        let state = self.state();
        for stream in &state.streams {
            let _ = stream.send(Some(bytes.to_vec()));
        }
    }

    pub fn streams(&self) -> usize {
        self.state().streams.len()
    }

    /// Ends the open streams in a clean way.
    pub fn end_streams(&self) {
        let mut state = self.state();
        for stream in state.streams.drain(..) {
            let _ = stream.send(None);
        }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.state().seen.clone()
    }

    pub fn seen_of(&self, path: &str) -> Vec<Seen> {
        self.seen()
            .into_iter()
            .filter(|seen| seen.path == path)
            .collect()
    }

    pub fn change_leaf(&self, leaf: Leaf) {
        self.state().leaf = leaf;
    }

    /// Stops listening and cuts every connection. The state is kept for a new portal.
    pub fn stop(self) -> Arc<Mutex<State>> {
        self.stop.store(true, Ordering::SeqCst);
        self.cut();
        std::thread::sleep(Duration::from_millis(30));
        Arc::clone(&self.state)
    }

    /// A portal at the same address, with the state of an older one.
    pub fn again(state: Arc<Mutex<State>>, address: SocketAddr) -> Self {
        for _ in 0..50 {
            if TcpListener::bind(address).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Self::serve(state, Some(address))
    }

    pub fn connections(&self) -> usize {
        let _ = &self.config;
        self.connections.load(Ordering::SeqCst)
    }
}

impl Drop for Portal {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut state) = self.state.lock() {
            for socket in state.sockets.drain(..) {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }
}

struct Reader<R> {
    inner: R,
    buffer: Vec<u8>,
}

impl<R: Read> Reader<R> {
    fn fill(&mut self) -> bool {
        let mut piece = [0u8; 2048];
        match self.inner.read(&mut piece) {
            Ok(0) | Err(_) => false,
            Ok(count) => {
                self.buffer.extend_from_slice(&piece[..count]);
                true
            }
        }
    }

    fn request(&mut self) -> Option<Request> {
        let end = loop {
            if let Some(at) = self
                .buffer
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
            {
                break at;
            }
            if !self.fill() {
                return None;
            }
        };
        let head = String::from_utf8_lossy(&self.buffer[..end]).into_owned();
        self.buffer.drain(..end + 4);
        let mut lines = head.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let method = first.next()?.to_owned();
        let path = first.next()?.to_owned();
        let headers: Vec<(String, String)> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_owned()))
            .collect();
        let length: usize = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        while self.buffer.len() < length {
            if !self.fill() {
                return None;
            }
        }
        let body = String::from_utf8_lossy(&self.buffer[..length]).into_owned();
        self.buffer.drain(..length);
        Some((method, path, headers, body))
    }
}

fn refuse(message: &str) -> (u16, Option<Value>) {
    (403, Some(json!({ "code": "refused", "message": message })))
}

fn handle(socket: TcpStream, config: Arc<ServerConfig>, state: Arc<Mutex<State>>, id: usize) {
    if let Ok(clone) = socket.try_clone()
        && let Ok(mut held) = state.lock()
    {
        held.sockets.push(clone);
        held.open += 1;
        held.most_open = held.most_open.max(held.open);
    }
    let _ = socket.set_read_timeout(Some(Duration::from_secs(20)));
    if let Ok(connection) = ServerConnection::new(config) {
        serve_requests(StreamOwned::new(connection, socket), &state, id);
    }
    if let Ok(mut held) = state.lock() {
        held.open = held.open.saturating_sub(1);
    }
}

/// What a request got.
pub enum Dispatch {
    Plain(u16, Option<Value>),
    Stream(Vec<Vec<u8>>, usize),
}

/// Writes the request down, and answers it.
pub fn dispatch(
    state: &Arc<Mutex<State>>,
    id: usize,
    leaf: [u8; 32],
    request: Request,
) -> Dispatch {
    let (method, path, headers, body) = request;
    let token = headers
        .iter()
        .find(|(name, _)| name == "authorization")
        .and_then(|(_, value)| value.strip_prefix("Bearer "))
        .map(str::to_owned);
    {
        let mut held = state.lock().expect("state");
        let order = held.seen.len();
        if held.record {
            held.seen.push(Seen {
                order,
                connection: id,
                leaf,
                method: method.clone(),
                path: path.clone(),
                token: token.clone(),
                body: body.clone(),
            });
        }
    }
    if method == "GET" && path == "/api/changes" {
        let held = state.lock().expect("state");
        if token
            .as_deref()
            .is_some_and(|token| held.tokens.contains_key(token))
        {
            return Dispatch::Stream(held.events.clone(), held.chunk);
        }
        return Dispatch::Plain(401, Some(json!({ "code": "refused", "message": "no" })));
    }
    if path == "/api/act" || path == "/api/words" {
        let held = state.lock().expect("state");
        let wait = if path == "/api/act" {
            held.slow_acts
        } else {
            held.slow_words
        };
        drop(held);
        std::thread::sleep(Duration::from_millis(wait));
    }
    let (status, answer) = route(state, &method, &path, token.as_deref(), &body);
    Dispatch::Plain(status, answer)
}

/// The bytes of an answer.
pub fn response_bytes(status: u16, body: Option<Value>) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        401 => "Unauthorized",
        403 => "Forbidden",
        _ => "Other",
    };
    let bytes = body.as_ref().map(plain).unwrap_or_default();
    let mut all = if status == 204 {
        format!("HTTP/1.1 204 {reason}\r\n\r\n").into_bytes()
    } else {
        format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            bytes.len()
        )
        .into_bytes()
    };
    all.extend_from_slice(&bytes);
    all
}

pub const STREAM_HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nTransfer-Encoding: chunked\r\n\r\n";

/// Events as chunks of `chunk` bytes, or whole when it is 0.
pub fn framed(events: &[Vec<u8>], chunk: usize) -> Vec<u8> {
    let mut all = Vec::new();
    for event in events {
        let size = if chunk == 0 {
            event.len().max(1)
        } else {
            chunk
        };
        for piece in event.chunks(size) {
            all.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
            all.extend_from_slice(piece);
            all.extend_from_slice(b"\r\n");
        }
    }
    all
}

fn serve_requests(
    stream: StreamOwned<ServerConnection, TcpStream>,
    state: &Arc<Mutex<State>>,
    id: usize,
) {
    let mut reader = Reader {
        inner: stream,
        buffer: Vec::new(),
    };
    let mut leaf = [0u8; 32];
    let mut known = false;
    while let Some(request) = reader.request() {
        if !known {
            leaf = state
                .lock()
                .map(|state| state.leaf.hash)
                .unwrap_or_default();
            known = true;
        }
        match dispatch(state, id, leaf, request) {
            Dispatch::Plain(status, answer) => {
                let bytes = response_bytes(status, answer);
                if reader.inner.write_all(&bytes).is_err() || reader.inner.flush().is_err() {
                    return;
                }
            }
            Dispatch::Stream(events, chunk) => {
                stream_changes(&mut reader.inner, state, &events, chunk);
                return;
            }
        }
    }
}

fn stream_changes(
    out: &mut StreamOwned<ServerConnection, TcpStream>,
    state: &Arc<Mutex<State>>,
    events: &[Vec<u8>],
    chunk: usize,
) {
    let (tx, rx): (Sender<Chunk>, Receiver<Chunk>) = mpsc::channel();
    state.lock().expect("state").streams.push(tx);
    if out.write_all(STREAM_HEAD.as_bytes()).is_err() {
        return;
    }
    let all = framed(events, chunk);
    if out.write_all(&all).is_err() || out.flush().is_err() {
        return;
    }
    loop {
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(Some(bytes)) => {
                let framed = framed(&[bytes], chunk);
                if out.write_all(&framed).is_err() || out.flush().is_err() {
                    return;
                }
            }
            Ok(None) => {
                let _ = out.write_all(b"0\r\n\r\n");
                return;
            }
            Err(_) => return,
        }
    }
}

fn route(
    state: &Arc<Mutex<State>>,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> (u16, Option<Value>) {
    let mut held = state.lock().expect("state");
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let text = |name: &str| json[name].as_str().unwrap_or("").to_owned();
    let authorized = token.is_some_and(|token| held.tokens.contains_key(token));
    match (method, path) {
        ("POST", "/api/device/hello") => {
            held.hellos += 1;
            let nonce = text("nonce");
            let pass = held.next("pass");
            let certificates = held.certificates();
            let signature = held
                .signer()
                .sign(&crypto::hello_text(&nonce, &certificates, &pass));
            let answer = json!({
                "home": held.home.public(),
                "certificates": certificates,
                "pass": pass,
                "signature": signature,
            });
            if let Some((after, leaf)) = held.switch_leaf_after_hellos.clone()
                && held.hellos >= after
            {
                held.leaf = leaf;
                held.switch_leaf_after_hellos = None;
            }
            (200, Some(answer))
        }
        ("POST", "/api/device/pair") => {
            if !held.window {
                return refuse("nobody is adding a device");
            }
            let commitment = text("commitment");
            let nonce = held.next("nonce");
            let ticket = held.next("ticket");
            let certificates = held.certificates();
            held.tickets
                .insert(ticket.clone(), (commitment.clone(), nonce.clone()));
            let signature = held.signer().sign(&crypto::pair_text(
                &commitment,
                &nonce,
                &certificates,
                &ticket,
            ));
            let answer = json!({
                "home": held.home.public(),
                "certificates": certificates,
                "nonce": nonce,
                "ticket": ticket,
                "signature": signature,
            });
            (200, Some(answer))
        }
        ("PUT", "/api/device/pair") => {
            if let Some(message) = held.join_refusals.pop() {
                return refuse(message);
            }
            if !held.window {
                return refuse("nobody is adding a device");
            }
            let Some((commitment, nonce_home)) = held.tickets.remove(&text("ticket")) else {
                return refuse("this took too long, start again");
            };
            let (key, nonce, name) = (text("key"), text("nonce"), text("name"));
            let home = held.home.public();
            let fits = crypto::commitment(&key, &nonce) == commitment
                && HomeKey::parse(&key).is_some_and(|key| {
                    key.verifies(
                        &crypto::join_text(&home, &text("ticket"), &name),
                        &text("signature"),
                    )
                });
            if !fits || name.is_empty() {
                return refuse("this device cannot be added");
            }
            let code = crypto::code(&key, &home, &nonce, &nonce_home);
            held.waiting.push(Waiting { key, code });
            (204, None)
        }
        ("POST", "/api/device/session") => {
            let (key, pass) = (text("key"), text("pass"));
            if !held.approved.contains(&key) {
                return refuse("not paired");
            }
            let home = held.home.public();
            let fits = HomeKey::parse(&key).is_some_and(|key| {
                key.verifies(&crypto::session_text(&home, &pass), &text("signature"))
            });
            if !fits {
                return refuse("not paired");
            }
            let token = held.next("token");
            held.tokens.insert(token.clone(), key);
            let answer = json!({
                "token": token,
                "seconds": held.seconds,
                "name": held.name,
                "person": "Ala",
                "language": held.language,
                "degrees": held.degrees,
            });
            (200, Some(answer))
        }
        _ if !authorized => (
            401,
            Some(json!({ "code": "refused", "message": "sign in" })),
        ),
        ("POST", "/api/act") => {
            if held.refuse_acts {
                refuse("not allowed")
            } else {
                (204, None)
            }
        }
        ("POST", "/api/words") => {
            let mut answer = serde_json::Map::new();
            if let Some(plugins) = json["words"].as_object() {
                for (plugin, texts) in plugins {
                    let mut map = serde_json::Map::new();
                    for text in texts
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        map.insert(text.to_owned(), json!(format!("{text}!")));
                    }
                    answer.insert(plugin.clone(), Value::Object(map));
                }
            }
            (200, Some(Value::Object(answer)))
        }
        ("DELETE", "/api/device") => {
            if let Some(key) = token.and_then(|token| held.tokens.get(token).cloned()) {
                held.approved.remove(&key);
            }
            held.tokens.clear();
            (204, None)
        }
        _ => (401, None),
    }
}

impl State {
    /// The leaf that the list names first, with its key.
    pub fn list_leaf(&self) -> Leaf {
        self.leaf.clone()
    }

    /// Adds a device as if its person had typed the code.
    pub fn approve_key(&mut self, key: &str) {
        self.approved.insert(key.to_owned());
    }
}

fn parse(buffer: &[u8]) -> Option<(Request, usize)> {
    let end = buffer.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buffer[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let path = first.next()?.to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_owned()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let start = end + 4;
    if buffer.len() < start + length {
        return None;
    }
    let body = String::from_utf8_lossy(&buffer[start..start + length]).into_owned();
    Some(((method, path, headers, body), start + length))
}

/// Dials a portal that lives in memory: no TLS and no socket, so that a test can count the bytes of
/// the client alone. The stream is read in pieces of `piece` bytes.
#[derive(Debug)]
pub struct FakeDial {
    pub state: Arc<Mutex<State>>,
    pub piece: usize,
    pub framed: Arc<Vec<u8>>,
    pub count: AtomicUsize,
}

impl open_cardputer_home::ports::Dial for FakeDial {
    fn connect(
        &self,
        _: &str,
        _: u16,
        _: open_cardputer_home::ports::Within,
    ) -> std::io::Result<Box<dyn open_cardputer_home::ports::Connection>> {
        let id = self.count.fetch_add(1, Ordering::SeqCst) + 1;
        let leaf = self
            .state
            .lock()
            .map(|state| state.leaf.hash)
            .unwrap_or_default();
        Ok(Box::new(Fake {
            state: Arc::clone(&self.state),
            id,
            leaf,
            piece: self.piece.max(1),
            framed: Arc::clone(&self.framed),
            input: Vec::new(),
            output: Vec::new(),
            out_at: 0,
            playback: None,
        }))
    }
}

struct Fake {
    state: Arc<Mutex<State>>,
    id: usize,
    leaf: [u8; 32],
    piece: usize,
    framed: Arc<Vec<u8>>,
    input: Vec<u8>,
    output: Vec<u8>,
    out_at: usize,
    playback: Option<usize>,
}

impl Read for Fake {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let size = buf.len().min(self.piece);
        if self.out_at < self.output.len() {
            let count = size.min(self.output.len() - self.out_at);
            buf[..count].copy_from_slice(&self.output[self.out_at..self.out_at + count]);
            self.out_at += count;
            if self.out_at == self.output.len() {
                self.output.clear();
                self.out_at = 0;
            }
            return Ok(count);
        }
        if let Some(at) = self.playback {
            if at < self.framed.len() {
                let count = size.min(self.framed.len() - at);
                buf[..count].copy_from_slice(&self.framed[at..at + count]);
                self.playback = Some(at + count);
                return Ok(count);
            }
            std::thread::sleep(Duration::from_millis(2));
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        std::thread::sleep(Duration::from_millis(1));
        Err(std::io::ErrorKind::WouldBlock.into())
    }
}

impl Write for Fake {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.input.extend_from_slice(buf);
        while let Some((request, used)) = parse(&self.input) {
            self.input.drain(..used);
            match dispatch(&self.state, self.id, self.leaf, request) {
                Dispatch::Plain(status, answer) => {
                    self.output
                        .extend_from_slice(&response_bytes(status, answer));
                }
                Dispatch::Stream(..) => {
                    self.output.extend_from_slice(STREAM_HEAD.as_bytes());
                    self.playback = Some(0);
                }
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl open_cardputer_home::ports::Connection for Fake {
    fn leaf(&self) -> [u8; 32] {
        self.leaf
    }

    fn trusted(&self) -> bool {
        false
    }

    fn limit(&mut self, _: Duration) -> std::io::Result<()> {
        Ok(())
    }
}
