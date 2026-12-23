//! Text in Inter, drawn with coverage. The outlines come from three small subsets of the font, and
//! a bounded cache keeps the glyphs that were drawn lately.

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::canvas::Canvas;
use crate::colour::Colour;

const REGULAR: &[u8] = include_bytes!("../fonts/Inter-400.ttf");
const MEDIUM: &[u8] = include_bytes!("../fonts/Inter-500.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../fonts/Inter-600.ttf");

const CACHE_BYTES: usize = 24 * 1024;
const CACHE_GLYPHS: usize = 160;

/// The weights of the font that are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
}

impl Weight {
    fn index(self) -> usize {
        self as usize
    }
}

/// Where the text is held to its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug)]
struct Glyph {
    weight: Weight,
    size: u8,
    id: u16,
    width: usize,
    left: i32,
    top: i32,
    alpha: Box<[u8]>,
    used: u64,
}

/// The font and the cache of glyphs that have been drawn.
pub struct Type {
    faces: [Face<'static>; 3],
    cache: Vec<Glyph>,
    bytes: usize,
    clock: u64,
}

impl std::fmt::Debug for Type {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Type")
            .field("glyphs", &self.cache.len())
            .field("bytes", &self.bytes)
            .finish()
    }
}

impl Default for Type {
    fn default() -> Self {
        Self::new()
    }
}

struct Outline {
    raster: Rasterizer,
    scale: f32,
    shift: (f32, f32),
    start: Point,
    last: Point,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> Point {
        point(
            x * self.scale - self.shift.0,
            -y * self.scale - self.shift.1,
        )
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = self.at(x, y);
        self.last = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.raster.draw_line(self.last, to);
        self.last = to;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (control, to) = (self.at(x1, y1), self.at(x, y));
        self.raster.draw_quad(self.last, control, to);
        self.last = to;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (one, two, to) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.raster.draw_cubic(self.last, one, two, to);
        self.last = to;
    }
    fn close(&mut self) {
        self.raster.draw_line(self.last, self.start);
        self.last = self.start;
    }
}

impl Type {
    pub fn new() -> Self {
        let parse = |bytes| Face::parse(bytes, 0).expect("the font is part of the program");
        Self {
            faces: [parse(REGULAR), parse(MEDIUM), parse(SEMIBOLD)],
            cache: Vec::new(),
            bytes: 0,
            clock: 0,
        }
    }

    /// How many bytes of glyphs are kept, and how many glyphs.
    pub fn cached(&self) -> (usize, usize) {
        (self.bytes, self.cache.len())
    }

    fn id(&self, weight: Weight, ch: char) -> GlyphId {
        let face = &self.faces[weight.index()];
        face.glyph_index(ch)
            .or_else(|| face.glyph_index('?'))
            .unwrap_or(GlyphId(0))
    }

    /// Whether the font has a picture for the character.
    #[cfg(test)]
    pub fn has(&self, ch: char) -> bool {
        self.faces[0].glyph_index(ch).is_some()
    }

    /// How wide the text is, in pixels.
    pub fn measure(&self, text: &str, size: f32, weight: Weight) -> f32 {
        let face = &self.faces[weight.index()];
        let scale = size / f32::from(face.units_per_em());
        text.chars()
            .map(|ch| f32::from(face.glyph_hor_advance(self.id(weight, ch)).unwrap_or(0)) * scale)
            .sum()
    }

    /// The text, shortened with an ellipsis until it fits. It reads no further than the room.
    pub fn cut(&self, text: &str, size: f32, weight: Weight, room: f32) -> String {
        let face = &self.faces[weight.index()];
        let scale = size / f32::from(face.units_per_em());
        let advance =
            |ch: char| f32::from(face.glyph_hor_advance(self.id(weight, ch)).unwrap_or(0)) * scale;
        let ellipsis = advance('…');
        let (mut width, mut keep) = (0.0, 0);
        for (at, ch) in text.char_indices() {
            width += advance(ch);
            if width > room {
                return format!("{}…", &text[..keep]);
            }
            if width + ellipsis <= room {
                keep = at + ch.len_utf8();
            }
        }
        text.to_owned()
    }

    /// The largest size from `size` down to 14 at which the text fits, or 14.
    pub fn fit(&self, text: &str, size: u8, room: f32, weight: Weight) -> u8 {
        let mut size = size;
        while size > 14 && self.measure(text, f32::from(size), weight) > room {
            size -= 1;
        }
        size
    }

    fn glyph(&mut self, weight: Weight, size: u8, ch: char) -> Option<usize> {
        let id = self.id(weight, ch).0;
        self.clock += 1;
        if let Some(found) = self
            .cache
            .iter()
            .position(|g| g.id == id && g.size == size && g.weight == weight)
        {
            self.cache[found].used = self.clock;
            return Some(found);
        }
        let face = &self.faces[weight.index()];
        let scale = f32::from(size) / f32::from(face.units_per_em());
        let bounds = face.glyph_bounding_box(GlyphId(id))?;
        let left = (f32::from(bounds.x_min) * scale).floor();
        let top = (-f32::from(bounds.y_max) * scale).floor();
        let width = ((f32::from(bounds.x_max) * scale).ceil() - left) as usize + 1;
        let height = ((-f32::from(bounds.y_min) * scale).ceil() - top) as usize + 1;
        let mut outline = Outline {
            raster: Rasterizer::new(width, height),
            scale,
            shift: (left, top),
            start: point(0.0, 0.0),
            last: point(0.0, 0.0),
        };
        face.outline_glyph(GlyphId(id), &mut outline)?;
        outline.close();
        let mut alpha = vec![0u8; width * height];
        outline.raster.for_each_pixel_2d(|x, y, value| {
            alpha[y as usize * width + x as usize] = (value * 255.0 + 0.5) as u8;
        });
        self.bytes += alpha.len();
        self.cache.push(Glyph {
            weight,
            size,
            id,
            width,
            left: left as i32,
            top: top as i32,
            alpha: alpha.into_boxed_slice(),
            used: self.clock,
        });
        self.trim();
        self.cache.iter().position(|g| g.used == self.clock)
    }

    fn trim(&mut self) {
        while self.cache.len() > 1 && (self.bytes > CACHE_BYTES || self.cache.len() > CACHE_GLYPHS)
        {
            let oldest = self
                .cache
                .iter()
                .enumerate()
                .min_by_key(|(_, g)| g.used)
                .map(|(at, _)| at)
                .unwrap_or(0);
            self.bytes -= self.cache.swap_remove(oldest).alpha.len();
        }
    }

    /// Draws text with its baseline at `y` and its edge or middle at `x`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        at: (f32, f32),
        size: u8,
        weight: Weight,
        colour: Colour,
        align: Align,
    ) {
        let width = self.measure(text, f32::from(size), weight);
        let mut pen = match align {
            Align::Left => at.0,
            Align::Center => at.0 - width / 2.0,
            Align::Right => at.0 - width,
        };
        let baseline = at.1.round() as i32;
        let scale = f32::from(size) / f32::from(self.faces[weight.index()].units_per_em());
        for ch in text.chars() {
            if let Some(found) = self.glyph(weight, size, ch) {
                let glyph = &self.cache[found];
                canvas.mask(
                    pen.round() as i32 + glyph.left,
                    baseline + glyph.top,
                    glyph.width,
                    &glyph.alpha,
                    colour,
                );
            }
            let id = self.id(weight, ch);
            pen += f32::from(
                self.faces[weight.index()]
                    .glyph_hor_advance(id)
                    .unwrap_or(0),
            ) * scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(canvas: &Canvas) -> usize {
        let mut count = 0;
        for y in 0..135 {
            for x in 0..240 {
                if canvas.rgb(x, y) != [0, 0, 0] {
                    count += 1;
                }
            }
        }
        count
    }

    #[test]
    fn the_font_has_what_the_screen_says() {
        let font = Type::new();
        for ch in "aZ09 °−✓…„”“”«»ąęłńóśźżćĄŁ ÄÖÜß éèçñ ЖдЁя ↑↓←→".chars()
        {
            assert!(font.has(ch), "{ch}");
        }
        assert!(!font.has('漢'));
    }

    #[test]
    fn text_is_measured_cut_and_fitted() {
        let font = Type::new();
        let wide = font.measure("Bedroom", 24.0, Weight::Medium);
        assert!(wide > 80.0 && wide < 140.0, "{wide}");
        assert!(
            font.measure("Bedroom", 24.0, Weight::Semibold)
                > font.measure("Bedroom", 24.0, Weight::Regular)
        );
        assert_eq!(font.cut("Kitchen", 24.0, Weight::Medium, 200.0), "Kitchen");
        let cut = font.cut(&"x".repeat(100), 24.0, Weight::Medium, 100.0);
        assert!(cut.ends_with('…') && font.measure(&cut, 24.0, Weight::Medium) <= 100.0);
        assert_eq!(font.cut("long", 24.0, Weight::Medium, 1.0), "…");
        assert_eq!(font.fit("1", 48, 200.0, Weight::Semibold), 48);
        let size = font.fit("a very long value indeed", 36, 100.0, Weight::Semibold);
        assert!((14..36).contains(&size));
        assert_eq!(font.fit(&"w".repeat(80), 36, 10.0, Weight::Semibold), 14);
    }

    #[test]
    fn text_is_drawn_inside_where_it_is_told() {
        let mut font = Type::new();
        let mut canvas = Canvas::new();
        font.draw(
            &mut canvas,
            "Hello",
            (10.0, 40.0),
            24,
            Weight::Medium,
            Colour::WHITE,
            Align::Left,
        );
        assert!(ink(&canvas) > 100);
        for y in 0..135 {
            for x in 0..240 {
                if canvas.rgb(x, y) != [0, 0, 0] {
                    assert!((9..90).contains(&x) && (18..48).contains(&y), "{x} {y}");
                }
            }
        }
        let mut right = Canvas::new();
        font.draw(
            &mut right,
            "Hello",
            (100.0, 40.0),
            24,
            Weight::Medium,
            Colour::WHITE,
            Align::Right,
        );
        let mut middle = Canvas::new();
        font.draw(
            &mut middle,
            "Hello",
            (100.0, 40.0),
            24,
            Weight::Medium,
            Colour::WHITE,
            Align::Center,
        );
        assert!(
            right.rgb(99, 35) != [0; 3]
                || right.rgb(98, 35) != [0; 3]
                || right.rgb(97, 35) != [0; 3]
        );
        assert!(middle.rgb(130, 35) == [0; 3] && right.rgb(101, 35) == [0; 3]);
    }

    #[test]
    fn what_the_font_lacks_is_drawn_as_a_question_mark_and_nothing_breaks() {
        let mut font = Type::new();
        let mut canvas = Canvas::new();
        font.draw(
            &mut canvas,
            "漢",
            (10.0, 40.0),
            24,
            Weight::Regular,
            Colour::WHITE,
            Align::Left,
        );
        let mut mark = Canvas::new();
        font.draw(
            &mut mark,
            "?",
            (10.0, 40.0),
            24,
            Weight::Regular,
            Colour::WHITE,
            Align::Left,
        );
        assert_eq!(canvas.pixels(), mark.pixels());
        font.draw(
            &mut canvas,
            " ",
            (10.0, 40.0),
            24,
            Weight::Regular,
            Colour::WHITE,
            Align::Left,
        );
    }

    #[test]
    fn the_cache_stays_within_its_bounds() {
        let mut font = Type::new();
        let mut canvas = Canvas::new();
        for size in 14..60 {
            font.draw(
                &mut canvas,
                "AbcdefghijklmnoprstuwyzĄĘŁŃÓŚŹŻ0123456789",
                (0.0, 60.0),
                size,
                Weight::Semibold,
                Colour::WHITE,
                Align::Left,
            );
            let (bytes, glyphs) = font.cached();
            assert!(
                bytes <= CACHE_BYTES && glyphs <= CACHE_GLYPHS,
                "{bytes} {glyphs}"
            );
        }
        font.draw(
            &mut canvas,
            "Ab",
            (0.0, 60.0),
            58,
            Weight::Semibold,
            Colour::WHITE,
            Align::Left,
        );
        assert!(font.cached().1 <= CACHE_GLYPHS);
        assert!(format!("{font:?}").contains("glyphs"));
    }
}
