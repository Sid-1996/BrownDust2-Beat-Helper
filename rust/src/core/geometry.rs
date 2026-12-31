//! Rectangles in screen pixels and in normalised (0..1) coordinates.

/// A rectangle in screen pixels: `(x1, y1)` is the top-left corner and
/// `(x2, y2)` the bottom-right one (both exclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

impl Rect {
    /// Build a rectangle from its corners.
    pub const fn new(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        Rect { x1, y1, x2, y2 }
    }

    /// Width of the rectangle in pixels.
    pub fn width(&self) -> i32 {
        self.x2 - self.x1
    }

    /// Height of the rectangle in pixels.
    pub fn height(&self) -> i32 {
        self.y2 - self.y1
    }

    /// The part of this rectangle that lies inside a picture of `w` x `h`
    /// pixels whose top-left corner sits at `(ox, oy)`.
    ///
    /// `None` means the rectangle does not overlap the picture at all,
    /// which is the same "nothing to look at" case as the empty loop range
    /// of the old `Frame::has`.
    pub fn clipped_to(&self, ox: i32, oy: i32, w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
        let x0 = (self.x1 - ox).max(0);
        let x1 = (self.x2 - ox).min(w);
        let y0 = (self.y1 - oy).max(0);
        let y1 = (self.y2 - oy).min(h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some((x0, y0, x1, y1))
    }

    /// The same rectangle as a fraction of a `w` x `h` output.
    pub fn to_normalized(self, w: i32, h: i32) -> NormalizedRect {
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        NormalizedRect {
            x1: self.x1 as f32 / w,
            y1: self.y1 as f32 / h,
            x2: self.x2 as f32 / w,
            y2: self.y2 as f32 / h,
        }
    }
}

/// A rectangle as a fraction (0..1) of an output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalizedRect {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl NormalizedRect {
    /// The rectangle in the pixels of a `w` x `h` output.
    pub fn to_pixels(self, w: i32, h: i32) -> Rect {
        Rect::new(
            (self.x1 * w as f32).round() as i32,
            (self.y1 * h as f32).round() as i32,
            (self.x2 * w as f32).round() as i32,
            (self.y2 * h as f32).round() as i32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_to_returns_the_overlap() {
        let r = Rect::new(10, 10, 20, 20);
        assert_eq!(r.clipped_to(0, 0, 100, 100), Some((10, 10, 20, 20)));
    }

    #[test]
    fn clipped_to_cuts_at_the_picture_border() {
        let r = Rect::new(-5, -5, 200, 200);
        assert_eq!(r.clipped_to(0, 0, 100, 100), Some((0, 0, 100, 100)));
    }

    #[test]
    fn clipped_to_is_none_without_overlap() {
        let r = Rect::new(300, 300, 400, 400);
        assert_eq!(r.clipped_to(0, 0, 100, 100), None);
        let empty = Rect::new(10, 10, 10, 10);
        assert_eq!(empty.clipped_to(0, 0, 100, 100), None);
    }

    #[test]
    fn normalized_round_trip_keeps_the_pixels() {
        let r = Rect::new(122, 733, 322, 871);
        let n = r.to_normalized(1920, 1080);
        assert_eq!(n.to_pixels(1920, 1080), r);
    }
}
