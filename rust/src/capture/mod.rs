//! The capture layer: frames in, nothing else.
//!
//! Everything the decision layer needs is plain data, so the DXGI code can
//! be replaced by another `FrameSource` (a replay file, a test double)
//! without touching the core.

pub mod dxgi;
pub mod error;
pub mod fixture;
pub mod frame;

use crate::core::profile::PixelRegions;
use crate::core::types::Frame;

/// A source of composed desktop frames.
pub trait FrameSource {
    /// Acquire the next frame.
    ///
    /// `Ok(None)` means the screen did not change within `timeout_ms`, so
    /// the previous frame still stands.
    fn grab(
        &mut self,
        regions: &PixelRegions,
        timeout_ms: u32,
    ) -> Result<Option<&Frame>, error::CaptureError>;
}
