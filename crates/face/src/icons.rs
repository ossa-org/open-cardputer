//! Icons as the strokes of a 24 by 24 drawing, read from path data and drawn as lines.

use crate::canvas::Canvas;
use crate::colour::Colour;

/// The pictures a thing can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Light,
    Lamp,
    Weather,
    Vacuum,
    Router,
    Plug,
    Phone,
    Off,
    Check,
    Cross,
    Thermometer,
    Gauge,
    Thing,
}

impl Icon {
    /// The icon for a kind of thing that a plugin names, when there is one.
    pub fn of_kind(kind: &str) -> Option<Self> {
        Some(match kind {
            "light" => Self::Light,
            "lamp" => Self::Lamp,
            "weather" => Self::Weather,
            "vacuum" => Self::Vacuum,
            "router" => Self::Router,
            "switch" | "plug" => Self::Plug,
            _ => return None,
        })
    }

    fn path(self) -> &'static str {
        match self {
            Self::Light => {
                "M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5M9 18h6M10 22h4"
            }
            Self::Lamp => {
                "M12 12v6M4.077 10.615A1 1 0 0 0 5 12h14a1 1 0 0 0 .923-1.385l-3.077-7.384A2 2 0 0 0 15 2H9a2 2 0 0 0-1.846 1.23ZM8 20a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v1a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1z"
            }
            Self::Weather => {
                "M12 2v2M4.93 4.93l1.41 1.41M20 12h2M19.07 4.93l-1.41 1.41M15.947 12.65a4 4 0 0 0-5.925-4.128M13 22H7a5 5 0 1 1 4.9-6H13a3 3 0 0 1 0 6"
            }
            Self::Vacuum => {
                "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0 -20M3 9.5h3.2a6.2 6.2 0 0 1 11.6 0h3.2M12 11.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0 -5"
            }
            Self::Router => {
                "M4 14h16a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2M6.01 18H6M10.01 18H10M15 10v4M17.84 7.17a4 4 0 0 0-5.66 0M20.66 4.34a8 8 0 0 0-11.31 0"
            }
            Self::Plug => {
                "M15.914 4a1.5 1.5 0 0 0-2.474-1.561l-9 9A1.5 1.5 0 0 0 5.5 14h4.002a.5.5 0 0 1 .471.666L8.086 20a1.5 1.5 0 0 0 2.475 1.56l9-9A1.5 1.5 0 0 0 18.5 10h-3.997a.5.5 0 0 1-.472-.667z"
            }
            Self::Phone => {
                "M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2v-16a2 2 0 0 1 2 -2M12 18h.01"
            }
            Self::Off => {
                "M12 20h.01M8.5 16.429a5 5 0 0 1 7 0M5 12.859a10 10 0 0 1 5.17-2.69M19 12.859a10 10 0 0 0-2.007-1.523M2 8.82a15 15 0 0 1 4.177-2.643M22 8.82a15 15 0 0 0-11.288-3.764M2 2l20 20"
            }
            Self::Check => "M20 6 9 17l-5-5",
            Self::Cross => "M18 6 6 18M6 6l12 12",
            Self::Thermometer => "M14 4v10.54a4 4 0 1 1-4 0V4a2 2 0 0 1 4 0Z",
            Self::Gauge => "M12 14l4-4M3.34 19a10 10 0 1 1 17.32 0",
            Self::Thing => {
                "M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16zM3.3 7l8.7 5l8.7-5M12 22v-10"
            }
        }
    }
}

impl Canvas {
    /// Draws an icon with its top left at `(x, y)`, `size` pixels wide, with a line of 2 in 24.
    pub fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32, colour: Colour) {
        let scale = size / 24.0;
        let lines = flatten(icon.path(), scale, x, y);
        self.strokes(&lines, 2.0 * scale, colour);
    }
}

struct Scanner<'a> {
    text: &'a [u8],
    at: usize,
}

impl Scanner<'_> {
    fn skip(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|c| *c == b' ' || *c == b',')
        {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let found = self
            .text
            .get(self.at)
            .copied()
            .filter(u8::is_ascii_alphabetic)?;
        self.at += 1;
        Some(found)
    }

    fn has_number(&mut self) -> bool {
        self.skip();
        self.text
            .get(self.at)
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.'))
    }

    fn number(&mut self) -> f32 {
        self.skip();
        let start = self.at;
        if matches!(self.text.get(self.at), Some(b'-' | b'+')) {
            self.at += 1;
        }
        let mut dot = false;
        while let Some(c) = self.text.get(self.at) {
            if c.is_ascii_digit() {
                self.at += 1;
            } else if *c == b'.' && !dot {
                dot = true;
                self.at += 1;
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.text[start..self.at])
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0.0)
    }

    fn flag(&mut self) -> bool {
        self.skip();
        let on = self.text.get(self.at) == Some(&b'1');
        self.at += 1;
        on
    }
}

/// Reads path data into lines of points, scaled and moved. A curve becomes short straight pieces.
pub(crate) fn flatten(data: &str, scale: f32, left: f32, top: f32) -> Vec<Vec<(f32, f32)>> {
    let mut scanner = Scanner {
        text: data.as_bytes(),
        at: 0,
    };
    let mut lines: Vec<Vec<(f32, f32)>> = Vec::new();
    let (mut at, mut start, mut last_control) =
        ((0.0f32, 0.0f32), (0.0f32, 0.0f32), None::<(f32, f32)>);
    let mut command = 0u8;
    loop {
        if !scanner.has_number() || command == 0 || matches!(command, b'z' | b'Z') {
            let Some(next) = scanner.command() else { break };
            command = next;
            if matches!(command, b'z' | b'Z') {
                if let Some(line) = lines.last_mut() {
                    line.push(start);
                }
                at = start;
                last_control = None;
                continue;
            }
        }
        let relative = command.is_ascii_lowercase();
        let base = if relative { at } else { (0.0, 0.0) };
        let mut control = None;
        match command.to_ascii_uppercase() {
            b'M' => {
                at = (base.0 + scanner.number(), base.1 + scanner.number());
                start = at;
                lines.push(vec![at]);
                command = if relative { b'l' } else { b'L' };
            }
            b'L' => {
                at = (base.0 + scanner.number(), base.1 + scanner.number());
                push(&mut lines, at);
            }
            b'H' => {
                at.0 = base.0 + scanner.number();
                push(&mut lines, at);
            }
            b'V' => {
                at.1 = base.1 + scanner.number();
                push(&mut lines, at);
            }
            b'C' | b'S' => {
                let first = if command.eq_ignore_ascii_case(&b'S') {
                    last_control.map_or(at, |c| (2.0 * at.0 - c.0, 2.0 * at.1 - c.1))
                } else {
                    (base.0 + scanner.number(), base.1 + scanner.number())
                };
                let second = (base.0 + scanner.number(), base.1 + scanner.number());
                let end = (base.0 + scanner.number(), base.1 + scanner.number());
                curve(&mut lines, at, first, second, end);
                control = Some(second);
                at = end;
            }
            b'A' => {
                let (rx, ry, turn) = (scanner.number(), scanner.number(), scanner.number());
                let (large, sweep) = (scanner.flag(), scanner.flag());
                let end = (base.0 + scanner.number(), base.1 + scanner.number());
                arc(&mut lines, at, (rx, ry, turn), (large, sweep), end);
                at = end;
            }
            _ => break,
        }
        last_control = control;
    }
    for point in lines.iter_mut().flatten() {
        *point = (left + point.0 * scale, top + point.1 * scale);
    }
    lines
}

fn push(lines: &mut Vec<Vec<(f32, f32)>>, point: (f32, f32)) {
    match lines.last_mut() {
        Some(line) => line.push(point),
        None => lines.push(vec![point]),
    }
}

fn curve(
    lines: &mut Vec<Vec<(f32, f32)>>,
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
    d: (f32, f32),
) {
    const PIECES: usize = 12;
    for i in 1..=PIECES {
        let t = i as f32 / PIECES as f32;
        let u = 1.0 - t;
        let weight = |p: f32, q: f32, r: f32, s: f32| {
            u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
        };
        push(
            lines,
            (weight(a.0, b.0, c.0, d.0), weight(a.1, b.1, c.1, d.1)),
        );
    }
}

/// An elliptical arc by the endpoint rules of SVG.
fn arc(
    lines: &mut Vec<Vec<(f32, f32)>>,
    from: (f32, f32),
    shape: (f32, f32, f32),
    flags: (bool, bool),
    to: (f32, f32),
) {
    let (mut rx, mut ry) = (shape.0.abs(), shape.1.abs());
    if from == to {
        return;
    }
    if rx == 0.0 || ry == 0.0 {
        push(lines, to);
        return;
    }
    let (sin, cos) = shape.2.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let grow = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if grow > 1.0 {
        rx *= grow.sqrt();
        ry *= grow.sqrt();
    }
    let top = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let bottom = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let sign = if flags.0 == flags.1 { -1.0 } else { 1.0 };
    let factor = sign * (top / bottom).max(0.0).sqrt();
    let (cx1, cy1) = (factor * rx * y1 / ry, -factor * ry * x1 / rx);
    let centre = (
        cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0,
        sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0,
    );
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let start = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut sweep = angle(
        (x1 - cx1) / rx,
        (y1 - cy1) / ry,
        (-x1 - cx1) / rx,
        (-y1 - cy1) / ry,
    );
    if !flags.1 && sweep > 0.0 {
        sweep -= std::f32::consts::TAU;
    } else if flags.1 && sweep < 0.0 {
        sweep += std::f32::consts::TAU;
    }
    let pieces = ((sweep.abs() * rx.max(ry)).ceil() as usize).clamp(4, 24);
    for i in 1..=pieces {
        let a = start + sweep * i as f32 / pieces as f32;
        let (s, c) = a.sin_cos();
        push(
            lines,
            (
                centre.0 + rx * c * cos - ry * s * sin,
                centre.1 + rx * c * sin + ry * s * cos,
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_data_becomes_lines() {
        let lines = flatten("M1 2 3 4h2v1ZM10 10l5 5", 2.0, 100.0, 0.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0][0], (102.0, 4.0));
        assert_eq!(lines[0][1], (106.0, 8.0));
        assert_eq!(lines[0][2], (110.0, 8.0));
        assert_eq!(lines[0][3], (110.0, 10.0));
        assert_eq!(lines[0].last(), Some(&(102.0, 4.0)));
        assert_eq!(lines[1], vec![(120.0, 20.0), (130.0, 30.0)]);
    }

    #[test]
    fn an_arc_reaches_its_end_on_the_circle() {
        let lines = flatten("M0 0a5 5 0 0 1 10 0", 1.0, 0.0, 0.0);
        let end = lines[0].last().copied().expect("end");
        assert!((end.0 - 10.0).abs() < 0.01 && end.1.abs() < 0.01);
        let top = lines[0].iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!((top + 5.0).abs() < 0.2, "{top}");
        let small = flatten(
            "M0 0A1 1 0 0 0 0 0M0 0A0 5 0 0 0 4 4A1 1 0 1 1 9 9",
            1.0,
            0.0,
            0.0,
        );
        assert_eq!(small.len(), 2);
    }

    #[test]
    fn smooth_curves_follow_the_last_control_point() {
        let lines = flatten("M0 0c0 5 5 5 5 0s5 -5 5 0", 1.0, 0.0, 0.0);
        let upper = lines[0].iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let lower = lines[0].iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!(upper > 3.0 && lower < -3.0);
        assert!(flatten("", 1.0, 0.0, 0.0).is_empty());
        assert_eq!(flatten("L 3 4", 1.0, 0.0, 0.0), vec![vec![(3.0, 4.0)]]);
        assert!(flatten("M0 0 Q1 1 2 2", 1.0, 0.0, 0.0)[0].len() == 1);
    }

    #[test]
    fn every_icon_draws_something_inside_its_box() {
        for icon in [
            Icon::Light,
            Icon::Lamp,
            Icon::Weather,
            Icon::Vacuum,
            Icon::Router,
            Icon::Plug,
            Icon::Phone,
            Icon::Off,
            Icon::Check,
            Icon::Cross,
            Icon::Thermometer,
            Icon::Gauge,
            Icon::Thing,
        ] {
            let mut canvas = Canvas::new();
            canvas.icon(icon, 100.0, 50.0, 24.0, Colour::WHITE);
            let mut count = 0;
            for y in 0..135 {
                for x in 0..240 {
                    if canvas.rgb(x, y) != [0, 0, 0] {
                        count += 1;
                        assert!(
                            (98..128).contains(&x) && (48..76).contains(&y),
                            "{icon:?} {x} {y}"
                        );
                    }
                }
            }
            assert!(count > 20, "{icon:?}");
        }
    }

    #[test]
    fn kinds_find_their_icons() {
        assert_eq!(Icon::of_kind("light"), Some(Icon::Light));
        assert_eq!(Icon::of_kind("vacuum"), Some(Icon::Vacuum));
        assert_eq!(Icon::of_kind("switch"), Some(Icon::Plug));
        assert_eq!(Icon::of_kind("lamp"), Some(Icon::Lamp));
        assert_eq!(Icon::of_kind("router"), Some(Icon::Router));
        assert_eq!(Icon::of_kind("weather"), Some(Icon::Weather));
        assert_eq!(Icon::of_kind("koi-pond"), None);
    }
}
