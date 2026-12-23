//! A small HTTP/1.1 client over one connection: keep-alive, chunked answers, a limit for every
//! length, and a time limit for every wait. It knows nothing of the portal.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use crate::ports::{Clock, Connection};

const HEAD: usize = 8 * 1024;
const LINE: usize = 512;
const SIZE_LINE: usize = 64;
const BUFFER: usize = 1024;
const SLICE: u64 = 1000;

/// Why a request did not come to its end. It never carries a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fail {
    Closed,
    Unsent,
    Timeout,
    Stopped,
    Broken(&'static str),
    Long,
}

impl From<io::Error> for Fail {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Self::Timeout,
            _ => Self::Closed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    None,
    Length(u64),
    Chunked(u64),
    Close,
    Done,
}

/// One request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Request<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub token: Option<&'a str>,
    pub body: Option<&'a str>,
}

/// A connection that speaks HTTP/1.1.
pub(crate) struct Http {
    conn: Box<dyn Connection>,
    clock: Arc<dyn Clock>,
    stop: Arc<AtomicBool>,
    buffer: Vec<u8>,
    at: usize,
    end: usize,
    body: Body,
    close: bool,
    deadline: Option<u64>,
    idle: Option<u64>,
    watch: Option<(Arc<AtomicU32>, u64)>,
}

impl std::fmt::Debug for Http {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Http")
    }
}

impl Http {
    pub fn new(conn: Box<dyn Connection>, clock: Arc<dyn Clock>, stop: Arc<AtomicBool>) -> Self {
        Self {
            conn,
            clock,
            stop,
            buffer: vec![0; BUFFER],
            at: 0,
            end: 0,
            body: Body::Done,
            close: false,
            deadline: None,
            idle: None,
            watch: None,
        }
    }

    pub fn leaf(&self) -> [u8; 32] {
        self.conn.leaf()
    }

    pub fn trusted(&self) -> bool {
        self.conn.trusted()
    }

    /// Whether another request may go on this connection.
    pub fn reusable(&self) -> bool {
        !self.close && self.body == Body::Done
    }

    /// Everything that follows must end within this many milliseconds.
    pub fn within(&mut self, milliseconds: u64) {
        self.deadline = Some(self.clock.now() + milliseconds);
        self.idle = None;
    }

    /// Every wait may take this many milliseconds, with no end to the whole.
    pub fn quiet(&mut self, milliseconds: u64) {
        self.idle = Some(milliseconds);
        self.deadline = Some(self.clock.now() + milliseconds);
    }

    /// Ends every wait as soon as `epoch` is no longer `mine`.
    pub fn watch(&mut self, epoch: Arc<AtomicU32>, mine: u64) {
        self.watch = Some((epoch, mine));
    }

    fn fill(&mut self) -> Result<(), Fail> {
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(Fail::Stopped);
            }
            if let Some((epoch, mine)) = &self.watch
                && u64::from(epoch.load(Ordering::SeqCst)) != *mine
            {
                return Err(Fail::Stopped);
            }
            let left = match self.deadline {
                Some(at) => at.saturating_sub(self.clock.now()),
                None => SLICE,
            };
            if left == 0 {
                return Err(Fail::Timeout);
            }
            let real = (left.min(SLICE) / self.clock.speed()).max(1);
            self.conn.limit(Duration::from_millis(real))?;
            match self.conn.read(&mut self.buffer) {
                Ok(0) => return Err(Fail::Closed),
                Ok(count) => {
                    self.at = 0;
                    self.end = count;
                    if let Some(idle) = self.idle {
                        self.deadline = Some(self.clock.now() + idle);
                    }
                    return Ok(());
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn byte(&mut self) -> Result<u8, Fail> {
        if self.at == self.end {
            self.fill()?;
        }
        let byte = self.buffer[self.at];
        self.at += 1;
        Ok(byte)
    }

    fn line(&mut self, most: usize) -> Result<Vec<u8>, Fail> {
        let mut line = Vec::new();
        loop {
            match self.byte()? {
                b'\n' => {
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }
                    return Ok(line);
                }
                byte if line.len() < most => line.push(byte),
                _ => return Err(Fail::Long),
            }
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Fail> {
        let left = match self.deadline {
            Some(at) => at.saturating_sub(self.clock.now()).max(1),
            None => SLICE,
        };
        let real = (left.min(SLICE) / self.clock.speed()).max(1);
        self.conn.limit(Duration::from_millis(real))?;
        self.conn.write_all(bytes)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Sends a request and reads the head of the answer. The status comes back, and the body waits
    /// to be read. Nothing is sent on a connection that has not finished the answer before.
    pub fn send(&mut self, host: &str, request: &Request<'_>) -> Result<u16, Fail> {
        if !self.reusable() {
            return Err(Fail::Closed);
        }
        let mut text = format!(
            "{} {} HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\n",
            request.method, request.path
        );
        if let Some(token) = request.token {
            text.push_str("Authorization: Bearer ");
            text.push_str(token);
            text.push_str("\r\n");
        }
        if let Some(body) = request.body {
            text.push_str("Content-Type: application/json\r\n");
            text.push_str(&format!("Content-Length: {}\r\n", body.len()));
        } else if request.method != "GET" {
            text.push_str("Content-Length: 0\r\n");
        }
        text.push_str("\r\n");
        if let Some(body) = request.body {
            text.push_str(body);
        }
        self.body = Body::None;
        if self.write(text.as_bytes()).is_err() {
            self.close = true;
            return Err(Fail::Unsent);
        }
        let result = self.head();
        if result.is_err() {
            self.close = true;
        }
        result
    }

    fn head(&mut self) -> Result<u16, Fail> {
        let status = loop {
            let line = self.line(LINE)?;
            let text = std::str::from_utf8(&line).map_err(|_| Fail::Broken("status"))?;
            let mut parts = text.split(' ');
            if !parts.next().is_some_and(|v| v.starts_with("HTTP/1.")) {
                return Err(Fail::Broken("status"));
            }
            let code: u16 = parts
                .next()
                .and_then(|code| code.parse().ok())
                .ok_or(Fail::Broken("status"))?;
            if code == 100 {
                while !self.line(LINE)?.is_empty() {}
                continue;
            }
            break code;
        };
        let mut length = None;
        let mut chunked = false;
        let mut used = 0;
        loop {
            let line = self.line(LINE)?;
            used += line.len() + 2;
            if used > HEAD {
                return Err(Fail::Long);
            }
            if line.is_empty() {
                break;
            }
            let Ok(text) = std::str::from_utf8(&line) else {
                continue;
            };
            let Some((name, value)) = text.split_once(':') else {
                return Err(Fail::Broken("header"));
            };
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                length = Some(value.parse::<u64>().map_err(|_| Fail::Broken("length"))?);
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                chunked = value.to_ascii_lowercase().contains("chunked");
            } else if name.eq_ignore_ascii_case("connection")
                && value.to_ascii_lowercase().contains("close")
            {
                self.close = true;
            }
        }
        self.body = if status == 204 || status == 304 || status < 200 {
            Body::Done
        } else if chunked {
            Body::Chunked(0)
        } else if let Some(length) = length {
            if length == 0 {
                Body::Done
            } else {
                Body::Length(length)
            }
        } else {
            self.close = true;
            Body::Close
        };
        Ok(status)
    }

    fn body_byte_budget(&mut self, want: usize) -> Result<usize, Fail> {
        loop {
            match self.body {
                Body::Done | Body::None => return Ok(0),
                Body::Length(left) => return Ok(want.min(usize::try_from(left).unwrap_or(want))),
                Body::Close => return Ok(want),
                Body::Chunked(0) => {
                    let line = self.line(SIZE_LINE)?;
                    let text = std::str::from_utf8(&line).map_err(|_| Fail::Broken("chunk"))?;
                    let size = text.split(';').next().unwrap_or("").trim();
                    let size = u64::from_str_radix(size, 16).map_err(|_| Fail::Broken("chunk"))?;
                    if size == 0 {
                        let mut used = 0;
                        loop {
                            let line = self.line(LINE)?;
                            used += line.len() + 2;
                            if line.is_empty() {
                                break;
                            }
                            if used > HEAD {
                                return Err(Fail::Long);
                            }
                        }
                        self.body = Body::Done;
                    } else {
                        self.body = Body::Chunked(size);
                    }
                }
                Body::Chunked(left) => {
                    return Ok(want.min(usize::try_from(left).unwrap_or(want)));
                }
            }
        }
    }

    pub fn read_body(&mut self, out: &mut [u8]) -> Result<usize, Fail> {
        if out.is_empty() {
            return Ok(0);
        }
        let allowed = self.body_byte_budget(out.len())?;
        if allowed == 0 {
            return Ok(0);
        }
        if self.at == self.end {
            match self.fill() {
                Ok(()) => {}
                Err(Fail::Closed) if self.body == Body::Close => {
                    self.body = Body::Done;
                    return Ok(0);
                }
                Err(fail) => {
                    self.close = true;
                    return Err(fail);
                }
            }
        }
        let count = allowed.min(self.end - self.at);
        out[..count].copy_from_slice(&self.buffer[self.at..self.at + count]);
        self.at += count;
        match &mut self.body {
            Body::Length(left) => {
                *left -= count as u64;
                if *left == 0 {
                    self.body = Body::Done;
                }
            }
            Body::Chunked(left) => {
                *left -= count as u64;
                if *left == 0 {
                    let end = self.line(2).inspect_err(|_| {
                        self.close = true;
                    })?;
                    if !end.is_empty() {
                        self.close = true;
                        return Err(Fail::Broken("chunk"));
                    }
                    self.body = Body::Chunked(0);
                }
            }
            _ => {}
        }
        Ok(count)
    }

    /// The rest of the body as bytes, at most `most` of them. A longer body is a failure.
    pub fn text(&mut self, most: usize) -> Result<Vec<u8>, Fail> {
        let mut all = Vec::new();
        let mut piece = [0u8; 256];
        loop {
            let count = self.read_body(&mut piece)?;
            if count == 0 {
                return Ok(all);
            }
            if all.len() + count > most {
                self.close = true;
                return Err(Fail::Long);
            }
            all.extend_from_slice(&piece[..count]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripted::{End, http};

    const GET: Request<'static> = Request {
        method: "GET",
        path: "/",
        token: None,
        body: None,
    };

    fn answer(head: &str, body: &[u8]) -> Vec<u8> {
        [head.as_bytes(), b"\r\n\r\n", body].concat()
    }

    #[test]
    fn a_body_with_a_length_is_read_in_small_pieces() {
        let bytes = answer("HTTP/1.1 200 OK\r\nContent-Length: 11", b"hello world");
        let mut http = http(&bytes, 3, End::Close);
        http.within(5000);
        assert_eq!(http.send("h", &GET).unwrap(), 200);
        assert_eq!(http.text(100).unwrap(), b"hello world");
        assert!(http.reusable());
    }

    #[test]
    fn a_chunked_body_is_joined_and_a_connection_is_kept() {
        let bytes = answer(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked",
            b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
        );
        let mut http = http(&bytes, 2, End::Silence);
        http.within(5000);
        assert_eq!(http.send("h", &GET).unwrap(), 200);
        assert_eq!(http.text(100).unwrap(), b"hello world");
        assert!(http.reusable());
    }

    #[test]
    fn a_body_that_is_longer_than_allowed_fails_and_closes_the_connection() {
        let bytes = answer("HTTP/1.1 200 OK\r\nContent-Length: 20", &[b'a'; 20]);
        let mut http = http(&bytes, 4, End::Close);
        http.within(5000);
        http.send("h", &GET).unwrap();
        assert_eq!(http.text(10), Err(Fail::Long));
        assert!(!http.reusable());
    }

    #[test]
    fn a_body_to_the_end_of_the_connection_is_read_until_it_closes() {
        let bytes = answer("HTTP/1.1 200 OK", b"all of it");
        let mut http = http(&bytes, 4, End::Close);
        http.within(5000);
        http.send("h", &GET).unwrap();
        assert_eq!(http.text(100).unwrap(), b"all of it");
        assert!(!http.reusable());
    }

    #[test]
    fn a_broken_status_line_is_broken_and_nothing_more_goes_out() {
        let mut http = http(b"NOPE 200\r\n\r\n", 5, End::Close);
        http.within(5000);
        assert_eq!(http.send("h", &GET), Err(Fail::Broken("status")));
        assert_eq!(http.send("h", &GET), Err(Fail::Closed));
    }

    #[test]
    fn a_head_that_never_ends_is_too_long() {
        let mut bytes = b"HTTP/1.1 200 OK\r\n".to_vec();
        for _ in 0..400 {
            bytes.extend_from_slice(
                b"X-Filler: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n",
            );
        }
        let mut http = http(&bytes, 100, End::Silence);
        http.within(5000);
        assert_eq!(http.send("h", &GET), Err(Fail::Long));
    }

    #[test]
    fn a_line_without_an_end_is_too_long() {
        let mut bytes = b"HTTP/1.1 200 OK\r\nX: ".to_vec();
        bytes.extend(std::iter::repeat_n(b'a', 100_000));
        let mut http = http(&bytes, 1000, End::Silence);
        http.within(5000);
        assert_eq!(http.send("h", &GET), Err(Fail::Long));
    }

    #[test]
    fn a_chunk_size_that_is_not_a_number_is_broken() {
        let bytes = answer(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked",
            b"zz\r\nhello\r\n",
        );
        let mut http = http(&bytes, 4, End::Silence);
        http.within(5000);
        http.send("h", &GET).unwrap();
        assert!(matches!(http.text(100), Err(Fail::Broken(_))));
    }

    #[test]
    fn a_silent_server_ends_at_the_time_limit() {
        let mut http = http(
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc",
            100,
            End::Silence,
        );
        http.within(1000);
        http.send("h", &GET).unwrap();
        assert_eq!(http.text(100), Err(Fail::Timeout));
    }

    #[test]
    fn a_connection_that_closes_in_the_middle_of_a_body_is_closed() {
        let mut http = http(
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc",
            100,
            End::Close,
        );
        http.within(1000);
        http.send("h", &GET).unwrap();
        assert_eq!(http.text(100), Err(Fail::Closed));
    }

    #[test]
    fn a_stop_ends_a_wait() {
        let stop = Arc::new(AtomicBool::new(true));
        let script = crate::scripted::Script::new(Vec::new(), 1, End::Silence);
        let mut http = Http::new(
            Box::new(script),
            Arc::new(crate::scripted::Ticking::default()),
            stop,
        );
        assert_eq!(http.send("h", &GET), Err(Fail::Stopped));
    }

    #[test]
    fn a_request_carries_the_token_and_the_length_of_its_body() {
        let script =
            crate::scripted::Script::new(answer("HTTP/1.1 204 No Content", b""), 100, End::Silence);
        let written = Arc::clone(&script.written);
        let mut http = Http::new(
            Box::new(script),
            Arc::new(crate::scripted::Ticking::default()),
            Arc::new(AtomicBool::new(false)),
        );
        http.within(1000);
        let request = Request {
            method: "POST",
            path: "/api/act",
            token: Some("abc"),
            body: Some("{}"),
        };
        assert_eq!(http.send("h", &request).unwrap(), 204);
        let text = String::from_utf8(written.lock().unwrap().clone()).unwrap();
        assert!(text.starts_with("POST /api/act HTTP/1.1\r\n"));
        assert!(text.contains("Authorization: Bearer abc\r\n"));
        assert!(text.contains("Content-Length: 2\r\n"));
        assert!(text.ends_with("\r\n\r\n{}"));
    }
}
