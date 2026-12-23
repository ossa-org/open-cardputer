use std::alloc::System;

use open_cardputer_face::demo;
use open_cardputer_face::{Canvas, Face, Language, News, Settings, Thing};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn hue_like(count: usize) -> Vec<String> {
    (0..count)
        .map(|i| match i % 5 {
            0 => demo::room(
                &format!("Room {i:03}"),
                50,
                true,
                &["Relax", "Read", "Movie", "Night", "Dimmed", "Concentrate"],
            ),
            _ => demo::sofa(Some((i as u32 * 7 % 360, 88)))
                .replace("lamp-sofa", &format!("lamp-{i}"))
                .replace("\"Sofa\"", &format!("\"Lamp {i:03}\"")),
        })
        .collect()
}

/// What 100 things of Hue take: the things themselves, the screen and the glyphs, in bytes.
#[test]
fn a_hundred_things_of_hue_fit_in_eighty_kilobytes() {
    let texts = hue_like(100);
    let mut face = Face::new(Settings {
        language: Language::En,
        ..Settings::default()
    });
    let mut canvas = Canvas::new();
    face.draw(&mut canvas);
    let region = Region::new(GLOBAL);
    let things: Vec<Thing> = texts.iter().map(|text| face.read(text).unwrap()).collect();
    let parsed = region.change();
    let held = parsed.bytes_allocated - parsed.bytes_deallocated;
    face.hear(News::Things(things), 0);
    for key in [
        open_cardputer_face::Key::Down,
        open_cardputer_face::Key::Tab,
        open_cardputer_face::Key::Right,
    ] {
        face.press(key, 10);
        face.tick(400);
        face.draw(&mut canvas);
    }
    let all = region.change();
    let net = all.bytes_allocated - all.bytes_deallocated;
    let footprint = face.footprint();
    assert_eq!(face.things().len(), 100);
    assert!(held > 0);
    assert!(
        footprint.things < 60_000,
        "things take {}",
        footprint.things
    );
    assert!(net < 70_000, "the face holds {net} bytes");
    assert!(footprint.glyphs <= 24 * 1024);
}
