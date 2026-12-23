//! The stream of `/api/changes`: server-sent events read byte by byte from the body. The first
//! event holds all things in one line that may be larger than the memory, so it is never held as
//! a whole: its array is split into one thing at a time, and serde reads each one byte by byte from
//! the body into what the face needs, so not even one thing is held as text. A thing that is too
//! long, a thing that does not read, and things beyond the most that fit are skipped, and the rest
//! goes on.

use std::io;

use open_cardputer_face::Told;
use serde::Deserialize;

use crate::http::{Fail, Http};

/// The longest thing that is read, in bytes of its JSON. It costs time and not memory.
pub(crate) const THING: usize = 32 * 1024;
/// The most things that are taken from one list.
pub(crate) const THINGS: usize = 300;
const NAME: usize = 32;
const FIELD: usize = 256;
const GONE: usize = 1024;

/// Where the events go.
pub(crate) trait Sink {
    fn begin(&mut self) -> Result<(), Fail>;
    fn item(&mut self, told: Told) -> Result<(), Fail>;
    fn end(&mut self) -> Result<(), Fail>;
    fn abort(&mut self);
    fn thing(&mut self, told: Told) -> Result<(), Fail>;
    fn gone(&mut self, plugin: String, thing: String) -> Result<(), Fail>;
}

/// The bytes of a body, one at a time.
pub(crate) trait Source {
    fn next(&mut self) -> Result<u8, Fail>;
}

/// A body of a connection with a small buffer of its own.
pub(crate) struct Body<'a> {
    http: &'a mut Http,
    buffer: [u8; 256],
    at: usize,
    end: usize,
}

impl<'a> Body<'a> {
    pub fn new(http: &'a mut Http) -> Self {
        Self {
            http,
            buffer: [0; 256],
            at: 0,
            end: 0,
        }
    }
}

impl Source for Body<'_> {
    fn next(&mut self) -> Result<u8, Fail> {
        if self.at == self.end {
            let count = self.http.read_body(&mut self.buffer)?;
            if count == 0 {
                return Err(Fail::Closed);
            }
            self.at = 0;
            self.end = count;
        }
        self.at += 1;
        Ok(self.buffer[self.at - 1])
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Piece {
    Nothing,
    Element,
    Skipped,
}

/// Cuts a JSON array into its elements, as bytes, with the most that one element may have.
#[derive(Debug)]
pub(crate) struct Splitter {
    pub started: bool,
    depth: u32,
    quoted: bool,
    escaped: bool,
    any: bool,
    over: bool,
    pub finished: bool,
    pub buffer: Vec<u8>,
    keep: bool,
    size: usize,
    most: usize,
}

impl Splitter {
    pub fn new(most: usize) -> Self {
        Self {
            started: false,
            depth: 0,
            quoted: false,
            escaped: false,
            any: false,
            over: false,
            finished: false,
            buffer: Vec::new(),
            keep: true,
            size: 0,
            most,
        }
    }

    /// A splitter that holds no text of an element: it only tells where one ends.
    fn counting(most: usize) -> Self {
        Self {
            keep: false,
            ..Self::new(most)
        }
    }

    fn done(&mut self) -> Piece {
        self.any = false;
        if std::mem::take(&mut self.over) {
            self.buffer.clear();
            Piece::Skipped
        } else {
            Piece::Element
        }
    }

    fn feed(&mut self, byte: u8) -> Result<Piece, Fail> {
        if !self.started {
            return match byte {
                b' ' | b'\t' | b'\r' | b'\n' => Ok(Piece::Nothing),
                b'[' => {
                    self.started = true;
                    Ok(Piece::Nothing)
                }
                _ => Err(Fail::Broken("list")),
            };
        }
        if self.depth == 0 && !self.quoted {
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' | b',' | b']' => {
                    if byte == b']' {
                        self.finished = true;
                    }
                    return Ok(if self.any {
                        self.done()
                    } else {
                        Piece::Nothing
                    });
                }
                _ => {
                    if !self.any {
                        self.any = true;
                        self.size = 0;
                        self.buffer.clear();
                    }
                }
            }
        }
        if self.keep && self.buffer.len() < self.most {
            self.buffer.push(byte);
        } else if !self.keep && self.size < self.most {
            self.size += 1;
        } else {
            self.over = true;
        }
        if self.quoted {
            if self.escaped {
                self.escaped = false;
            } else if byte == b'\\' {
                self.escaped = true;
            } else if byte == b'"' {
                self.quoted = false;
            }
            return Ok(Piece::Nothing);
        }
        match byte {
            b'"' => self.quoted = true,
            b'{' | b'[' => self.depth += 1,
            b'}' | b']' => {
                self.depth = self.depth.saturating_sub(1);
                if self.depth == 0 {
                    return Ok(self.done());
                }
            }
            _ => {}
        }
        Ok(Piece::Nothing)
    }
}

#[derive(Deserialize)]
struct Gone {
    plugin: String,
    thing: String,
}

enum Kind {
    Nothing,
    Things,
    Thing,
    Gone,
    Reload,
}

fn skip_line(source: &mut dyn Source) -> Result<(), Fail> {
    while source.next()? != b'\n' {}
    Ok(())
}

fn short_line(source: &mut dyn Source, most: usize) -> Result<Option<Vec<u8>>, Fail> {
    let mut line = Vec::new();
    let mut over = false;
    loop {
        match source.next()? {
            b'\n' => break,
            b'\r' => {}
            byte if line.len() < most => line.push(byte),
            _ => over = true,
        }
    }
    Ok((!over).then_some(line))
}

/// The bytes of one element of the list, for serde. It feeds each one to the splitter and ends
/// where the element ends.
struct Element<'a> {
    source: &'a mut dyn Source,
    splitter: &'a mut Splitter,
    first: Option<u8>,
    done: Option<Piece>,
    fail: Option<Fail>,
}

impl Element<'_> {
    fn step(&mut self, byte: u8) -> io::Result<()> {
        if byte == b'\n' {
            self.fail = Some(Fail::Broken("list"));
            return Err(io::Error::other("line"));
        }
        match self.splitter.feed(byte) {
            Ok(Piece::Nothing) if self.splitter.over => Err(io::Error::other("long")),
            Ok(Piece::Nothing) => Ok(()),
            Ok(piece) => {
                self.done = Some(piece);
                Ok(())
            }
            Err(fail) => {
                self.fail = Some(fail);
                Err(io::Error::other("list"))
            }
        }
    }

    /// Reads on, with no regard to the text, up to the end of the element.
    fn finish(&mut self) -> Result<Piece, Fail> {
        loop {
            if let Some(piece) = self.done.take() {
                return Ok(piece);
            }
            if let Some(fail) = self.fail.take() {
                return Err(fail);
            }
            let byte = self.source.next()?;
            let _ = self.step(byte);
        }
    }
}

impl io::Read for Element<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.done.is_some() {
            return Ok(0);
        }
        if let Some(byte) = self.first.take() {
            out[0] = byte;
            return Ok(1);
        }
        let byte = match self.source.next() {
            Ok(byte) => byte,
            Err(fail) => {
                self.fail = Some(fail);
                return Err(io::Error::other("source"));
            }
        };
        self.step(byte)?;
        if self.done.is_some() && byte != b'}' {
            return Ok(0);
        }
        out[0] = byte;
        Ok(1)
    }
}

/// The bytes of one line, for serde.
struct Line<'a> {
    source: &'a mut dyn Source,
    left: usize,
    ended: bool,
    fail: Option<Fail>,
}

impl io::Read for Line<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.ended {
            return Ok(0);
        }
        match self.source.next() {
            Ok(b'\n') => {
                self.ended = true;
                Ok(0)
            }
            Ok(_) if self.left == 0 => Err(io::Error::other("long")),
            Ok(byte) => {
                self.left -= 1;
                out[0] = byte;
                Ok(1)
            }
            Err(fail) => {
                self.fail = Some(fail);
                Err(io::Error::other("source"))
            }
        }
    }
}

/// Reads the rest of a line as one thing, byte by byte, and goes on to the end of the line.
fn told_line(source: &mut dyn Source) -> Result<Option<Told>, Fail> {
    let mut line = Line {
        source,
        left: THING,
        ended: false,
        fail: None,
    };
    let told = serde_json::from_reader::<_, Told>(&mut line).ok();
    if let Some(fail) = line.fail.take() {
        return Err(fail);
    }
    if !line.ended {
        skip_line(line.source)?;
    }
    Ok(told)
}

fn things(source: &mut dyn Source, sink: &mut dyn Sink) -> Result<(), Fail> {
    let mut splitter = Splitter::counting(THING);
    let mut taken = 0;
    let mut begun = false;
    let result = loop {
        let byte = match source.next() {
            Ok(byte) => byte,
            Err(fail) => break Err(fail),
        };
        if byte == b'\n' {
            break if splitter.finished {
                Ok(())
            } else {
                Err(Fail::Broken("list"))
            };
        }
        if splitter.finished {
            continue;
        }
        let began = splitter.any;
        if let Err(fail) = splitter.feed(byte) {
            break Err(fail);
        }
        if !begun && splitter.started {
            begun = true;
            if let Err(fail) = sink.begin() {
                break Err(fail);
            }
        }
        if began || !splitter.any {
            continue;
        }
        let mut element = Element {
            source,
            splitter: &mut splitter,
            first: Some(byte),
            done: None,
            fail: None,
        };
        let told = if taken < THINGS {
            serde_json::from_reader::<_, Told>(&mut element).ok()
        } else {
            None
        };
        let ended = element.finish();
        if let Err(fail) = ended {
            break Err(fail);
        }
        if let (Some(told), Ok(Piece::Element)) = (told, ended) {
            taken += 1;
            if let Err(fail) = sink.item(told) {
                break Err(fail);
            }
        }
    };
    match result {
        Ok(()) => sink.end(),
        Err(fail) => {
            if begun {
                sink.abort();
            }
            Err(fail)
        }
    }
}

/// Reads events until the body ends or fails, and gives them to the sink. It always ends with a
/// failure, because a stream has no end but its end.
pub(crate) fn follow(source: &mut dyn Source, sink: &mut dyn Sink) -> Fail {
    match read(source, sink) {
        Err(fail) => fail,
        Ok(never) => match never {},
    }
}

fn read(source: &mut dyn Source, sink: &mut dyn Sink) -> Result<std::convert::Infallible, Fail> {
    let mut kind = Kind::Nothing;
    loop {
        let first = source.next()?;
        match first {
            b'\n' => {
                kind = Kind::Nothing;
                continue;
            }
            b'\r' => continue,
            b':' => {
                skip_line(source)?;
                continue;
            }
            _ => {}
        }
        let mut name = Vec::with_capacity(8);
        name.push(first);
        let mut seen = 1;
        let valued = loop {
            match source.next()? {
                b':' => break true,
                b'\n' => break false,
                b'\r' => {}
                byte if name.len() < 16 => name.push(byte),
                _ => {}
            }
            seen += 1;
            if seen > FIELD {
                return Err(Fail::Long);
            }
        };
        if !valued {
            continue;
        }
        match name.as_slice() {
            b"event" => {
                let mut line = short_line(source, NAME + 1)?.unwrap_or_default();
                if line.first() == Some(&b' ') {
                    line.remove(0);
                }
                kind = match line.as_slice() {
                    b"things" => Kind::Things,
                    b"thing" => Kind::Thing,
                    b"gone" => Kind::Gone,
                    b"reload" => Kind::Reload,
                    _ => Kind::Nothing,
                };
            }
            b"data" => match kind {
                Kind::Things => things(source, sink)?,
                Kind::Thing => {
                    if let Some(told) = told_line(source)? {
                        sink.thing(told)?;
                    }
                }
                Kind::Gone => {
                    if let Some(line) = short_line(source, GONE)?
                        && let Ok(gone) = serde_json::from_slice::<Gone>(&line)
                    {
                        sink.gone(gone.plugin, gone.thing)?;
                    }
                }
                Kind::Reload => return Err(Fail::Closed),
                Kind::Nothing => skip_line(source)?,
            },
            _ => skip_line(source)?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bytes {
        bytes: Vec<u8>,
        at: usize,
    }

    impl Source for Bytes {
        fn next(&mut self) -> Result<u8, Fail> {
            let byte = *self.bytes.get(self.at).ok_or(Fail::Closed)?;
            self.at += 1;
            Ok(byte)
        }
    }

    #[derive(Default)]
    struct Count {
        begun: usize,
        items: usize,
        ended: usize,
        aborted: usize,
        things: usize,
        gone: Vec<(String, String)>,
        most_buffer: usize,
    }

    impl Sink for Count {
        fn begin(&mut self) -> Result<(), Fail> {
            self.begun += 1;
            Ok(())
        }

        fn item(&mut self, _: Told) -> Result<(), Fail> {
            self.items += 1;
            Ok(())
        }

        fn end(&mut self) -> Result<(), Fail> {
            self.ended += 1;
            Ok(())
        }

        fn abort(&mut self) {
            self.aborted += 1;
        }

        fn thing(&mut self, _: Told) -> Result<(), Fail> {
            self.things += 1;
            Ok(())
        }

        fn gone(&mut self, plugin: String, thing: String) -> Result<(), Fail> {
            self.gone.push((plugin, thing));
            Ok(())
        }
    }

    fn lamp(i: usize) -> String {
        format!(
            r#"{{"plugin":"hue","level":"control","extra":{{"a":[1,2,{{"b":"}}]"}}]}},"thing":{{"id":"lamp-{i}","kind":"light","title":"Lamp {i}","props":{{}}}}}}"#
        )
    }

    fn run(text: String) -> (Count, Fail) {
        let mut source = Bytes {
            bytes: text.into_bytes(),
            at: 0,
        };
        let mut count = Count::default();
        let fail = follow(&mut source, &mut count);
        (count, fail)
    }

    #[test]
    fn the_first_event_gives_each_thing_and_a_stream_of_300_kb_is_read_in_one_pass() {
        let things: Vec<String> = (0..3000).map(lamp).collect();
        let data = format!("[{}]", things.join(","));
        assert!(data.len() > 300_000);
        let (count, fail) = run(format!("event: things\ndata: {data}\n\n"));
        assert_eq!(fail, Fail::Closed);
        assert_eq!((count.begun, count.ended, count.aborted), (1, 1, 0));
        assert_eq!(count.items, THINGS, "no more than the most that fit");
    }

    #[test]
    fn a_thing_that_is_too_long_or_does_not_read_is_skipped_and_the_rest_goes_on() {
        let huge = format!(r#"{{"plugin":"x","pad":"{}"}}"#, "a".repeat(THING + 10));
        let list = format!(
            "[{}, {huge}, 5, {{\"nonsense\":true}}, {}]",
            lamp(1),
            lamp(2)
        );
        let (count, _) = run(format!("event: things\ndata: {list}\n\n"));
        assert_eq!(count.items, 2);
        assert_eq!(count.ended, 1);
    }

    #[test]
    fn a_list_that_breaks_in_the_middle_is_aborted() {
        let (count, fail) = run(format!(
            "event: things\ndata: [{},{}",
            lamp(1),
            &lamp(2)[..30]
        ));
        assert_eq!(fail, Fail::Closed);
        assert_eq!((count.begun, count.aborted, count.ended), (1, 1, 0));
        assert_eq!(count.items, 1);
    }

    #[test]
    fn a_line_that_is_not_a_list_is_broken() {
        let (count, fail) = run("event: things\ndata: {\"a\":1}\n\n".to_owned());
        assert_eq!(fail, Fail::Broken("list"));
        assert_eq!(count.items, 0);
    }

    #[test]
    fn a_thing_a_gone_a_comment_and_an_unknown_event_are_told_or_ignored() {
        let text = format!(
            ": hello\n\nevent: whatever\ndata: [1]\n\nevent: thing\ndata: {}\n\nevent: gone\ndata: {{\"plugin\":\"hue\",\"thing\":\"lamp-1\",\"more\":1}}\n\nevent: thing\ndata: not json\n\nevent: gone\ndata: {{\"plugin\":1}}\n\n",
            lamp(3)
        );
        let (count, fail) = run(text);
        assert_eq!(fail, Fail::Closed);
        assert_eq!(count.things, 1);
        assert_eq!(count.gone, vec![("hue".to_owned(), "lamp-1".to_owned())]);
        let _ = count.most_buffer;
    }

    #[test]
    fn a_thing_or_a_gone_that_is_too_long_is_dropped() {
        let long = format!("{{\"plugin\":\"hue\",\"thing\":\"{}\"}}", "a".repeat(2000));
        let (count, _) = run(format!("event: gone\ndata: {long}\n\n"));
        assert!(count.gone.is_empty());
    }

    #[test]
    fn a_reload_ends_the_stream() {
        let (_, fail) = run("event: reload\ndata: {}\n\n".to_owned());
        assert_eq!(fail, Fail::Closed);
    }

    #[test]
    fn a_stream_in_small_chunks_over_http_reads_the_same() {
        let things: Vec<String> = (0..20).map(lamp).collect();
        let body = format!("event: things\ndata: [{}]\n\n", things.join(","));
        let mut bytes = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        for piece in body.as_bytes().chunks(7) {
            bytes.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
            bytes.extend_from_slice(piece);
            bytes.extend_from_slice(b"\r\n");
        }
        let mut http = crate::scripted::http(&bytes, 5, crate::scripted::End::Close);
        http.within(60_000);
        let request = crate::http::Request {
            method: "GET",
            path: "/api/changes",
            token: Some("t"),
            body: None,
        };
        assert_eq!(http.send("h", &request).unwrap(), 200);
        let mut count = Count::default();
        let mut source = Body::new(&mut http);
        assert_eq!(follow(&mut source, &mut count), Fail::Closed);
        assert_eq!((count.items, count.ended), (20, 1));
    }

    #[test]
    fn a_line_without_a_colon_is_bounded() {
        let mut bytes = vec![b'a'; 100_000];
        bytes.push(b'\n');
        let mut source = Bytes { bytes, at: 0 };
        let mut count = Count::default();
        assert_eq!(follow(&mut source, &mut count), Fail::Long);
        assert!(source.at <= FIELD + 2, "{} bytes read", source.at);
    }

    #[test]
    fn a_thing_that_a_line_holds_is_read_without_a_buffer_and_a_long_one_is_skipped() {
        let thing = br#"{"plugin":"x","level":"view","thing":{"id":"a","title":"A"}}"#;
        let mut bytes = b"event: thing\ndata: ".to_vec();
        bytes.extend_from_slice(thing);
        bytes.extend_from_slice(b"\n\nevent: thing\ndata: {\"plugin\":\"x\",\"pad\":\"");
        bytes.extend(std::iter::repeat_n(b'a', THING + 10));
        bytes.extend_from_slice(b"\"}\n\nevent: thing\ndata: ");
        bytes.extend_from_slice(thing);
        bytes.extend_from_slice(b"\n\n");
        let mut count = Count::default();
        follow(&mut Bytes { bytes, at: 0 }, &mut count);
        assert_eq!(count.things, 2);
    }
}
