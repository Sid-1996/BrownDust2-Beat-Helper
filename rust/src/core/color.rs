//! Colour comparison with a per-channel tolerance.

/// An RGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    /// Build a colour from its channels.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b }
    }

    /// True when `sample` is within `tolerance` on **every** channel.
    ///
    /// This is AHK's `PixelSearch` semantics: the tolerance is applied per
    /// channel, not as a distance in RGB space.
    pub fn matches(&self, sample: Color, tolerance: i32) -> bool {
        let (sr, sg, sb) = (sample.r as i32, sample.g as i32, sample.b as i32);
        let (cr, cg, cb) = (self.r as i32, self.g as i32, self.b as i32);
        (sr - cr).abs() <= tolerance && (sg - cg).abs() <= tolerance && (sb - cb).abs() <= tolerance
    }
}

/// The blue tap note.
pub const BLUE: Color = Color::rgb(0x11, 0x6A, 0xF6);
/// The pink long-press note.
pub const PINK: Color = Color::rgb(0xE5, 0x31, 0x72);
/// The green hold note.
pub const GREEN: Color = Color::rgb(0x5A, 0xC6, 0x94);
/// The black rapid marker.
pub const BLACK: Color = Color::rgb(0x00, 0x00, 0x07);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_is_exact_at_tolerance_zero() {
        assert!(BLUE.matches(BLUE, 0));
        assert!(!BLUE.matches(PINK, 0));
    }

    #[test]
    fn tolerance_is_applied_per_channel() {
        let near = Color::rgb(BLUE.r + 10, BLUE.g, BLUE.b);
        assert!(
            BLUE.matches(near, 10),
            "difference of exactly 10 must match"
        );
        let too_far = Color::rgb(BLUE.r + 11, BLUE.g, BLUE.b);
        assert!(
            !BLUE.matches(too_far, 10),
            "difference of 11 must not match"
        );
    }

    #[test]
    fn one_channel_out_of_range_is_enough_to_reject() {
        let off = Color::rgb(BLUE.r, BLUE.g + 11, BLUE.b);
        assert!(!BLUE.matches(off, 10));
    }

    #[test]
    fn palette_constants_keep_their_values() {
        assert_eq!(BLUE, Color::rgb(0x11, 0x6A, 0xF6));
        assert_eq!(PINK, Color::rgb(0xE5, 0x31, 0x72));
        assert_eq!(GREEN, Color::rgb(0x5A, 0xC6, 0x94));
        assert_eq!(BLACK, Color::rgb(0x00, 0x00, 0x07));
    }
}
