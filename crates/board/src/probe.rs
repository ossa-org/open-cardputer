//! The test build. A computer sends keys over the USB serial line, one command a line, and asks
//! for the picture of the screen. Nothing else crosses: no key, no token, no Wi-Fi password, and
//! the screen where a password is typed is answered with a grey picture. `scripts/probe.py` is the
//! other end.
//!
//! A frame is `MAGIC`, the width and the height as `u16`, the length of the payload as `u32`, the
//! payload, and the CRC-32 of the payload as `u32`, all little-endian. The payload is runs of
//! equal pixels: a count of 1 to 255 as one byte, then the pixel as `u16`.

use open_cardputer_face::{HEIGHT, Key, WIDTH};

/// A text that is in the image of the test build and in no other. `scripts/check-no-probe.sh`
/// looks for it in the images.
pub const MARKER: &str = "open-cardputer-probe";
pub const MAGIC: &[u8; 8] = b"OCPROBE1";
pub const MAX_TEXT: usize = 64;
pub const LOCKED_PIXEL: u16 = 0x2104;
const PIECE: usize = 192;

/// What the computer can ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Ping,
    Shot,
    Mem,
    Key(Key),
    Type(String),
    Tls { host: String, port: u16 },
}

/// Reads one line of the computer. The error is a short word for the answer.
pub fn parse(line: &str) -> Result<Command, &'static str> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    match (word, rest) {
        ("ping", "") => Ok(Command::Ping),
        ("shot", "") => Ok(Command::Shot),
        ("mem", "") => Ok(Command::Mem),
        ("key", name) => key(name).map(Command::Key).ok_or("key"),
        ("type", text) if !text.is_empty() => {
            if text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
                Err("text")
            } else {
                Ok(Command::Type(text.to_owned()))
            }
        }
        ("tls", target) => address(target).map(|(host, port)| Command::Tls { host, port }),
        _ => Err("command"),
    }
}

fn address(target: &str) -> Result<(String, u16), &'static str> {
    let (host, port) = target.rsplit_once(':').ok_or("address")?;
    let port = port.parse::<u16>().ok().filter(|port| *port != 0);
    let name = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    match (name, port) {
        (true, Some(port)) => Ok((host.to_owned(), port)),
        _ => Err("address"),
    }
}

/// What the screen thread knows about the parts it owns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Health {
    /// The last reading of the battery pin.
    pub millivolts: Option<u32>,
    /// The longest round of the loop. A key that is shorter than this can be missed on a keyboard
    /// that has no queue of its own.
    pub longest_ms: u64,
}

/// The answer to `mem`: the line of memory, whether Wi-Fi is up, the battery and the longest round
/// of the loop. Public numbers only.
pub fn memory(line: &str, wifi: bool, health: Health, failed: &[&str]) -> String {
    let wifi = if wifi { "up" } else { "down" };
    let battery = health.millivolts.unwrap_or(0);
    format!(
        "ok {line} wifi={wifi} battery={battery}mV loop={}ms {}\n",
        health.longest_ms,
        failed_list(failed)
    )
}

/// The answer to `tls`: the SHA-256 of the leaf certificate of that connection in hex, whether the
/// chain was trusted, and the memory while the connection was open. All of it is public.
pub fn certificate(hash: &[u8; 32], trusted: bool, line: &str) -> String {
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    let trust = if trusted { "trusted" } else { "untrusted" };
    format!("ok tls {hex} {trust} {line}\n")
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "ok" => Key::Ok,
        "tab" => Key::Tab,
        "esc" => Key::Esc,
        "del" => Key::Del,
        _ => return None,
    })
}

/// Whether the picture of this screen may leave. The screen where a password is typed may not.
pub fn may_show(screen: &str) -> bool {
    screen != "password"
}

fn crc32(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

fn runs(pixels: impl Iterator<Item = u16>) -> impl Iterator<Item = (u8, u16)> {
    let mut pixels = pixels.peekable();
    std::iter::from_fn(move || {
        let first = pixels.next()?;
        let mut count = 1;
        while count < u8::MAX && pixels.next_if_eq(&first).is_some() {
            count += 1;
        }
        Some((count, first))
    })
}

/// Gives the frame of a picture of `WIDTH` by `HEIGHT` pixels to `sink` in pieces, so that no
/// second buffer is needed. A picture of another size is not sent.
pub fn encode(pixels: &[u16], sink: impl FnMut(&[u8])) -> bool {
    if pixels.len() != WIDTH * HEIGHT {
        return false;
    }
    send(pixels.iter().copied(), sink);
    true
}

fn send(pixels: impl Iterator<Item = u16> + Clone, mut sink: impl FnMut(&[u8])) {
    let length = runs(pixels.clone()).count() * 3;
    sink(MAGIC);
    sink(&(WIDTH as u16).to_le_bytes());
    sink(&(HEIGHT as u16).to_le_bytes());
    sink(&(length as u32).to_le_bytes());
    let mut crc = 0;
    let mut piece = Vec::with_capacity(PIECE);
    for (count, pixel) in runs(pixels) {
        piece.push(count);
        piece.extend_from_slice(&pixel.to_le_bytes());
        if piece.len() + 3 > PIECE {
            crc = crc32(crc, &piece);
            sink(&piece);
            piece.clear();
        }
    }
    crc = crc32(crc, &piece);
    sink(&piece);
    sink(&crc.to_le_bytes());
}

/// Whether a password was typed over the line, so that the firmware does not keep it. The device
/// answers to its keys and to the line the same way, but a password that came over the line is
/// joined once and never stored.
#[derive(Debug, Default)]
pub struct Typed(bool);

impl Typed {
    /// Text was typed over the line while this screen showed.
    pub fn typed(&mut self, screen: &str) {
        if !may_show(screen) {
            self.0 = true;
        }
    }

    /// Whether the password of a join may be kept.
    pub fn may_keep(&self) -> bool {
        !self.0
    }

    /// Call after the wishes were granted: leaving the password screen ends the typing.
    pub fn settle(&mut self, screen: &str) {
        if may_show(screen) {
            self.0 = false;
        }
    }
}

/// The picture that stands for a screen that must not leave. It is never held as a whole: the
/// device has no free block of that size.
pub fn locked(sink: impl FnMut(&[u8])) {
    send(std::iter::repeat_n(LOCKED_PIXEL, WIDTH * HEIGHT), sink);
}

/// What a command is answered with, before the frame of a picture.
pub fn hello(failed: &[&str]) -> String {
    format!("ok {MARKER} {WIDTH}x{HEIGHT} {}\n", failed_list(failed))
}

/// `failed=none`, or `failed=` with the names of the parts that did not start.
pub fn failed_list(failed: &[&str]) -> String {
    if failed.is_empty() {
        "failed=none".to_owned()
    } else {
        format!("failed={}", failed.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_takes_a_host_and_a_port() {
        assert_eq!(
            parse("tls home.local:8443"),
            Ok(Command::Tls {
                host: "home.local".to_owned(),
                port: 8443
            })
        );
        for bad in [
            "tls",
            "tls host",
            "tls host:0",
            "tls host:70000",
            "tls :1",
            "tls a b:1",
            "tls h/x:1",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_answer_to_tls_is_the_hash_the_trust_and_the_memory() {
        let line = "mem free=1 largest=2 lowest=3";
        assert_eq!(
            certificate(&[0xAB; 32], false, line),
            format!("ok tls {} untrusted {line}\n", "ab".repeat(32))
        );
        assert!(certificate(&[0; 32], true, line).contains(" trusted mem "));
    }

    #[test]
    fn a_password_typed_over_the_line_is_not_kept_until_the_screen_is_left() {
        let mut typed = Typed::default();
        assert!(typed.may_keep());
        typed.typed("room");
        assert!(typed.may_keep());
        typed.typed("password");
        assert!(!typed.may_keep());
        typed.settle("password");
        assert!(!typed.may_keep());
        typed.settle("networks");
        assert!(typed.may_keep());
    }

    #[test]
    fn mem_is_asked_alone_and_answers_with_wifi() {
        assert_eq!(parse("mem"), Ok(Command::Mem));
        assert!(parse("mem 1").is_err());
        assert_eq!(
            memory(
                "mem free=1",
                true,
                Health {
                    millivolts: Some(2050),
                    longest_ms: 40
                },
                &[]
            ),
            "ok mem free=1 wifi=up battery=2050mV loop=40ms failed=none\n"
        );
        assert_eq!(
            memory("mem free=1", false, Health::default(), &["keys", "lcd"]),
            "ok mem free=1 wifi=down battery=0mV loop=0ms failed=keys,lcd\n"
        );
    }

    fn frame(pixels: &[u16]) -> Vec<u8> {
        let mut out = Vec::new();
        assert!(encode(pixels, |piece| out.extend_from_slice(piece)));
        out
    }

    fn decode(bytes: &[u8]) -> Option<Vec<u16>> {
        let rest = bytes.strip_prefix(MAGIC)?;
        let width = u16::from_le_bytes([rest[0], rest[1]]) as usize;
        let height = u16::from_le_bytes([rest[2], rest[3]]) as usize;
        let length = u32::from_le_bytes(rest[4..8].try_into().ok()?) as usize;
        let payload = &rest[8..8 + length];
        let crc = u32::from_le_bytes(rest[8 + length..12 + length].try_into().ok()?);
        assert_eq!(crc, crc32(0, payload));
        assert_eq!(rest.len(), 12 + length);
        let mut out = Vec::new();
        for run in payload.chunks(3) {
            let pixel = u16::from_le_bytes([run[1], run[2]]);
            out.extend(std::iter::repeat_n(pixel, usize::from(run[0])));
        }
        (out.len() == width * height).then_some(out)
    }

    fn picture() -> Vec<u16> {
        (0..WIDTH * HEIGHT)
            .map(|i| match (i % WIDTH, i / WIDTH) {
                (x, y) if x < 100 && y < 20 => 0xF800,
                (x, y) if (x * 7 + y * 13) % 11 == 0 => 0x07E0 ^ (x as u16),
                _ => 0x0000,
            })
            .collect()
    }

    #[test]
    fn crc32_is_the_one_of_zip() {
        assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(crc32(0, b"1234"), b"56789"), 0xCBF4_3926);
        assert_eq!(crc32(0, b""), 0);
    }

    #[test]
    fn a_picture_survives_the_trip() {
        let pixels = picture();
        assert_eq!(decode(&frame(&pixels)), Some(pixels));
    }

    #[test]
    fn long_runs_are_cut_at_255_and_a_flat_screen_is_small() {
        let flat = vec![0x1234u16; WIDTH * HEIGHT];
        let bytes = frame(&flat);
        assert_eq!(decode(&bytes), Some(flat));
        assert_eq!(bytes.len(), 16 + 3 * (WIDTH * HEIGHT).div_ceil(255) + 4);
    }

    #[test]
    fn the_worst_picture_still_fits_in_the_frame_the_tool_expects() {
        let worst: Vec<u16> = (0..WIDTH * HEIGHT).map(|i| i as u16).collect();
        let bytes = frame(&worst);
        assert_eq!(bytes.len(), 16 + 3 * WIDTH * HEIGHT + 4);
        assert_eq!(decode(&bytes), Some(worst));
    }

    #[test]
    fn a_picture_of_the_wrong_size_is_not_sent() {
        let mut out = Vec::new();
        assert!(!encode(&[0; 10], |piece| out.extend_from_slice(piece)));
        assert!(out.is_empty());
    }

    #[test]
    fn the_stored_frame_is_what_the_encoder_makes_and_the_tool_reads() {
        let stored = include_bytes!("../tests/data/probe-frame.bin");
        let mut pixels = vec![0u16; WIDTH * HEIGHT];
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (i % WIDTH, i / WIDTH);
            *pixel = if y < 10 {
                0xF800
            } else if x < 8 {
                0x001F
            } else if (x + y) % 17 == 0 {
                0xFFFF
            } else {
                0
            };
        }
        assert_eq!(frame(&pixels), stored.as_slice());
    }

    #[test]
    fn the_locked_picture_is_grey_all_over() {
        let mut out = Vec::new();
        locked(|piece| out.extend_from_slice(piece));
        let pixels = decode(&out).unwrap();
        assert!(pixels.iter().all(|p| *p == LOCKED_PIXEL));
    }

    #[test]
    fn only_the_password_screen_stays_in() {
        assert!(!may_show("password"));
        for screen in ["home", "code", "networks", "search", "lost", "joining"] {
            assert!(may_show(screen), "{screen}");
        }
    }

    #[test]
    fn commands_are_read() {
        assert_eq!(parse("ping\n"), Ok(Command::Ping));
        assert_eq!(parse("shot\r\n"), Ok(Command::Shot));
        assert_eq!(parse("key up"), Ok(Command::Key(Key::Up)));
        assert_eq!(parse("key ok"), Ok(Command::Key(Key::Ok)));
        assert_eq!(parse("key esc"), Ok(Command::Key(Key::Esc)));
        assert_eq!(parse("type Dom 5"), Ok(Command::Type("Dom 5".into())));
    }

    #[test]
    fn nothing_else_is_a_command() {
        for line in [
            "",
            "ping now",
            "key",
            "key sideways",
            "type",
            "type a\u{7}b",
            "wifi",
            "dump keys",
            "get password",
        ] {
            assert!(parse(line).is_err(), "{line:?}");
        }
        assert_eq!(parse(&format!("type {}", "x".repeat(65))), Err("text"));
        assert!(parse(&format!("type {}", "x".repeat(64))).is_ok());
    }

    #[test]
    fn the_hello_names_the_marker_and_the_size() {
        assert_eq!(hello(&[]), "ok open-cardputer-probe 240x135 failed=none\n");
        assert_eq!(
            hello(&["lcd"]),
            "ok open-cardputer-probe 240x135 failed=lcd\n"
        );
    }
}
