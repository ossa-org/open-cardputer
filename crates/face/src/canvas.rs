//! The screen: 240 by 135 pixels in RGB565, in one buffer. Everything is drawn with coverage, so
//! edges are smooth, and nothing is ever written outside the buffer.

use crate::colour::{Colour, pack, unpack};

pub const WIDTH: usize = 240;
pub const HEIGHT: usize = 135;

/// A part of the screen, in pixels of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const WHOLE: Area = Area {
    left: 0,
    top: 0,
    right: WIDTH as i32,
    bottom: HEIGHT as i32,
};

/// Where drawing is moved to and where it is allowed. See [`Canvas::state`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    clip: Area,
    origin: (i32, i32),
}

/// The one buffer of the screen, `WIDTH * HEIGHT` pixels of 2 bytes.
#[derive(Debug)]
pub struct Canvas {
    pixels: Box<[u16]>,
    state: State,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            pixels: vec![0; WIDTH * HEIGHT].into_boxed_slice(),
            state: State {
                clip: WHOLE,
                origin: (0, 0),
            },
        }
    }

    /// The pixels, row by row from the top left.
    pub fn pixels(&self) -> &[u16] {
        &self.pixels
    }

    /// One pixel as 8 bits a channel. A place outside the screen is black.
    pub fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        self.pixels
            .get(y * WIDTH + x)
            .filter(|_| x < WIDTH)
            .map_or([0; 3], |value| unpack(*value))
    }

    /// Paints all of the screen, ignoring the clip and the origin.
    pub fn clear(&mut self, colour: Colour) {
        let value = pack(colour.r, colour.g, colour.b);
        self.pixels.fill(value);
    }

    /// What to give to [`Canvas::restore`] when a moved or clipped part is done.
    pub fn state(&self) -> State {
        self.state
    }

    pub fn restore(&mut self, state: State) {
        self.state = state;
    }

    /// Moves what follows by whole pixels.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        self.state.origin.0 += dx;
        self.state.origin.1 += dy;
    }

    /// Keeps what follows inside a rectangle, in the moved coordinates.
    pub fn clip(&mut self, x: i32, y: i32, width: i32, height: i32) {
        let (ox, oy) = self.state.origin;
        let clip = self.state.clip;
        self.state.clip = Area {
            left: clip.left.max(x + ox),
            top: clip.top.max(y + oy),
            right: clip.right.min(x + width + ox),
            bottom: clip.bottom.min(y + height + oy),
        };
    }

    /// Shades the pixels of a box. `cover` takes the top left of a pixel in the moved coordinates
    /// and gives how much of it the shape covers, from 0 to 1. `paint` gives its colour.
    pub(crate) fn shade(
        &mut self,
        bounds: [f32; 4],
        cover: impl Fn(f32, f32) -> f32,
        paint: impl Fn(i32, i32) -> Colour,
    ) {
        let (ox, oy) = self.state.origin;
        let clip = self.state.clip;
        let left = (bounds[0].floor() as i32 + ox).max(clip.left);
        let top = (bounds[1].floor() as i32 + oy).max(clip.top);
        let right = (bounds[2].ceil() as i32 + ox).min(clip.right);
        let bottom = (bounds[3].ceil() as i32 + oy).min(clip.bottom);
        for y in top..bottom {
            for x in left..right {
                let (lx, ly) = (x - ox, y - oy);
                let amount = cover(lx as f32, ly as f32);
                if amount > 0.0 {
                    let colour = paint(lx, ly);
                    self.blend(x, y, colour, (amount.min(1.0) * 255.0 + 0.5) as u32);
                }
            }
        }
    }

    fn blend(&mut self, x: i32, y: i32, colour: Colour, coverage: u32) {
        let alpha = coverage * u32::from(colour.a) / 255;
        if alpha == 0 {
            return;
        }
        let at = y as usize * WIDTH + x as usize;
        if alpha >= 255 {
            self.pixels[at] = pack(colour.r, colour.g, colour.b);
            return;
        }
        let behind = unpack(self.pixels[at]);
        let mix = |top: u8, below: u8| {
            ((u32::from(top) * alpha + u32::from(below) * (255 - alpha) + 127) / 255) as u8
        };
        self.pixels[at] = pack(
            mix(colour.r, behind[0]),
            mix(colour.g, behind[1]),
            mix(colour.b, behind[2]),
        );
    }

    /// Writes a bitmap of coverage with its top left at a place.
    pub(crate) fn mask(&mut self, x: i32, y: i32, width: usize, alpha: &[u8], colour: Colour) {
        if width == 0 {
            return;
        }
        let (ox, oy) = self.state.origin;
        let clip = self.state.clip;
        for (row, line) in alpha.chunks(width).enumerate() {
            let py = y + row as i32 + oy;
            if py < clip.top || py >= clip.bottom {
                continue;
            }
            for (column, value) in line.iter().enumerate() {
                let px = x + column as i32 + ox;
                if *value > 0 && px >= clip.left && px < clip.right {
                    self.blend(px, py, colour, u32::from(*value));
                }
            }
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, colour: Colour) {
        self.rect_with(x, y, width, height, move |_, _| colour);
    }

    /// A rectangle painted pixel by pixel.
    pub fn rect_with(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        paint: impl Fn(i32, i32) -> Colour,
    ) {
        let (right, bottom) = (x + width, y + height);
        let cover = move |px: f32, py: f32| {
            let across = (px + 1.0).min(right) - px.max(x);
            let down = (py + 1.0).min(bottom) - py.max(y);
            across.clamp(0.0, 1.0) * down.clamp(0.0, 1.0)
        };
        self.shade([x, y, right, bottom], cover, paint);
    }

    pub fn round_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        colour: Colour,
    ) {
        self.round_rect_with(x, y, width, height, radius, move |_, _| colour);
    }

    pub fn round_rect_with(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        paint: impl Fn(i32, i32) -> Colour,
    ) {
        let cover = move |px: f32, py: f32| round_rect_cover(px, py, x, y, width, height, radius);
        self.shade([x, y, x + width, y + height], cover, paint);
    }

    pub fn disc(&mut self, x: f32, y: f32, radius: f32, colour: Colour) {
        let cover = move |px: f32, py: f32| circle_cover(px, py, x, y, radius);
        self.shade(
            [x - radius, y - radius, x + radius, y + radius],
            cover,
            move |_, _| colour,
        );
    }

    /// Lines with round ends and corners. Each list of points is one line.
    pub fn strokes(&mut self, lines: &[Vec<(f32, f32)>], width: f32, colour: Colour) {
        let reach = width / 2.0;
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (x, y) in lines.iter().flatten() {
            bounds = [
                bounds[0].min(*x - reach),
                bounds[1].min(*y - reach),
                bounds[2].max(*x + reach),
                bounds[3].max(*y + reach),
            ];
        }
        if bounds[0] > bounds[2] {
            return;
        }
        let cover = move |px: f32, py: f32| {
            let (cx, cy) = (px + 0.5, py + 0.5);
            let mut nearest = f32::MAX;
            for line in lines {
                if let [only] = line.as_slice() {
                    nearest = nearest.min(distance(cx, cy, *only, *only));
                }
                for pair in line.windows(2) {
                    nearest = nearest.min(distance(cx, cy, pair[0], pair[1]));
                }
            }
            (reach + 0.5 - nearest).clamp(0.0, 1.0)
        };
        self.shade(bounds, cover, move |_, _| colour);
    }

    /// Fills a polygon.
    pub fn polygon(&mut self, points: &[(f32, f32)], colour: Colour) {
        let Some(first) = points.first() else { return };
        let mut bounds = [first.0, first.1, first.0, first.1];
        for (x, y) in points {
            bounds = [
                bounds[0].min(*x),
                bounds[1].min(*y),
                bounds[2].max(*x),
                bounds[3].max(*y),
            ];
        }
        let (left, top) = (bounds[0].floor(), bounds[1].floor());
        let width = (bounds[2].ceil() - left) as usize + 1;
        let height = (bounds[3].ceil() - top) as usize + 1;
        let mut raster = ab_glyph_rasterizer::Rasterizer::new(width, height);
        let at = |(x, y): &(f32, f32)| ab_glyph_rasterizer::point(x - left, y - top);
        for (i, point) in points.iter().enumerate() {
            raster.draw_line(at(point), at(&points[(i + 1) % points.len()]));
        }
        let mut alpha = vec![0u8; width * height];
        raster.for_each_pixel_2d(|x, y, value| {
            alpha[y as usize * width + x as usize] = (value * 255.0 + 0.5) as u8;
        });
        self.mask(left as i32, top as i32, width, &alpha, colour);
    }
}

/// How much of the pixel at `(px, py)` a rounded rectangle covers.
pub(crate) fn round_rect_cover(
    px: f32,
    py: f32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) -> f32 {
    let (half_w, half_h) = (width / 2.0, height / 2.0);
    let radius = radius.min(half_w).min(half_h);
    let dx = ((px + 0.5) - (x + half_w)).abs() - (half_w - radius);
    let dy = ((py + 0.5) - (y + half_h)).abs() - (half_h - radius);
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let inside = dx.max(dy).min(0.0);
    (0.5 - (outside + inside - radius)).clamp(0.0, 1.0)
}

/// How much of the pixel at `(px, py)` a circle covers.
pub(crate) fn circle_cover(px: f32, py: f32, x: f32, y: f32, radius: f32) -> f32 {
    let d = ((px + 0.5 - x).powi(2) + (py + 0.5 - y).powi(2)).sqrt();
    (radius + 0.5 - d).clamp(0.0, 1.0)
}

fn distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((x - a.0) * dx + (y - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    ((x - (a.0 + t * dx)).powi(2) + (y - (a.1 + t * dy)).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(canvas: &Canvas, x: usize, y: usize) -> bool {
        canvas.rgb(x, y) != [0, 0, 0]
    }

    #[test]
    fn the_buffer_is_one_screen() {
        let canvas = Canvas::new();
        assert_eq!(canvas.pixels().len() * 2, 64_800);
        assert_eq!(canvas.rgb(WIDTH, 0), [0, 0, 0]);
        assert_eq!(canvas.rgb(0, HEIGHT), [0, 0, 0]);
    }

    #[test]
    fn a_rectangle_covers_whole_pixels_fully_and_halves_partly() {
        let mut canvas = Canvas::new();
        canvas.rect(2.0, 2.0, 3.5, 2.0, Colour::WHITE);
        assert_eq!(canvas.rgb(3, 3), [255, 255, 255]);
        let edge = canvas.rgb(5, 3)[0];
        assert!((120..=135).contains(&edge), "{edge}");
        assert!(!lit(&canvas, 6, 3));
    }

    #[test]
    fn nothing_leaves_the_screen_or_the_clip() {
        let mut canvas = Canvas::new();
        canvas.rect(-50.0, -50.0, 1000.0, 1000.0, Colour::WHITE);
        assert!(lit(&canvas, 0, 0) && lit(&canvas, WIDTH - 1, HEIGHT - 1));
        canvas.clear(Colour::BLACK);
        let saved = canvas.state();
        canvas.translate(10, 10);
        canvas.clip(0, 0, 5, 5);
        canvas.rect(-20.0, -20.0, 100.0, 100.0, Colour::WHITE);
        canvas.restore(saved);
        assert!(lit(&canvas, 10, 10) && lit(&canvas, 14, 14));
        assert!(!lit(&canvas, 9, 10) && !lit(&canvas, 15, 14) && !lit(&canvas, 14, 15));
    }

    #[test]
    fn shapes_are_smooth_and_blend_with_what_is_behind() {
        let mut canvas = Canvas::new();
        canvas.disc(20.0, 20.0, 8.0, Colour::WHITE);
        assert!(lit(&canvas, 20, 20));
        assert!(!lit(&canvas, 20, 30));
        canvas.round_rect(40.0, 10.0, 30.0, 20.0, 6.0, Colour::WHITE);
        assert!(!lit(&canvas, 40, 10) && lit(&canvas, 55, 20));
        canvas.rect(100.0, 10.0, 10.0, 10.0, Colour::WHITE.alpha(128));
        let half = canvas.rgb(105, 15)[0];
        assert!((120..=135).contains(&half), "{half}");
    }

    #[test]
    fn lines_and_polygons_are_drawn() {
        let mut canvas = Canvas::new();
        canvas.strokes(
            &[vec![(10.0, 10.0), (50.0, 10.0)], vec![(80.0, 80.0)], vec![]],
            3.0,
            Colour::WHITE,
        );
        canvas.strokes(&[], 3.0, Colour::WHITE);
        assert!(lit(&canvas, 30, 10) && !lit(&canvas, 30, 20) && lit(&canvas, 80, 80));
        canvas.polygon(
            &[(100.0, 100.0), (120.0, 100.0), (110.0, 120.0)],
            Colour::WHITE,
        );
        canvas.polygon(&[], Colour::WHITE);
        assert!(lit(&canvas, 110, 104) && !lit(&canvas, 101, 118));
    }

    #[test]
    fn a_mask_is_clipped_like_the_rest() {
        let mut canvas = Canvas::new();
        canvas.mask(-1, -1, 3, &[255; 9], Colour::WHITE);
        canvas.mask(0, 0, 0, &[255; 9], Colour::WHITE);
        assert!(lit(&canvas, 0, 0) && lit(&canvas, 1, 1) && !lit(&canvas, 2, 2));
    }
}
