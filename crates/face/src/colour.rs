//! Colours as the screen has them: 8 bits a channel and an opacity, packed to RGB565 only when
//! they are written.

/// A colour with an opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Colour {
    pub const WHITE: Self = Self::hex(0xffffff);
    pub const BLACK: Self = Self::hex(0x000000);
    pub const SOFT: Self = Self::hex(0xa6a6a6);
    pub const INK: Self = Self::hex(0x100c06);
    pub const BLUE: Self = Self::hex(0x409cff);
    pub const ORANGE: Self = Self::hex(0xff9f0a);
    pub const WARNING: Self = Self::hex(0xffb340);
    pub const GREY: Self = Self::hex(0xd9d9d9);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn hex(value: u32) -> Self {
        Self::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }

    /// The same colour with another opacity, from 0 to 255.
    pub const fn alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// From hue in degrees, and saturation and lightness in percent.
    pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Self {
        let (s, l) = (
            saturation.clamp(0.0, 100.0) / 100.0,
            lightness.clamp(0.0, 100.0) / 100.0,
        );
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let h = hue.rem_euclid(360.0) / 60.0;
        let x = chroma * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let m = l - chroma / 2.0;
        let byte = |v: f32| ((v + m) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        Self::rgb(byte(r), byte(g), byte(b))
    }

    /// The color a lamp gives with this hue and saturation, as the portal mixes it.
    pub fn lamp(hue: f32, saturation: f32) -> Self {
        Self::hsl(hue, saturation, 100.0 - saturation * 0.36)
    }

    /// How light of a temperature in kelvins looks, from a candle to a clear sky.
    pub fn warm(kelvins: f32) -> Self {
        let share = ((kelvins - 2000.0) / 4500.0).clamp(0.0, 1.0);
        let (low, mid, high) = (
            [255.0, 180.0, 92.0],
            [255.0, 244.0, 226.0],
            [207.0, 226.0, 255.0],
        );
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
            let one = |i: usize| (a[i] + (b[i] - a[i]) * t).round() as u8;
            Self::rgb(one(0), one(1), one(2))
        };
        if share < 0.5 {
            mix(low, mid, share * 2.0)
        } else {
            mix(mid, high, share * 2.0 - 1.0)
        }
    }

    /// Linear mix of two colours in RGB, `t` from 0 to 1.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self::rgb(
            one(self.r, other.r),
            one(self.g, other.g),
            one(self.b, other.b),
        )
    }
}

/// Packs 8 bits a channel into RGB565.
pub fn pack(r: u8, g: u8, b: u8) -> u16 {
    let five = |v: u8| (u16::from(v) * 31 + 127) / 255;
    let six = |v: u8| (u16::from(v) * 63 + 127) / 255;
    (five(r) << 11) | (six(g) << 5) | five(b)
}

/// Unpacks RGB565 into 8 bits a channel.
pub fn unpack(value: u16) -> [u8; 3] {
    let (r, g, b) = ((value >> 11) & 31, (value >> 5) & 63, value & 31);
    [
        ((r << 3) | (r >> 2)) as u8,
        ((g << 2) | (g >> 4)) as u8,
        ((b << 3) | (b >> 2)) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packing_keeps_black_and_white() {
        assert_eq!(pack(0, 0, 0), 0);
        assert_eq!(pack(255, 255, 255), 0xffff);
        assert_eq!(unpack(0xffff), [255, 255, 255]);
        assert_eq!(unpack(0), [0, 0, 0]);
    }

    #[test]
    fn hsl_gives_the_primaries() {
        assert_eq!(Colour::hsl(0.0, 100.0, 50.0), Colour::rgb(255, 0, 0));
        assert_eq!(Colour::hsl(120.0, 100.0, 50.0), Colour::rgb(0, 255, 0));
        assert_eq!(Colour::hsl(240.0, 100.0, 50.0), Colour::rgb(0, 0, 255));
        assert_eq!(Colour::hsl(180.0, 100.0, 50.0), Colour::rgb(0, 255, 255));
        assert_eq!(Colour::hsl(60.0, 100.0, 50.0), Colour::rgb(255, 255, 0));
        assert_eq!(Colour::hsl(300.0, 100.0, 50.0), Colour::rgb(255, 0, 255));
        assert_eq!(Colour::lamp(10.0, 0.0), Colour::WHITE);
    }

    #[test]
    fn warmth_runs_from_a_candle_to_a_sky() {
        assert_eq!(Colour::warm(2000.0), Colour::rgb(255, 180, 92));
        assert_eq!(Colour::warm(4250.0), Colour::rgb(255, 244, 226));
        assert_eq!(Colour::warm(6500.0), Colour::rgb(207, 226, 255));
        assert_eq!(Colour::warm(0.0), Colour::warm(2000.0));
    }

    #[test]
    fn mixing_goes_from_one_to_the_other() {
        assert_eq!(Colour::BLACK.mix(Colour::WHITE, 0.0), Colour::BLACK);
        assert_eq!(Colour::BLACK.mix(Colour::WHITE, 1.0), Colour::WHITE);
        assert_eq!(Colour::WHITE.alpha(10).a, 10);
    }
}
