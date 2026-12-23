//! What the client takes of the heap while it reads about 300 KB of things in small pieces, with
//! the stacks that the firmware gives the threads. There is no TLS here: the connection is a
//! script in memory, and the TLS of the device is counted by the firmware.

#![allow(clippy::print_stderr)]

mod support;

use std::alloc::System;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use open_cardputer_home::ports::Dial;

use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};

use open_cardputer_face::{Level, demo};
use open_cardputer_home::Config;
use open_cardputer_host::MemoryStore;
use support::portal::{FakeDial, leaf, new_state};
use support::rig::{Rig, prefill_keys, things_event};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn held() -> usize {
    let stats = GLOBAL.stats();
    stats
        .bytes_allocated
        .saturating_sub(stats.bytes_deallocated)
}

static PEAK: AtomicUsize = AtomicUsize::new(0);

/// Polls the heap and keeps the highest value seen since the last reset of `PEAK`.
fn sample(stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            PEAK.fetch_max(held(), Ordering::SeqCst);
            std::thread::sleep(Duration::from_micros(20));
        }
    })
}

/// The stacks of the firmware, in a build that has no debug frames. A debug build needs more.
fn config() -> Config {
    let mut config = if cfg!(debug_assertions) {
        support::rig::roomy()
    } else {
        Config::default()
    };
    if let Some(sizes) = std::env::var("CARDPUTER_STACKS").ok().and_then(|text| {
        let list: Vec<usize> = text
            .split(',')
            .filter_map(|part| part.parse().ok())
            .collect();
        <[usize; 3]>::try_from(list).ok()
    }) {
        config.search_stack = sizes[0];
        config.requests_stack = sizes[1];
        config.stream_stack = sizes[2];
    }
    config
}

fn hue_like(count: usize, pad: usize) -> Vec<String> {
    let padding = "x".repeat(pad);
    (0..count)
        .map(|i| {
            let text = match i % 5 {
                0 => demo::room(
                    &format!("Room {i:03}"),
                    50,
                    true,
                    &["Relax", "Read", "Movie", "Night", "Dimmed", "Concentrate"],
                ),
                _ => demo::sofa(Some((i as u32 * 7 % 360, 88)))
                    .replace("lamp-sofa", &format!("lamp-{i}"))
                    .replace("\"Sofa\"", &format!("\"Lamp {i:03}\"")),
            };
            let mut value: serde_json::Value = serde_json::from_str(&text).expect("json");
            value["note"] = serde_json::json!([padding, padding]);
            value.to_string()
        })
        .collect()
}

fn shown(face: &open_cardputer_face::Face) -> Vec<(String, String, Level, usize, usize)> {
    face.things()
        .iter()
        .map(|thing| {
            (
                thing.id.to_string(),
                thing.title.to_string(),
                thing.level,
                thing.actions.len(),
                thing.facets.len(),
            )
        })
        .collect()
}

/// Plays the list of `texts` and checks the numbers of the budget above the face. The event must be
/// at least `least` bytes. `most` is what a reconnect may peak at: it depends on how the threads
/// meet, because the old thing, the new one and the one that waits in the queue can all be held.
fn within_the_budget(texts: Vec<String>, least: usize, most: usize) {
    std::thread::sleep(Duration::from_millis(500));
    let event = things_event(&texts);
    assert!(event.len() > least, "{} bytes", event.len());
    let state = new_state(
        leaf(),
        open_cardputer_home::crypto::DeviceKey::from_bytes(&[0x22; 32]).expect("key"),
    );
    state.lock().expect("state").record = false;
    let framed = support::portal::framed(std::slice::from_ref(&event), 1024);
    let _ = &event;
    let dial = FakeDial {
        state: Arc::clone(&state),
        piece: 512,
        framed: Arc::new(framed),
        count: AtomicUsize::new(0),
    };
    let store = Arc::new(MemoryStore::new());
    let home = state.lock().expect("state").home.public();
    prefill_keys(&store, &home, "pocket:8443", &state);
    let alone = {
        let base = held();
        let mut face = open_cardputer_face::Face::new(open_cardputer_face::Settings::default());
        face.hear(open_cardputer_face::News::ListBegin, 0);
        for text in &texts {
            let told: open_cardputer_face::Told = serde_json::from_str(text).expect("a thing");
            let thing = face.build(told).expect("a thing");
            face.hear(open_cardputer_face::News::ListItem(thing), 0);
        }
        face.hear(open_cardputer_face::News::ListEnd, 0);
        let size = held().saturating_sub(base);
        (size, shown(&face))
    };
    let (alone, wanted) = alone;
    let dial = Arc::new(dial);
    let before = held();
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = sample(Arc::clone(&stop));
    PEAK.store(before, Ordering::SeqCst);
    let mut rig = Rig::with_dial(
        store,
        Arc::clone(&dial) as Arc<dyn Dial>,
        None,
        10,
        config(),
    );
    rig.for_a_while(100);
    rig.online();
    rig.until("the things", 60, |rig| {
        rig.screen() == "home" && rig.face.things().len() == 100
    });
    rig.for_a_while(400);
    assert!(
        shown(&rig.face) == wanted,
        "the client shows something else"
    );
    let first_peak = PEAK.load(Ordering::SeqCst).saturating_sub(before + alone);
    let first_rest = held().saturating_sub(before + alone);
    let connected = held();
    rig.home.offline();
    rig.for_a_while(500);
    eprintln!(
        "MEMORY connections hold {}",
        connected as isize - held() as isize
    );
    rig.online();
    rig.until("home again", 60, |rig| rig.screen() == "home");
    rig.for_a_while(400);
    let base = held();
    PEAK.store(base, Ordering::SeqCst);
    let opened = dial.count.load(Ordering::SeqCst);
    rig.home.offline();
    rig.for_a_while(300);
    rig.online();
    rig.until("a second list", 60, |_| {
        dial.count.load(Ordering::SeqCst) > opened
    });
    rig.for_a_while(1500);
    assert_eq!(rig.screen(), "home");
    assert_eq!(rig.face.things().len(), 100);
    let again_peak = PEAK.load(Ordering::SeqCst).saturating_sub(base);
    let again_rest = held().saturating_sub(base);
    stop.store(true, Ordering::SeqCst);
    sampler.join().expect("sampler");
    eprintln!("MEMORY face alone {alone}");
    eprintln!("MEMORY first list: peak {first_peak} rest {first_rest}");
    eprintln!("MEMORY reconnect: peak {again_peak} drift {again_rest}");
    assert!(first_rest < 12_000, "at rest the client holds {first_rest}");
    assert!(first_peak < 40_000, "the first list peaks at {first_peak}");
    assert!(again_peak < most, "a reconnect peaks at {again_peak}");
    assert!(again_rest < 2_000, "a reconnect leaves {again_rest}");
}

/// One test for all lists, because the heap is counted for the whole process and tests of a file
/// run side by side.
#[test]
fn the_client_stays_within_its_budget_for_small_things_the_largest_allowed_and_a_thing_of_all_choices()
 {
    within_the_budget(hue_like(100, 1500), 300_000, 40_000);

    let texts = hue_like(100, 15_000);
    let biggest = texts.iter().map(String::len).max().unwrap_or(0);
    assert!(biggest > 30_000 && biggest < 32 * 1024, "{biggest} bytes");
    within_the_budget(texts, 3_000_000, 40_000);

    let mut texts = hue_like(100, 1500);
    let names: Vec<String> = (0..64)
        .map(|i| format!("Scene {i} {}", "s".repeat(180)))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    texts[0] = demo::room("Big room", 50, true, &names);
    assert!(texts[0].len() > 12_000, "{} bytes", texts[0].len());
    within_the_budget(texts, 300_000, 48_000);
}
