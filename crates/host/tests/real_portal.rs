//! The client against the real Open Home. It runs only when `OPEN_HOME` names the program of the
//! portal (`open-home-server`) and the test is asked for with `--ignored`:
//!
//! `OPEN_HOME=path/to/open-home-server cargo test -p open-cardputer-host --test real_portal -- --ignored`
//!
//! The portal starts on a free port in a folder of its own, with made-up people. The test adds the
//! lamps of the SDK when `OPEN_HOME_LAMPS` names a folder with `open-home.json` and `bin/`.

mod support;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use open_cardputer_face::{Act, Do, Key, Level, Wish};
use open_cardputer_home::ports::{Dial, Slot, Store};
use open_cardputer_host::Rustls;
use serde_json::{Value, json};
use support::rig::Rig;

struct Portal {
    child: Child,
    port: u16,
    folder: PathBuf,
    cookies: String,
}

impl Drop for Portal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a port")
        .local_addr()
        .expect("address")
        .port()
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn unchunk(mut bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(at) = bytes.windows(2).position(|pair| pair == b"\r\n") {
        let size =
            usize::from_str_radix(std::str::from_utf8(&bytes[..at]).unwrap_or("0").trim(), 16)
                .unwrap_or(0);
        if size == 0 || bytes.len() < at + 2 + size {
            break;
        }
        out.extend_from_slice(&bytes[at + 2..at + 2 + size]);
        bytes = &bytes[(at + 2 + size + 2).min(bytes.len())..];
    }
    out
}

fn call(
    port: u16,
    method: &str,
    path: &str,
    cookies: &str,
    body: &[u8],
    kind: &str,
) -> std::io::Result<Answer> {
    let mut connection = Rustls::new().connect(
        "127.0.0.1",
        port,
        open_cardputer_home::ports::Within {
            reach: Duration::from_secs(5),
            all: Duration::from_secs(5),
        },
    )?;
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !cookies.is_empty() {
        head.push_str(&format!("Cookie: {cookies}\r\n"));
    }
    head.push_str("\r\n");
    connection.write_all(head.as_bytes())?;
    connection.write_all(body)?;
    connection.flush()?;
    connection.limit(Duration::from_secs(10))?;
    let mut all = Vec::new();
    let mut piece = [0u8; 4096];
    loop {
        match connection.read(&mut piece) {
            Ok(0) => break,
            Ok(count) => all.extend_from_slice(&piece[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) if all.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    let end = all
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| std::io::Error::other("no head"))?;
    let text = String::from_utf8_lossy(&all[..end]).into_owned();
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| std::io::Error::other("no status"))?;
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_owned()))
        .collect();
    let rest = &all[end + 4..];
    let chunked = headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.contains("chunked"));
    Ok(Answer {
        status,
        headers,
        body: if chunked {
            unchunk(rest)
        } else {
            rest.to_vec()
        },
    })
}

impl Portal {
    fn start(program: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("open-cardputer-real-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("web")).expect("folder");
        let port = free_port();
        assert!(port != 8098 && port != 8443);
        let child = Command::new(program)
            .current_dir(&folder)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("OPEN_HOME_ADDRESS", format!("127.0.0.1:{port}"))
            .env("OPEN_HOME_DATA", folder.join("data"))
            .env("OPEN_HOME_WEB", folder.join("web"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the portal starts");
        let mut portal = Self {
            child,
            port,
            folder,
            cookies: String::new(),
        };
        let until = Instant::now() + Duration::from_secs(40);
        while call(port, "GET", "/health", "", b"", "text/plain")
            .map_or(true, |answer| answer.status != 200)
        {
            assert!(Instant::now() < until, "the portal did not start");
            std::thread::sleep(Duration::from_millis(100));
        }
        portal.settle_in();
        portal
    }

    fn settle_in(&mut self) {
        let body = json!({ "name": "Ala", "password": "correct horse battery" });
        let answer = call(
            self.port,
            "POST",
            "/api/settle-in",
            "",
            body.to_string().as_bytes(),
            "application/json",
        )
        .expect("settle in");
        assert_eq!(answer.status, 204);
        self.cookies = answer
            .headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .filter_map(|(_, value)| value.split(';').next())
            .collect::<Vec<_>>()
            .join("; ");
    }

    fn json(&self, method: &str, path: &str, body: &Value) -> Answer {
        call(
            self.port,
            method,
            path,
            &self.cookies,
            body.to_string().as_bytes(),
            "application/json",
        )
        .expect("a call")
    }

    fn lamps(&self, folder: &Path) {
        let file = self.folder.join("lamps.tar.gz");
        let made = Command::new("tar")
            .arg("-czf")
            .arg(&file)
            .arg("-C")
            .arg(folder)
            .arg(".")
            .status()
            .expect("tar");
        assert!(made.success());
        let bytes = std::fs::read(&file).expect("the package");
        let found = call(
            self.port,
            "POST",
            "/api/packages/file",
            &self.cookies,
            &bytes,
            "application/octet-stream",
        )
        .expect("a package");
        assert_eq!(
            found.status,
            200,
            "{}",
            String::from_utf8_lossy(&found.body)
        );
        let found: Value = serde_json::from_slice(&found.body).expect("json");
        let ticket = found["ticket"].as_str().expect("a ticket");
        let installed = self.json("POST", "/api/plugins", &json!({ "ticket": ticket }));
        assert!(
            installed.status < 300,
            "{}",
            String::from_utf8_lossy(&installed.body)
        );
    }

    fn things(&self) -> usize {
        let answer = call(
            self.port,
            "GET",
            "/api/things",
            &self.cookies,
            b"",
            "text/plain",
        )
        .expect("things");
        serde_json::from_slice::<Value>(&answer.body)
            .ok()
            .and_then(|value| value.as_array().map(Vec::len))
            .unwrap_or(0)
    }
}

#[test]
#[ignore = "needs OPEN_HOME=<path to open-home-server>"]
fn a_device_pairs_with_the_real_portal_reads_acts_and_is_removed() {
    let Ok(program) = std::env::var("OPEN_HOME") else {
        return;
    };
    let portal = Portal::start(&program);
    let lamps = std::env::var("OPEN_HOME_LAMPS").ok().map(PathBuf::from);
    if let Some(folder) = &lamps {
        portal.lamps(folder);
        let until = Instant::now() + Duration::from_secs(30);
        while portal.things() == 0 {
            assert!(Instant::now() < until, "the lamps did not appear");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let mut rig = Rig::new();
    rig.online();
    rig.until("no home found", 30, |rig| rig.screen() == "no-home");
    let opened = portal.json("POST", "/api/devices/window", &Value::Null);
    assert_eq!(
        opened.status,
        200,
        "{}",
        String::from_utf8_lossy(&opened.body)
    );
    rig.press(Key::Ok);
    rig.type_text(&format!("127.0.0.1:{}", portal.port));
    rig.press(Key::Ok);
    rig.until("the code", 20, |rig| rig.screen() == "code");
    let code = rig.face.code().expect("a code").to_owned();
    let wrong = portal.json(
        "POST",
        "/api/devices",
        &json!({ "code": "AAA AAA", "level": "control", "password": "correct horse battery" }),
    );
    assert_eq!(
        wrong.status,
        403,
        "{}",
        String::from_utf8_lossy(&wrong.body)
    );
    let added = portal.json(
        "POST",
        "/api/devices",
        &json!({ "code": code, "level": "control", "password": "correct horse battery" }),
    );
    assert_eq!(
        added.status,
        200,
        "{}",
        String::from_utf8_lossy(&added.body)
    );
    rig.until("the home", 30, |rig| rig.screen() == "home");
    if lamps.is_some() {
        rig.until("the lamps", 30, |rig| !rig.face.things().is_empty());
        assert_eq!(rig.face.things().len(), 2);
        let id = std::env::var("OPEN_HOME_THING").unwrap_or_else(|_| "ceiling".to_owned());
        rig.pass(vec![Wish::Act(Act {
            plugin: "lamps".to_owned(),
            thing: id,
            action: Do::Write {
                property: "brightness".to_owned(),
                value: json!(33),
            },
        })]);
        rig.for_a_while(1500);
        assert_eq!(rig.screen(), "home");
        let all = call(
            portal.port,
            "GET",
            "/api/things",
            &portal.cookies,
            b"",
            "text/plain",
        )
        .expect("things");
        let all: Value = serde_json::from_slice(&all.body).expect("json");
        let ceiling = all
            .as_array()
            .and_then(|all| all.iter().find(|item| item["thing"]["id"] == "ceiling"))
            .expect("the ceiling lamp");
        assert_eq!(
            ceiling["thing"]["values"]["brightness"], 33,
            "the act reached the plugin"
        );
        for _ in 0..4 {
            if rig
                .face
                .current()
                .is_some_and(|thing| &*thing.id == "ceiling")
            {
                break;
            }
            rig.press(Key::Down);
            rig.for_a_while(400);
        }
        let current = rig.face.current().expect("a card");
        assert_eq!(&*current.id, "ceiling");
        assert_eq!(current.level, Level::Control);
        rig.press(Key::Right);
        rig.for_a_while(1500);
        let all = call(
            portal.port,
            "GET",
            "/api/things",
            &portal.cookies,
            b"",
            "text/plain",
        )
        .expect("things");
        let all: Value = serde_json::from_slice(&all.body).expect("json");
        let now = all
            .as_array()
            .and_then(|all| all.iter().find(|item| item["thing"]["id"] == "ceiling"))
            .and_then(|item| item["thing"]["values"]["brightness"].as_f64())
            .expect("a brightness");
        assert!(now > 33.0, "a key changed nothing: {now}");
    }
    let listed = portal.json("GET", "/api/devices", &Value::Null);
    let listed: Value = serde_json::from_slice(&listed.body).expect("json");
    let id = listed[0]["id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| listed[0]["name"].as_str().map(str::to_owned));
    let id = id.expect("the device is listed");
    let removed = portal.json("DELETE", &format!("/api/devices/{id}"), &Value::Null);
    assert!(
        removed.status < 300,
        "{} {}",
        removed.status,
        String::from_utf8_lossy(&removed.body)
    );
    rig.until("it is out", 30, |rig| rig.screen() != "home");
    rig.until("the home is forgotten", 30, |rig| {
        rig.store.read(Slot::Home).expect("read").is_none()
    });
    let store = rig.stop();
    assert!(store.read(Slot::Key).expect("read").is_some());
    let _ = portal;
}
