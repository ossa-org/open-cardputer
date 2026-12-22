//! The window: the screen enlarged, the keyboard of the computer as the keys, and the made-up portal.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use minifb::{InputCallback, KeyRepeat, Scale, Window, WindowOptions};
use open_cardputer_face::{Canvas, Face, HEIGHT, Settings, WIDTH, Wish};

use crate::keys;
use crate::portal::Portal;

struct Typing(Rc<RefCell<Vec<char>>>);

impl InputCallback for Typing {
    fn add_char(&mut self, uni_char: u32) {
        if let Some(c) = char::from_u32(uni_char) {
            self.0.borrow_mut().push(c);
        }
    }
}

fn argb(canvas: &Canvas, buffer: &mut [u32]) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let [r, g, b] = canvas.rgb(x, y);
            buffer[y * WIDTH + x] = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        }
    }
}

/// Opens the window and runs until it is closed.
pub fn run() -> std::io::Result<()> {
    let options = WindowOptions {
        scale: Scale::X4,
        ..WindowOptions::default()
    };
    let mut window =
        Window::new("Open Cardputer", WIDTH, HEIGHT, options).map_err(std::io::Error::other)?;
    window.set_target_fps(60);
    let typed = Rc::new(RefCell::new(Vec::new()));
    window.set_input_callback(Box::new(Typing(Rc::clone(&typed))));
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u64;
    let mut face = Face::new(Settings::default());
    let mut portal = Portal::new(now());
    let mut canvas = Canvas::new();
    let mut buffer = vec![0u32; WIDTH * HEIGHT];
    let mut battery = Instant::now() - Duration::from_secs(60);
    while window.is_open() {
        let at = now();
        let mut wishes: Vec<Wish> = Vec::new();
        if battery.elapsed() > Duration::from_secs(30) {
            battery = Instant::now();
            let news = open_cardputer_face::News::Battery {
                percent: 82,
                charging: false,
            };
            wishes.extend(face.hear(news, at));
        }
        for key in window.get_keys_pressed(KeyRepeat::Yes) {
            if let Some(key) = keys::of(key) {
                wishes.extend(face.press(key, at));
            }
        }
        for c in typed.borrow_mut().drain(..) {
            if let Some(key) = keys::typed(c) {
                wishes.extend(face.press(key, at));
            }
        }
        for news in portal.due(at) {
            wishes.extend(face.hear(news, at));
        }
        wishes.extend(face.tick(at));
        for wish in wishes {
            portal.wish(wish, at);
        }
        if face.changed() {
            face.draw(&mut canvas);
            argb(&canvas, &mut buffer);
        }
        window
            .update_with_buffer(&buffer, WIDTH, HEIGHT)
            .map_err(std::io::Error::other)?;
    }
    Ok(())
}
