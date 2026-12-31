//! Writing and reading the recordings of the capture layer.
//!
//! The format itself lives in `core::fixture` (pure data); this module
//! only touches the disk.

use crate::capture::error::CaptureError;
use crate::capture::FrameSource;
use crate::core::fixture::{self, FixtureHeader};
use crate::core::profile::{PixelRegions, RuntimeProfile};
use crate::core::types::Frame;
use std::io::Write;

/// The environment variable that switches the recorder on (debug builds).
pub const RECORD_ENV: &str = "BD2_RECORD_FIXTURE";

/// Writes the captured frames to a fixture file.
///
/// Debug builds only: release builds never record anything.
pub struct Recorder {
    inner: Option<RecorderInner>,
}

struct RecorderInner {
    file: std::fs::File,
    header_written: bool,
}

impl Recorder {
    /// The recorder the worker should use, if recording was asked for.
    pub fn from_env() -> Recorder {
        let path = if cfg!(debug_assertions) {
            std::env::var_os(RECORD_ENV)
        } else {
            None
        };
        let inner = path.and_then(|p| {
            let file = std::fs::File::create(&p).ok()?;
            // A debug build only: the recorder is a debugging aid, so a
            // line on the console is enough here. The failures of the tool
            // itself travel through the event stream.
            eprintln!("recording frames to {}", p.to_string_lossy());
            Some(RecorderInner {
                file,
                header_written: false,
            })
        });
        Recorder { inner }
    }

    /// Append one frame to the fixture.
    pub fn record(&mut self, profile: &RuntimeProfile, frame: &Frame) {
        let Some(inner) = self.inner.as_mut() else {
            return;
        };
        if !inner.header_written {
            let header = FixtureHeader::from_profile(profile);
            let text = format!("{}\n{}\n", fixture::MAGIC, header.to_line());
            if inner.file.write_all(text.as_bytes()).is_err() {
                return;
            }
            inner.header_written = true;
        }
        let _ = inner.file.write_all(&fixture::encode_frame(frame));
    }
}

/// A frame source that replays a recorded fixture.
///
/// The same frames the tests use, so a recording can be replayed through
/// the real worker without a game and without DXGI.
pub struct FixtureSource {
    profile: RuntimeProfile,
    frames: Vec<Frame>,
    index: usize,
}

impl FixtureSource {
    /// Read a fixture from disk.
    pub fn open(path: &std::path::Path) -> Result<FixtureSource, CaptureError> {
        let bytes = std::fs::read(path).map_err(|e| CaptureError::Fixture(e.to_string()))?;
        let (header, frames) = fixture::decode_fixture(&bytes).map_err(CaptureError::Fixture)?;
        Ok(FixtureSource {
            profile: header.to_profile(),
            frames,
            index: 0,
        })
    }

    /// The settings the recording was made with.
    pub fn profile(&self) -> &RuntimeProfile {
        &self.profile
    }
}

impl FrameSource for FixtureSource {
    fn grab(
        &mut self,
        _regions: &PixelRegions,
        _timeout_ms: u32,
    ) -> Result<Option<&Frame>, CaptureError> {
        if self.index >= self.frames.len() {
            // The recording is over: the screen stands still, just like a
            // desktop nobody touches.
            return Ok(None);
        }
        let index = self.index;
        self.index += 1;
        Ok(Some(&self.frames[index]))
    }
}
