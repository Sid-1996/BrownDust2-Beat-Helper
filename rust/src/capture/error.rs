//! Why a capture attempt failed.

/// The reason a frame could not be captured.
#[derive(Debug)]
pub enum CaptureError {
    /// The duplication session was lost (display change, fullscreen switch).
    AccessLost,
    /// No output contains the primary monitor's origin.
    NoOutput,
    /// Windows refused the operation.
    Windows(windows::core::Error),
    /// A recorded fixture could not be read.
    Fixture(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::AccessLost => write!(f, "the duplication session was lost"),
            CaptureError::NoOutput => write!(f, "no output contains the primary monitor"),
            CaptureError::Windows(e) => write!(f, "{e}"),
            CaptureError::Fixture(e) => write!(f, "the fixture could not be read: {e}"),
        }
    }
}

impl std::error::Error for CaptureError {}

impl From<windows::core::Error> for CaptureError {
    fn from(e: windows::core::Error) -> Self {
        CaptureError::Windows(e)
    }
}
