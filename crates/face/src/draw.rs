//! The pictures of the screen: a card for a facet, lists, messages, the palette and the sky. The
//! positions, sizes and colors are those of the mockup in `docs/design/mockup.html`.

use crate::canvas::{Canvas, HEIGHT, WIDTH, circle_cover, round_rect_cover};
use crate::colour::Colour;
use crate::icons::Icon;
use crate::look::{HUES, Look, Sign, TONE_SATURATION};
use crate::model::Sky;
use crate::text::{Align, Type, Weight};

const W: f32 = WIDTH as f32;
const H: f32 = HEIGHT as f32;

/// A canvas with the font, for drawing the screens.
pub struct Pen<'a> {
    pub c: &'a mut Canvas,
    pub t: &'a mut Type,
}

/// What a card says about the thing that it is of, apart from the look of the facet.
#[derive(Debug, Clone, Copy)]
pub struct Card<'a> {
    pub title: &'a str,
    pub icon: Icon,
    pub count: usize,
    pub now: usize,
    pub done: bool,
    pub refused: bool,
}

impl Pen<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn put(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        size: u8,
        weight: Weight,
        colour: Colour,
        align: Align,
    ) {
        self.t
            .draw(self.c, text, (x, y), size, weight, colour, align);
    }

    pub fn width(&self, text: &str, size: u8, weight: Weight) -> f32 {
        self.t.measure(text, f32::from(size), weight)
    }

    pub fn fit(&self, text: &str, size: u8, room: f32) -> u8 {
        self.t.fit(text, size, room, Weight::Semibold)
    }

    pub fn cut(&self, text: &str, size: u8, weight: Weight, room: f32) -> String {
        self.t.cut(text, f32::from(size), weight, room)
    }

    fn left(&mut self, text: &str, x: f32, y: f32, size: u8, weight: Weight, colour: Colour) {
        self.put(text, x, y, size, weight, colour, Align::Left);
    }

    fn puff(&mut self, x: f32, y: f32, w: f32, colour: Colour) {
        let h = w * 0.3;
        let (a, b) = (
            (x + w * 0.36, y - h * 0.95, w * 0.215),
            (x + w * 0.64, y - h * 0.85, w * 0.165),
        );
        let cover = move |px: f32, py: f32| {
            let body = round_rect_cover(px, py, x, y - h, w, h, h / 2.0);
            let one = circle_cover(px, py, a.0, a.1, a.2);
            let two = circle_cover(px, py, b.0, b.1, b.2);
            body.max(one).max(two)
        };
        self.c
            .shade([x, y - h - w * 0.22, x + w, y], cover, move |_, _| colour);
    }

    fn drops(&mut self, at: &[(f32, f32)], colour: Colour, width: f32, length: f32) {
        let lines: Vec<Vec<(f32, f32)>> = at
            .iter()
            .map(|(x, y)| vec![(x + 2.0, y - 4.0), (x + 2.0 - 4.0, y - 4.0 + length)])
            .collect();
        self.c.strokes(&lines, width, colour);
    }

    fn flakes(&mut self, at: &[(f32, f32)], radius: f32) {
        for (x, y) in at {
            self.c.disc(*x, *y, radius, Colour::WHITE);
        }
    }

    /// The big drawing of the sky on the right of a card.
    fn scene(&mut self, sky: Sky) {
        let white = Colour::WHITE;
        let sun = Colour::hex(0xffd84d);
        let drops = [(136.0, 82.0), (160.0, 88.0), (186.0, 81.0), (208.0, 89.0)];
        let wet = Colour::hex(0x2f6f9f);
        match sky {
            Sky::Clear => {
                self.c.disc(190.0, 48.0, 46.0, white.alpha(0x40));
                self.c.disc(190.0, 48.0, 33.0, sun);
            }
            Sky::Fair => {
                self.c.disc(190.0, 42.0, 40.0, white.alpha(0x40));
                self.c.disc(190.0, 42.0, 28.0, sun);
                self.puff(128.0, 80.0, 92.0, white);
            }
            Sky::Cloudy => {
                self.puff(166.0, 62.0, 74.0, Colour::hex(0xe9edf0));
                self.puff(128.0, 80.0, 92.0, white);
            }
            Sky::Fog => {
                self.puff(166.0, 54.0, 74.0, Colour::hex(0xe9edf0));
                self.puff(128.0, 68.0, 92.0, white);
                let lines = [
                    vec![(134.0, 84.0), (214.0, 84.0)],
                    vec![(146.0, 95.0), (226.0, 95.0)],
                ];
                self.c.strokes(&lines, 3.0, white.alpha(0xd0));
            }
            Sky::Thunder => {
                self.puff(164.0, 54.0, 74.0, Colour::hex(0xaab7c5));
                self.puff(128.0, 68.0, 86.0, Colour::hex(0xd5dde5));
                let bolt = [
                    (170.0, 66.0),
                    (150.0, 94.0),
                    (163.0, 94.0),
                    (154.0, 118.0),
                    (184.0, 84.0),
                    (170.0, 84.0),
                    (180.0, 66.0),
                ];
                self.c.polygon(&bolt, sun);
            }
            _ => {
                let grey = if matches!(sky, Sky::Rain | Sky::FreezingRain) {
                    0xb9cad8
                } else {
                    0xe2ebf4
                };
                self.puff(164.0, 54.0, 74.0, Colour::hex(grey));
                self.puff(128.0, 68.0, 86.0, white);
                match sky {
                    Sky::Snow => self.flakes(&drops, 3.4),
                    Sky::Drizzle => self.drops(&drops, wet.alpha(0xb0), 2.0, 7.0),
                    Sky::Sleet => {
                        self.drops(&[drops[0], drops[2]], wet, 3.0, 10.0);
                        self.flakes(&[drops[1], drops[3]], 3.4);
                    }
                    Sky::FreezingRain => {
                        self.drops(&drops, Colour::hex(0x3f7fb5), 3.0, 10.0);
                        self.flakes(&[(130.0, 94.0), (176.0, 96.0)], 2.2);
                    }
                    _ => self.drops(&drops, wet, 3.0, 10.0),
                }
            }
        }
    }

    /// The small drawing of the sky for a day.
    fn mark(&mut self, sky: Sky, x: f32, y: f32) {
        let sun = Colour::hex(0xffd84d);
        let cloud = Colour::hex(0xd3dae0);
        let rain = Colour::hex(0x5fb2ee);
        let dots = |pen: &mut Self| {
            for d in [-8.0, 0.0, 8.0] {
                pen.c.disc(x + d, y + 10.0, 1.9, Colour::WHITE);
            }
        };
        let streaks = |pen: &mut Self, list: &[f32], colour: Colour, length: f32| {
            let lines: Vec<Vec<(f32, f32)>> = list
                .iter()
                .map(|d| vec![(x + d + 1.0, y + 7.0), (x + d - 1.0, y + 7.0 + length)])
                .collect();
            pen.c.strokes(&lines, 2.2, colour);
        };
        match sky {
            Sky::Clear => self.c.disc(x, y, 10.0, sun),
            Sky::Fair => {
                self.c.disc(x + 5.0, y - 3.0, 8.0, sun);
                self.puff(x - 14.0, y + 8.0, 28.0, cloud);
            }
            Sky::Cloudy => self.puff(x - 14.0, y + 8.0, 28.0, cloud),
            Sky::Fog => {
                self.puff(x - 14.0, y + 3.0, 28.0, cloud);
                self.c.strokes(
                    &[
                        vec![(x - 9.0, y + 9.0), (x + 9.0, y + 9.0)],
                        vec![(x - 5.0, y + 13.0), (x + 13.0, y + 13.0)],
                    ],
                    2.0,
                    Colour::WHITE.alpha(0xd0),
                );
            }
            Sky::Snow => {
                self.puff(x - 14.0, y + 3.0, 28.0, cloud);
                dots(self);
            }
            Sky::Drizzle => {
                self.puff(x - 14.0, y + 3.0, 28.0, cloud);
                streaks(self, &[-7.0, 0.0, 7.0], rain.alpha(0xb0), 4.0);
            }
            Sky::Sleet => {
                self.puff(x - 14.0, y + 3.0, 28.0, cloud);
                streaks(self, &[-7.0, 7.0], rain, 6.0);
                self.c.disc(x, y + 10.0, 1.9, Colour::WHITE);
            }
            Sky::Thunder => {
                self.puff(x - 14.0, y + 3.0, 28.0, Colour::hex(0xaab7c5));
                self.c.polygon(
                    &[
                        (x + 2.0, y + 4.0),
                        (x - 4.0, y + 13.0),
                        (x, y + 13.0),
                        (x - 2.0, y + 19.0),
                        (x + 6.0, y + 10.0),
                        (x + 2.0, y + 10.0),
                    ],
                    sun,
                );
            }
            Sky::Rain | Sky::FreezingRain => {
                self.puff(x - 14.0, y + 3.0, 28.0, cloud);
                streaks(
                    self,
                    &[-7.0, 0.0, 7.0],
                    if sky == Sky::Rain {
                        rain
                    } else {
                        Colour::hex(0x3f7fb5)
                    },
                    6.0,
                );
            }
        }
    }

    /// A key that says OK, with a sign when it does a thing that has one.
    fn ok(&mut self, x: f32, y: f32, ink: Colour, bg: Colour, sign: Sign) {
        let w = if sign == Sign::None { 38.0 } else { 54.0 };
        self.c.round_rect(x - w, y - 22.0, w, 26.0, 8.0, ink);
        self.put(
            "OK",
            x - w + 19.0,
            y - 3.5,
            15,
            Weight::Semibold,
            bg,
            Align::Center,
        );
        match sign {
            Sign::Play => self.c.polygon(
                &[
                    (x - 20.0, y - 15.0),
                    (x - 9.0, y - 9.0),
                    (x - 20.0, y - 3.0),
                ],
                bg,
            ),
            Sign::Pause => {
                self.c.rect(x - 20.0, y - 15.0, 4.0, 12.0, bg);
                self.c.rect(x - 13.0, y - 15.0, 4.0, 12.0, bg);
            }
            Sign::None => {}
        }
    }

    fn tones(&mut self, chosen: Option<usize>, ink: Colour) {
        for (i, (_, hue)) in HUES.iter().enumerate() {
            let x = 22.0 + i as f32 * 20.5;
            let now = chosen == Some(i);
            self.c.disc(x, 110.0, if now { 9.5 } else { 8.0 }, ink);
            self.c.disc(
                x,
                110.0,
                if now { 6.5 } else { 6.8 },
                Colour::lamp(*hue, TONE_SATURATION),
            );
        }
        self.c.round_rect(186.0, 95.0, 42.0, 30.0, 10.0, ink);
        let rainbow = |x: i32, _| {
            let t = ((x as f32 + 0.5 - 188.0) / 38.0).clamp(0.0, 1.0) * 6.0;
            let i = (t as u32).min(5);
            let a = Colour::lamp(i as f32 * 60.0, 80.0);
            let b = Colour::lamp(((i + 1) % 6) as f32 * 60.0, 80.0);
            a.mix(b, t - i as f32)
        };
        self.c
            .round_rect_with(188.0, 97.0, 38.0, 26.0, 8.0, rainbow);
        self.put("OK", 207.0, 115.5, 15, Weight::Semibold, ink, Align::Center);
    }

    /// The face of a card in one pass, with these colors.
    fn face(&mut self, card: &Card, look: &Look, ink: Colour, soft: Colour, bg: Colour) {
        if let Some(sky) = look.sky {
            let saved = self.c.state();
            self.c.translate(18, 2);
            self.scene(sky);
            self.c.restore(saved);
        }
        if let Some(days) = &look.days {
            for (i, day) in days.iter().enumerate() {
                let x = 36.0 + i as f32 * 56.0;
                self.put(&day.name, x, 60.0, 17, Weight::Medium, soft, Align::Center);
                self.mark(day.sky, x, 77.0);
                self.put(
                    &day.high,
                    x + 2.0,
                    109.0,
                    19,
                    Weight::Semibold,
                    ink,
                    Align::Center,
                );
                self.put(
                    &day.low,
                    x + 2.0,
                    128.0,
                    17,
                    Weight::Regular,
                    soft,
                    Align::Center,
                );
            }
        }
        let title = self.cut(card.title, 24, Weight::Medium, 178.0);
        self.left(&title, 14.0, 33.0, 24, Weight::Medium, ink);
        if look.sky.is_none() {
            let colour = if look.active { Colour::BLUE } else { soft };
            self.c.icon(card.icon, W - 38.0, 13.0, 24.0, colour);
        }
        if !look.label.is_empty() {
            let label = self.cut(&look.label, 18, Weight::Medium, 150.0);
            self.left(&label, 14.0, 68.0, 18, Weight::Medium, soft);
            if look.arrows {
                let x = 24.0 + self.width(&look.label, 18, Weight::Medium);
                let marks = [
                    vec![(x + 4.0, 60.0), (x, 64.5), (x + 4.0, 69.0)],
                    vec![(x + 13.0, 60.0), (x + 17.0, 64.5), (x + 13.0, 69.0)],
                ];
                self.c.strokes(&marks, 2.0, ink);
            }
        }
        if let Some(chosen) = look.tones {
            let size = self.fit(&look.value, 32, 158.0);
            let value = self.cut(&look.value, size, Weight::Semibold, 158.0);
            self.left(&value, 13.0, 80.0, size, Weight::Semibold, ink);
            self.tones(chosen, ink);
        } else {
            let room = if look.sign != Sign::None {
                156.0
            } else if look.go {
                168.0
            } else {
                212.0
            };
            let first = look.value.chars().next();
            let big = first.is_some_and(|c| c.is_ascii_digit() || c == '−');
            let size = self.fit(&look.value, if big { 48 } else { 36 }, room);
            let colour = if look.active {
                Colour::BLUE
            } else if look.dim {
                soft
            } else {
                ink
            };
            let value = self.cut(&look.value, size, Weight::Semibold, room);
            self.left(&value, 13.0, 119.0, size, Weight::Semibold, colour);
        }
        if card.refused {
            self.c.icon(Icon::Cross, W - 38.0, 98.0, 24.0, ink);
        } else if card.done && look.go {
            self.put(
                "✓",
                W - 16.0,
                118.0,
                26,
                Weight::Semibold,
                ink,
                Align::Right,
            );
        } else if look.go {
            self.ok(W - 14.0, 116.0, ink, bg, look.sign);
        }
        if card.count > 1 && look.days.is_none() {
            let dy = if look.sky.is_some() { 115.0 } else { 65.0 };
            let shown = card.count.min(7);
            let first = (card.now + 1).saturating_sub(shown).min(card.count - shown);
            for slot in 0..shown {
                let now = first + slot == card.now;
                let colour = if now { ink } else { soft };
                self.c.disc(
                    W - 18.0 - (shown - 1 - slot) as f32 * 11.0,
                    dy,
                    if now { 3.6 } else { 2.4 },
                    colour,
                );
            }
        }
    }

    /// A whole card: white on black, and the filled part in the color of the thing.
    pub fn card(&mut self, card: &Card, look: &Look, fill: Option<f32>) {
        let part = fill.unwrap_or(look.fill).clamp(0.0, 1.0);
        self.face(card, look, Colour::WHITE, Colour::SOFT, Colour::BLACK);
        if part > 0.0 {
            let saved = self.c.state();
            self.c.clip(0, 0, (W * part).round() as i32, HEIGHT as i32);
            let colour = look.colour.unwrap_or(Colour::GREY);
            self.c.rect(0.0, 0.0, W, H, colour);
            self.face(
                card,
                look,
                Colour::INK,
                Colour::INK.alpha(0xcc),
                look.colour.unwrap_or(Colour::WHITE),
            );
            self.c.restore(saved);
        }
    }

    /// A card for a thing that does not answer.
    pub fn unreachable(&mut self, title: &str, reason: &str) {
        let title = self.cut(title, 24, Weight::Medium, 178.0);
        self.left(&title, 14.0, 33.0, 24, Weight::Medium, Colour::SOFT);
        self.c.icon(Icon::Off, W - 38.0, 13.0, 24.0, Colour::ORANGE);
        let size = self.t.fit(reason, 29, 212.0, Weight::Semibold);
        self.left(reason, 14.0, 119.0, size, Weight::Semibold, Colour::ORANGE);
    }

    /// A list with a title, a row marked, and a text cursor after the title when asked.
    pub fn rows(
        &mut self,
        title: &str,
        items: &[(String, String)],
        selected: usize,
        caret: bool,
        tone: Colour,
    ) {
        let shown = self.cut(title, 24, Weight::Medium, 212.0);
        self.left(&shown, 14.0, 31.0, 24, Weight::Medium, tone);
        if caret {
            let x = 16.0 + self.width(&shown, 24, Weight::Medium);
            self.c.rect(x, 12.0, 2.5, 24.0, Colour::BLUE);
        }
        let first = selected.saturating_sub(2);
        for (row, (a, b)) in items.iter().skip(first).take(3).enumerate() {
            let y = 43.0 + row as f32 * 30.0;
            let on = first + row == selected;
            if on {
                self.c
                    .round_rect(6.0, y, W - 12.0, 30.0, 8.0, Colour::WHITE);
            }
            let side = if b.is_empty() {
                0.0
            } else {
                self.width(b, 16, Weight::Regular)
            };
            let name = self.cut(a, 19, Weight::Medium, W - 40.0 - side);
            self.left(
                &name,
                14.0,
                y + 22.0,
                19,
                Weight::Medium,
                if on { Colour::BLACK } else { Colour::WHITE },
            );
            if !b.is_empty() {
                let colour = if on {
                    Colour::BLACK.alpha(0xb0)
                } else {
                    Colour::SOFT
                };
                self.put(
                    b,
                    W - 14.0,
                    y + 21.5,
                    16,
                    Weight::Regular,
                    colour,
                    Align::Right,
                );
            }
        }
    }

    /// An icon with a few words under it.
    pub fn say(&mut self, icon: Icon, line: &str, small: &str, tone: Colour) {
        self.c.icon(icon, 14.0, 14.0, 28.0, tone);
        let size = self.fit(line, 30, 212.0);
        self.left(line, 14.0, 84.0, size, Weight::Semibold, Colour::WHITE);
        let small = self.cut(small, 17, Weight::Regular, 212.0);
        self.left(&small, 14.0, 112.0, 17, Weight::Regular, Colour::SOFT);
    }

    /// The code to type in the portal.
    pub fn code(&mut self, ask: &str, code: &str, way: &str) {
        let ask = self.cut(ask, 21, Weight::Medium, 212.0);
        self.left(&ask, 14.0, 33.0, 21, Weight::Medium, Colour::SOFT);
        let size = self.fit(code, 50, 214.0);
        self.left(code, 13.0, 96.0, size, Weight::Semibold, Colour::WHITE);
        let way = self.cut(way, 18, Weight::Regular, 212.0);
        self.left(&way, 14.0, 122.0, 18, Weight::Regular, Colour::SOFT);
    }

    /// A line of text being typed, with a cursor and the OK key.
    pub fn typing(&mut self, ask: &str, tone: Colour, text: &str) {
        let ask = self.cut(ask, 20, Weight::Medium, 212.0);
        self.left(&ask, 14.0, 33.0, 20, Weight::Medium, tone);
        let mut shown = text;
        let mut size = self.fit(shown, 30, 206.0);
        while size == 14 && self.width(shown, size, Weight::Semibold) > 206.0 {
            let mut chars = shown.chars();
            chars.next();
            shown = chars.as_str();
        }
        size = self.fit(shown, 30, 206.0);
        self.left(shown, 14.0, 84.0, size, Weight::Semibold, Colour::WHITE);
        let x = 17.0 + self.width(shown, size, Weight::Semibold);
        self.c.rect(x.min(W - 6.0), 58.0, 3.0, 32.0, Colour::BLUE);
        self.ok(W - 14.0, 120.0, Colour::WHITE, Colour::BLACK, Sign::None);
    }

    /// Every hue along and every saturation down, with a ring on the color that is set.
    pub fn palette(&mut self, hue: f32, saturation: f32) {
        let paint = |x: i32, y: i32| {
            let hue = (x & !1) as f32 / W * 360.0;
            let t = ((y as f32 + 0.5) / H).clamp(0.0, 1.0) * 4.0;
            let i = (t as u32).min(3);
            let at = |step: u32| Colour::lamp(hue, 100.0 - 25.0 * step as f32);
            at(i).mix(at(i + 1), t - i as f32)
        };
        self.c.rect_with(0.0, 0.0, W, H, paint);
        let x = (hue / 360.0 * W).clamp(17.0, W - 17.0);
        let y = ((1.0 - saturation / 100.0) * H).clamp(17.0, H - 17.0);
        self.c.disc(x, y, 16.0, Colour::INK);
        self.c.disc(x, y, 13.5, Colour::WHITE);
        self.c.disc(x, y, 10.5, Colour::lamp(hue, saturation));
    }
}
