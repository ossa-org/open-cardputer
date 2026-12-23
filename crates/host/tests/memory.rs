//! What the client takes of the heap while it reads about 300 KB of things in small pieces, with
//! the stacks that the firmware gives the threads. There is no TLS here: the connection is a
//! script in memory, and the TLS of the device is counted by the firmware.

#![allow(clippy::print_stderr)]

mod support;

use std::alloc::System;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};

use open_cardputer_face::demo;
use open_cardputer_home::Config;
use open_cardputer_host::MemoryStore;
use support::portal::{FakeDial, leaf, new_state};
use support::rig::{Rig, prefill_keys, things_event};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn held() -> usize {
    let stats = GLOBAL.stats();
    (stats.bytes_allocated as isize + stats.bytes_reallocated - stats.bytes_deallocated as isize)
        .max(0) as usize
}

/// Polls the heap while `run` goes, and gives the highest value it saw.
fn sampled_peak(stop: Arc<AtomicBool>) -> std::thread::JoinHandle<usize> {
    std::thread::spawn(move || {
        let mut peak = 0;
        while !stop.load(Ordering::SeqCst) {
            peak = peak.max(held());
            std::thread::sleep(Duration::from_micros(50));
        }
        peak.max(held())
    })
}

/// The stacks of the firmware, in a build that has no debug frames. A debug build needs more.
fn config() -> Config {
    if cfg!(debug_assertions) {
        support::rig::roomy()
    } else {
        Config::default()
    }
}

fn hue_like(count: usize) -> Vec<String> {
    let padding = "x".repeat(1500);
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

#[test]
fn the_client_reads_300_kb_of_things_in_small_pieces_within_its_budget() {
    let texts = hue_like(100);
    let event = things_event(&texts);
    assert!(event.len() > 300_000, "{} bytes", event.len());
    let state = new_state(
        leaf(),
        open_cardputer_home::crypto::DeviceKey::from_bytes(&[0x22; 32]).expect("key"),
    );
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
        let things: Vec<open_cardputer_face::Thing> = texts
            .iter()
            .map(|text| face.read(text).expect("a thing"))
            .collect();
        face.hear(open_cardputer_face::News::Things(things), 0);
        let size = held().saturating_sub(base);
        drop(face);
        size
    };
    let before = held();
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = sampled_peak(Arc::clone(&stop));
    let mut rig = Rig::with_dial(store, Arc::new(dial), None, 10, config());
    rig.online();
    rig.until("the things", 60, |rig| {
        rig.screen() == "home" && rig.face.things().len() == 100
    });
    rig.for_a_while(200);
    stop.store(true, Ordering::SeqCst);
    let peak = sampler.join().expect("sampler").saturating_sub(before);
    let kept = held().saturating_sub(before);
    eprintln!("MEMORY peak {peak} steady {kept}");
    let footprint = rig.face.footprint();
    eprintln!("MEMORY face things {} alone {alone}", footprint.things);
    let client = peak.saturating_sub(alone);
    eprintln!("MEMORY client above the face {client}");
    assert!(
        client < 150_000,
        "peak {peak}, the face alone {alone}: the client peaked at {client}"
    );
}
