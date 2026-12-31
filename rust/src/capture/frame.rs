//! From a captured desktop to a `core::types::Frame`.

use crate::core::profile::PixelRegions;
use crate::core::types::Frame;

/// The union of the three detection regions, clipped to the output.
///
/// The old code computed this the same way: the smallest rectangle that
/// holds all three regions, cut off at the screen borders.
pub fn bounding_box(regions: &PixelRegions, output: (i32, i32)) -> (i32, i32, i32, i32) {
    let x1 = regions.left.x1.min(regions.right.x1).min(regions.rapid.x1);
    let y1 = regions.left.y1.min(regions.right.y1).min(regions.rapid.y1);
    let x2 = regions.left.x2.max(regions.right.x2).max(regions.rapid.x2);
    let y2 = regions.left.y2.max(regions.right.y2).max(regions.rapid.y2);
    (x1.max(0), y1.max(0), x2.min(output.0), y2.min(output.1))
}

/// Copy a mapped staging texture into a frame.
///
/// The rows are copied one by one so the scan can assume a tight stride.
pub fn copy_rows(
    dst: &mut Frame,
    src: *const u8,
    src_stride: usize,
    width: i32,
    height: i32,
    ox: i32,
    oy: i32,
) {
    let row_bytes = (width * 4) as usize;
    dst.buf.resize(row_bytes * height as usize, 0);
    for y in 0..height as usize {
        // SAFETY: the caller guarantees that `src` holds `height` rows of
        // `src_stride` bytes and that `dst` was resized for `height` rows.
        unsafe {
            std::ptr::copy_nonoverlapping(
                src.add(y * src_stride),
                dst.buf.as_mut_ptr().add(y * row_bytes),
                row_bytes,
            );
        }
    }
    dst.stride = row_bytes;
    dst.w = width;
    dst.h = height;
    dst.ox = ox;
    dst.oy = oy;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::profile::{DEFAULT_LEFT, DEFAULT_RAPID, DEFAULT_RIGHT};

    #[test]
    fn bounding_box_holds_all_three_regions() {
        let regions = PixelRegions {
            left: DEFAULT_LEFT,
            right: DEFAULT_RIGHT,
            rapid: DEFAULT_RAPID,
        };
        let (x1, y1, x2, y2) = bounding_box(&regions, (1920, 1080));
        assert_eq!((x1, y1, x2, y2), (122, 733, 1830, 1079));
    }

    #[test]
    fn bounding_box_is_clipped_to_the_output() {
        let regions = PixelRegions {
            left: DEFAULT_LEFT,
            right: DEFAULT_RIGHT,
            rapid: DEFAULT_RAPID,
        };
        let (_, _, x2, y2) = bounding_box(&regions, (800, 600));
        assert_eq!((x2, y2), (800, 600));
    }
}
