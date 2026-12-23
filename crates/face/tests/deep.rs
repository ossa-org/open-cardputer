//! A thing that is nested as deep as serde allows must not take more stack than a thread of the
//! device has, wherever the nesting is, and a thing that is deeper than serde allows is left out.

#![allow(clippy::print_stderr)]

use open_cardputer_face::Told;

fn nest(depth: usize, open: &str, close: &str, inner: &str) -> String {
    format!("{}{inner}{}", open.repeat(depth), close.repeat(depth))
}

fn objects(depth: usize, key: &str, inner: &str) -> String {
    nest(depth, &format!("{{\"{key}\":"), "}", inner)
}

fn shapes(depth: usize) -> Vec<(&'static str, String)> {
    let schema = |inner: &str| {
        nest(
            depth,
            "{\"type\":\"object\",\"properties\":{\"a\":",
            "}}",
            inner,
        )
    };
    let wrap = |field: &str, body: &str| {
        format!(
            "{{\"plugin\":\"x\",\"level\":\"view\",\"thing\":{{\"id\":\"a\",\"title\":\"A\",{field}:{body}}}}}"
        )
    };
    let arrays = nest(depth, "[", "]", "1");
    let maps = objects(depth, "k", "1");
    vec![
        (
            "properties",
            wrap(
                "\"properties\"",
                &format!("{{\"p\":{}}}", schema("{\"type\":\"number\"}")),
            ),
        ),
        (
            "action input",
            wrap(
                "\"actions\"",
                &format!(
                    "{{\"go\":{{\"title\":\"Go\",\"input\":{}}}}}",
                    schema("{\"type\":\"number\"}")
                ),
            ),
        ),
        ("values", wrap("\"values\"", &format!("{{\"p\":{arrays}}}"))),
        (
            "values of maps",
            wrap("\"values\"", &format!("{{\"p\":{maps}}}")),
        ),
        ("unknown field", wrap("\"extra\"", &arrays)),
        (
            "enum",
            wrap(
                "\"properties\"",
                &format!("{{\"p\":{{\"enum\":{arrays}}}}}"),
            ),
        ),
        (
            "oneOf",
            wrap(
                "\"properties\"",
                &format!("{{\"p\":{{\"oneOf\":[{{\"const\":{arrays},\"x\":{maps}}}]}}}}"),
            ),
        ),
        (
            "minimum",
            wrap(
                "\"properties\"",
                &format!("{{\"p\":{{\"minimum\":{arrays},\"maximum\":{maps}}}}}"),
            ),
        ),
    ]
}

const WHOLE: usize = 256 * 1024;
const NOTHING: &str = "nothing";

fn here() -> usize {
    let mark = 0u8;
    std::ptr::from_ref(std::hint::black_box(&mark)) as usize
}

/// Uses up so many bytes of the stack and then does the work.
#[inline(never)]
fn after_using<T>(top: usize, used: usize, work: impl FnOnce() -> T) -> T {
    let pad = [0u8; 128];
    std::hint::black_box(&pad);
    let done = if top.saturating_sub(here()) >= used {
        work()
    } else {
        after_using(top, used, work)
    };
    std::hint::black_box(&pad);
    done
}

fn read_after_using(used: usize, text: Option<String>) {
    std::thread::Builder::new()
        .stack_size(WHOLE)
        .spawn(move || {
            after_using(here(), used, || {
                text.map(|text| serde_json::from_reader::<_, Told>(text.as_bytes()).is_ok())
            })
        })
        .expect("a thread")
        .join()
        .expect("no panic");
}

/// Run by the test below in a process of its own, because a stack that is too small aborts the
/// whole process: it uses up some stack, reads one shape, and exits with 0 when it came back.
#[test]
fn child_reads_one_shape_with_less_stack() {
    let (Ok(used), Ok(depth), Ok(name)) = (
        std::env::var("DEEP_USED"),
        std::env::var("DEEP_DEPTH"),
        std::env::var("DEEP_SHAPE"),
    ) else {
        return;
    };
    let text = (name != NOTHING).then(|| {
        shapes(depth.parse().expect("a depth"))
            .into_iter()
            .find(|(shape, _)| *shape == name)
            .expect("a shape")
            .1
    });
    read_after_using(used.parse().expect("a number"), text);
}

fn survives(name: &str, depth: usize, used: usize) -> bool {
    std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "--exact",
            "child_reads_one_shape_with_less_stack",
            "--test-threads=1",
        ])
        .env("DEEP_USED", used.to_string())
        .env("DEEP_DEPTH", depth.to_string())
        .env("DEEP_SHAPE", name)
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// The most stack that can be used up before and the shape is still read, to 256 bytes.
fn most_used(name: &str, depth: usize) -> usize {
    assert!(survives(name, depth, 0), "{name} at {depth} needs too much");
    let (mut good, mut bad) = (0, 2 * WHOLE);
    while bad - good > 256 {
        let middle = usize::midpoint(good, bad);
        if survives(name, depth, middle) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    good
}

/// What reading takes is the difference to a thread that reads nothing, so it does not matter how
/// much more stack than asked a system gives.
#[test]
fn the_deepest_thing_that_serde_reads_fits_the_stack_of_the_device() {
    let whole = most_used(NOTHING, 0);
    let mut most = 0;
    for depth in [1, 12, 127] {
        for (name, _) in shapes(depth) {
            let took = whole - most_used(name, depth);
            eprintln!("DEEP {name} depth {depth}: {took} bytes");
            most = most.max(took);
        }
    }
    eprintln!("DEEP the most stack of any shape: {most} bytes");
    assert!(most > 1024, "nothing was measured");
    assert!(most <= STACK, "{most} bytes of stack");
}

#[test]
fn every_shape_is_read_when_it_is_not_too_deep() {
    for (name, text) in shapes(20) {
        let told = serde_json::from_str::<Told>(&text);
        assert!(told.is_ok(), "{name}: {:?}", told.err());
    }
}

#[test]
fn a_thing_that_is_deeper_than_serde_allows_is_read_or_refused_and_never_a_crash() {
    for (name, text) in shapes(200) {
        assert!(!text.is_empty(), "{name}");
        read_after_using(WHOLE - 2 * STACK, Some(text));
    }
}

#[cfg(debug_assertions)]
const STACK: usize = 96 * 1024;
#[cfg(not(debug_assertions))]
const STACK: usize = 10 * 1024;
