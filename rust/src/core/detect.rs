//! Turning a captured frame into observations.
//!
//! Pure function: the same frame and the same profile always produce the
//! same observations. This is the pure version of the old `Frame::has`.

use crate::core::color::Color;
use crate::core::geometry::Rect;
use crate::core::profile::RuntimeProfile;
use crate::core::types::{ColorKind, Frame, Observation, RegionId};

/// True if any pixel inside `rect` is within `tolerance` of `color` on
/// every channel (AHK `PixelSearch` semantics).
pub fn has_color(frame: &Frame, rect: Rect, color: Color, tolerance: i32) -> bool {
    if frame.w == 0 {
        return false;
    }
    let Some((x0, y0, x1, y1)) = rect.clipped_to(frame.ox, frame.oy, frame.w, frame.h) else {
        return false;
    };
    for y in y0..y1 {
        let row = &frame.buf[y as usize * frame.stride..];
        for x in x0..x1 {
            let p = x as usize * 4;
            let sample = Color::rgb(row[p + 2], row[p + 1], row[p]);
            if color.matches(sample, tolerance) {
                return true;
            }
        }
    }
    false
}

/// The colours of one lane, found in a single pass over its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct LaneColors {
    pink: bool,
    blue: bool,
    green: bool,
}

/// Scan one lane once and report which of its colours are visible.
///
/// The old code searched the same lane three times (pink, then blue, then
/// green); one pass with three tests per pixel gives the same answer with
/// fewer memory reads.
fn scan_lane(frame: &Frame, rect: Rect, profile: &RuntimeProfile) -> LaneColors {
    let mut found = LaneColors::default();
    if frame.w == 0 {
        return found;
    }
    let Some((x0, y0, x1, y1)) = rect.clipped_to(frame.ox, frame.oy, frame.w, frame.h) else {
        return found;
    };
    let tol = profile.tolerance;
    for y in y0..y1 {
        let row = &frame.buf[y as usize * frame.stride..];
        for x in x0..x1 {
            let p = x as usize * 4;
            let sample = Color::rgb(row[p + 2], row[p + 1], row[p]);
            if !found.pink && profile.colors.pink.matches(sample, tol) {
                found.pink = true;
            }
            if !found.blue && profile.colors.blue.matches(sample, tol) {
                found.blue = true;
            }
            if !found.green && profile.colors.green.matches(sample, tol) {
                found.green = true;
            }
            if found.pink && found.blue && found.green {
                return found;
            }
        }
    }
    found
}

/// Look at every region of `frame` and report what is visible.
///
/// The order of the observations is fixed: rapid black, then pink, blue
/// and green for the left lane, then the same for the right lane.
pub fn detect(frame: &Frame, profile: &RuntimeProfile) -> Vec<Observation> {
    let left = scan_lane(frame, profile.regions.left, profile);
    let right = scan_lane(frame, profile.regions.right, profile);
    let rapid_black = has_color(
        frame,
        profile.regions.rapid,
        profile.colors.black,
        profile.tolerance,
    );
    vec![
        observation(RegionId::Rapid, ColorKind::Black, rapid_black),
        observation(RegionId::Left, ColorKind::Pink, left.pink),
        observation(RegionId::Right, ColorKind::Pink, right.pink),
        observation(RegionId::Left, ColorKind::Blue, left.blue),
        observation(RegionId::Right, ColorKind::Blue, right.blue),
        observation(RegionId::Left, ColorKind::Green, left.green),
        observation(RegionId::Right, ColorKind::Green, right.green),
    ]
}

/// One observation of a frame.
fn observation(region: RegionId, color: ColorKind, present: bool) -> Observation {
    Observation {
        region,
        color,
        note: color.note_kind(),
        present,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::color::{BLACK, BLUE, GREEN, PINK};
    use crate::core::types::Observations;

    /// A frame of `w` x `h` pixels whose top-left corner is at (ox, oy).
    fn frame(w: i32, h: i32, ox: i32, oy: i32) -> Frame {
        Frame {
            buf: vec![0x80; (w * h * 4) as usize],
            stride: (w * 4) as usize,
            w,
            h,
            ox,
            oy,
        }
    }

    /// Paint one pixel (BGRA order, like DXGI hands it out).
    fn paint(f: &mut Frame, x: i32, y: i32, c: Color) {
        let p = (y as usize * f.stride) + (x as usize * 4);
        f.buf[p] = c.b;
        f.buf[p + 1] = c.g;
        f.buf[p + 2] = c.r;
    }

    /// A profile whose regions are the whole picture.
    fn profile_for(f: &Frame) -> RuntimeProfile {
        let mut p = RuntimeProfile::default();
        p.regions.left = Rect::new(f.ox, f.oy, f.ox + f.w, f.oy + f.h);
        p.regions.right = p.regions.left;
        p.regions.rapid = p.regions.left;
        p
    }

    #[test]
    fn empty_frame_reports_nothing() {
        let f = frame(8, 8, 0, 0);
        let obs = detect(&f, &profile_for(&f));
        assert_eq!(obs.len(), 7);
        assert!(obs.iter().all(|o| !o.present), "{obs:?}");
    }

    #[test]
    fn colour_hit_is_reported_for_its_region() {
        let mut f = frame(8, 8, 0, 0);
        paint(&mut f, 3, 3, BLUE);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(0, 0, 4, 4);
        p.regions.right = Rect::new(4, 4, 8, 8);
        let obs = Observations::from_list(&detect(&f, &p));
        assert!(obs.left_blue);
        assert!(!obs.right_blue);
    }

    #[test]
    fn colour_outside_the_region_is_ignored() {
        let mut f = frame(8, 8, 0, 0);
        paint(&mut f, 7, 7, GREEN);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(0, 0, 4, 4);
        p.regions.right = Rect::new(4, 4, 8, 8);
        let obs = Observations::from_list(&detect(&f, &p));
        assert!(!obs.left_green);
        assert!(obs.right_green);
    }

    #[test]
    fn tolerance_boundary_is_inclusive() {
        let mut f = frame(4, 4, 0, 0);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(0, 0, 4, 4);
        p.regions.right = Rect::new(0, 0, 4, 4);
        p.regions.rapid = Rect::new(0, 0, 4, 4);

        paint(&mut f, 1, 1, Color::rgb(BLUE.r + 10, BLUE.g, BLUE.b));
        assert!(Observations::from_list(&detect(&f, &p)).left_blue);

        let mut f2 = frame(4, 4, 0, 0);
        paint(&mut f2, 1, 1, Color::rgb(BLUE.r + 11, BLUE.g, BLUE.b));
        assert!(!Observations::from_list(&detect(&f2, &p)).left_blue);
    }

    #[test]
    fn region_outside_the_picture_finds_nothing() {
        let f = frame(8, 8, 0, 0);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(100, 100, 200, 200);
        assert!(!Observations::from_list(&detect(&f, &p)).left_blue);
    }

    #[test]
    fn region_partly_outside_is_clipped() {
        let mut f = frame(8, 8, 0, 0);
        paint(&mut f, 7, 7, PINK);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(-10, -10, 8, 8);
        assert!(Observations::from_list(&detect(&f, &p)).left_pink);
    }

    #[test]
    fn two_regions_can_hit_at_the_same_time() {
        let mut f = frame(8, 8, 0, 0);
        paint(&mut f, 1, 1, GREEN);
        paint(&mut f, 6, 6, GREEN);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(0, 0, 4, 4);
        p.regions.right = Rect::new(4, 4, 8, 8);
        let obs = Observations::from_list(&detect(&f, &p));
        assert!(obs.left_green);
        assert!(obs.right_green);
    }

    #[test]
    fn picture_origin_shifts_the_region_lookup() {
        let mut f = frame(8, 8, 100, 200);
        paint(&mut f, 1, 1, BLACK);
        let mut p = profile_for(&f);
        p.regions.rapid = Rect::new(100, 200, 108, 208);
        assert!(Observations::from_list(&detect(&f, &p)).rapid_black);
    }

    #[test]
    fn zero_sized_picture_finds_nothing() {
        let f = Frame::default();
        let p = RuntimeProfile::default();
        let obs = Observations::from_list(&detect(&f, &p));
        assert!(!obs.rapid_black);
        assert!(!obs.left_blue);
    }

    #[test]
    fn palette_can_be_switched() {
        let mut f = frame(4, 4, 0, 0);
        paint(&mut f, 1, 1, PINK);
        let mut p = profile_for(&f);
        p.regions.left = Rect::new(0, 0, 4, 4);
        p.regions.right = Rect::new(0, 0, 4, 4);
        p.regions.rapid = Rect::new(0, 0, 4, 4);
        assert!(Observations::from_list(&detect(&f, &p)).left_pink);
        // Swap the palette: pink is now blue, so nothing matches any more.
        p.colors.pink = BLUE;
        p.colors.blue = PINK;
        assert!(!Observations::from_list(&detect(&f, &p)).left_pink);
    }
}
