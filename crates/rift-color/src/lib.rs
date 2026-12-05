//! sRGB colour shared by the theme (rift-core) and the GPU renderer
//! (rift-renderer), with no other dependency than serde, so the renderer
//! builds for the phone without rift-core.

use serde::{Deserialize, Serialize};

/// sRGB color with straight alpha, 0..=1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);

    /// Parse `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn hex(s: &str) -> Result<Self, ColorParseError> {
        let h = s.trim().trim_start_matches('#');
        // from_str_radix would accept a leading `+` (`#+12345`)
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ColorParseError(s.into()));
        }
        let (r, g, b, a) = match h.len() {
            3 => {
                let v = u16::from_str_radix(h, 16).map_err(|_| ColorParseError(s.into()))?;
                let e = |x: u16| (x | (x << 4)) as f32 / 255.0;
                (e((v >> 8) & 0xf), e((v >> 4) & 0xf), e(v & 0xf), 1.0)
            }
            6 | 8 => {
                let v = u64::from_str_radix(h, 16).map_err(|_| ColorParseError(s.into()))?;
                let v = if h.len() == 6 { (v << 8) | 0xff } else { v };
                (
                    ((v >> 24) & 0xff) as f32 / 255.0,
                    ((v >> 16) & 0xff) as f32 / 255.0,
                    ((v >> 8) & 0xff) as f32 / 255.0,
                    (v & 0xff) as f32 / 255.0,
                )
            }
            _ => return Err(ColorParseError(s.into())),
        };
        Ok(Self { r, g, b, a })
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// Linear interpolation toward `other` in sRGB space, `t` clamped to 0..=1.
    /// `t == 0` is `self`, `t == 1` is `other`. Alpha is mixed too.
    pub fn mix(self, other: Color, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self {
            r: l(self.r, other.r),
            g: l(self.g, other.g),
            b: l(self.b, other.b),
            a: l(self.a, other.a),
        }
    }

    /// WCAG 2.x relative luminance (0 = black, 1 = white). Alpha is ignored.
    pub fn luminance(self) -> f32 {
        let c = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * c(self.r) + 0.7152 * c(self.g) + 0.0722 * c(self.b)
    }

    /// WCAG 2.x contrast ratio against `other`, 1.0..=21.0. Alpha is ignored.
    pub fn contrast(self, other: Color) -> f32 {
        let (x, y) = (self.luminance(), other.luminance());
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// This colour as text on `bg` with at least `ratio` contrast
    /// (`minimum_contrast`): unchanged when it already has it, else mixed
    /// toward white or black, whichever reaches the ratio with the smaller
    /// change (the one with more contrast when neither does). Alpha is kept.
    pub fn with_min_contrast(self, bg: Color, ratio: f32) -> Color {
        if ratio <= 1.0 || self.contrast(bg) >= ratio {
            return self;
        }
        // the least mix toward `end` that reaches the ratio: (mix, colour),
        // or None when even `end` itself falls short
        let toward = |end: Color| {
            if end.contrast(bg) < ratio {
                return None;
            }
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..16 {
                let mid = (lo + hi) / 2.0;
                if self.mix(end, mid).contrast(bg) >= ratio {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            Some((hi, self.mix(end, hi).with_alpha(self.a)))
        };
        match (toward(Color::WHITE), toward(Color::BLACK)) {
            (Some((tw, white)), Some((tb, black))) => {
                if tb < tw {
                    black
                } else {
                    white
                }
            }
            (Some((_, c)), None) | (None, Some((_, c))) => c,
            // no colour reaches it: the extreme with more contrast
            (None, None) if Color::BLACK.contrast(bg) > Color::WHITE.contrast(bg) => {
                Color::BLACK.with_alpha(self.a)
            }
            (None, None) => Color::WHITE.with_alpha(self.a),
        }
    }

    pub fn to_hex(self) -> String {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.a >= 1.0 {
            format!("#{:02x}{:02x}{:02x}", b(self.r), b(self.g), b(self.b))
        } else {
            format!(
                "#{:02x}{:02x}{:02x}{:02x}",
                b(self.r),
                b(self.g),
                b(self.b),
                b(self.a)
            )
        }
    }
}

#[derive(Debug)]
pub struct ColorParseError(pub String);

impl std::fmt::Display for ColorParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid color: {:?}", self.0)
    }
}
impl std::error::Error for ColorParseError {}

impl TryFrom<String> for Color {
    type Error = ColorParseError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Color::hex(&s)
    }
}
impl From<Color> for String {
    fn from(c: Color) -> String {
        c.to_hex()
    }
}
