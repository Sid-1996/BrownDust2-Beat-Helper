//! The screen in front of the user.
//!
//! The detection regions are stored as fractions of the screen, so the
//! tool has to know how big the screen is to turn them back into pixels.
//! The size comes from the primary monitor; the DPI tells how far
//! Windows scales the interface.
//!
//! The process is DPI aware (`PER_MONITOR_AWARE_V2`), so the metrics are
//! the physical pixels of the screen and no scaling has to be applied a
//! second time.

use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

/// The size and the scaling of the primary monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    /// The width of the primary monitor in physical pixels.
    pub width: i32,
    /// The height of the primary monitor in physical pixels.
    pub height: i32,
    /// The scaling of the system (96 means 100 %).
    pub dpi: u32,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            width: 1920,
            height: 1080,
            dpi: 96,
        }
    }
}

impl Display {
    /// The size of the primary monitor and the scaling of the system.
    pub fn primary() -> Display {
        let (width, height) =
            unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let dpi = unsafe { GetDpiForSystem() };
        Display {
            width: if width > 0 { width } else { 1920 },
            height: if height > 0 { height } else { 1080 },
            dpi: if dpi > 0 { dpi } else { 96 },
        }
    }

    /// The scaling in percent (100 means no scaling).
    pub fn scale_percent(&self) -> u32 {
        self.dpi * 100 / 96
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_is_the_reference_resolution() {
        let d = Display::default();
        assert_eq!((d.width, d.height), (1920, 1080));
        assert_eq!(d.scale_percent(), 100);
    }

    #[test]
    fn the_scale_is_read_from_the_dpi() {
        let d = Display {
            width: 2560,
            height: 1440,
            dpi: 144,
        };
        assert_eq!(d.scale_percent(), 150);
    }
}
