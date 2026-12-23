use std::fs;
use std::io::BufReader;
use std::path::PathBuf;

use open_cardputer_face::demo;
use open_cardputer_face::{Canvas, HEIGHT, WIDTH};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/screens")
}

fn load(name: &str) -> Vec<u8> {
    let path = folder().join(format!("{name}.png"));
    let file = fs::File::open(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing; run `cargo run -p open-cardputer-simulator -- shots`",
            path.display()
        )
    });
    let mut reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .expect("a png");
    let mut data = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut data).expect("a frame");
    assert_eq!(
        (info.width as usize, info.height as usize),
        (WIDTH, HEIGHT),
        "{name}"
    );
    data.truncate(info.buffer_size());
    data
}

#[test]
fn every_screen_looks_like_its_stored_picture() {
    let mut names = Vec::new();
    for (name, mut face) in demo::screens() {
        let mut canvas = Canvas::new();
        face.draw(&mut canvas);
        let stored = load(name);
        let mut off = 0;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let at = (y * WIDTH + x) * 3;
                let here = canvas.rgb(x, y);
                if (0..3).any(|c| here[c].abs_diff(stored[at + c]) > 4) {
                    off += 1;
                }
            }
        }
        assert!(
            off <= 20,
            "{name} differs in {off} pixels; run `cargo run -p open-cardputer-simulator -- shots` and look"
        );
        names.push(format!("{name}.png"));
    }
    let mut stored: Vec<String> = fs::read_dir(folder())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    stored.sort();
    names.sort();
    assert_eq!(
        stored, names,
        "a stored picture has no screen, or the other way round"
    );
}

#[test]
fn a_screen_drawn_twice_is_the_same_picture() {
    let (mut one, mut two) = (Canvas::new(), Canvas::new());
    let mut screens = demo::screens();
    let (_, face) = &mut screens[0];
    face.draw(&mut one);
    face.draw(&mut two);
    assert_eq!(one.pixels(), two.pixels());
}
