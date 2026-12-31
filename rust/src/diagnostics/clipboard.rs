//! Copying text into the Windows clipboard.
//!
//! The diagnostic summary is meant to be pasted into a bug report, so the
//! tool puts it into the clipboard itself. The Windows API is used
//! directly: the tool must not grow a dependency for this.

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

/// Put `text` into the clipboard.
pub fn copy_text(text: &str) -> Result<(), ClipboardError> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);

    unsafe {
        if OpenClipboard(None).is_err() {
            return Err(ClipboardError::Open);
        }
        let result = (|| -> Result<(), ClipboardError> {
            EmptyClipboard().map_err(|_| ClipboardError::Empty)?;
            let bytes = wide.len() * std::mem::size_of::<u16>();
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|_| ClipboardError::Memory)?;
            let handle = HGLOBAL(handle.0);
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                let _ = GlobalUnlock(handle);
                return Err(ClipboardError::Memory);
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
            let _ = GlobalUnlock(handle);
            // The clipboard owns the memory now.
            if SetClipboardData(13 /* CF_UNICODETEXT */, HANDLE(handle.0)).is_err() {
                return Err(ClipboardError::Set);
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Why the clipboard could not be written.
#[derive(Debug)]
pub enum ClipboardError {
    /// Another program holds the clipboard.
    Open,
    /// The clipboard could not be emptied.
    Empty,
    /// There was no memory for the text.
    Memory,
    /// Windows refused the data.
    Set,
}

impl std::fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClipboardError::Open => write!(f, "the clipboard is held by another program"),
            ClipboardError::Empty => write!(f, "the clipboard could not be emptied"),
            ClipboardError::Memory => write!(f, "there was no memory for the text"),
            ClipboardError::Set => write!(f, "windows refused the clipboard data"),
        }
    }
}

impl std::error::Error for ClipboardError {}
