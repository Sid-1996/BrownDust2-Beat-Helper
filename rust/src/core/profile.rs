//! Everything the tool knows about the game, in one place.
//!
//! The profile holds the detection regions, the colour palette, the key
//! mapping and the timings. Phase 1 only ever builds it from the current
//! settings, so the values are exactly the ones the old code had as
//! constants; moving them into a file is Phase 3 work.

use crate::core::color::{Color, BLACK, BLUE, GREEN, PINK};
use crate::core::geometry::Rect;

/// Win32 virtual-key code of the left tap key (Z).
///
/// The core only carries the plain number so that it stays free of the
/// `windows` crate; `inject` maps it back to a `VIRTUAL_KEY`.
pub const VK_LEFT_TAP: u16 = 0x5A;
/// Win32 virtual-key code of the left long-press partner (X).
pub const VK_LEFT_ALT: u16 = 0x58;
/// Win32 virtual-key code of the right tap key (/).
pub const VK_RIGHT_TAP: u16 = 0xBF;
/// Win32 virtual-key code of the right long-press partner (.).
pub const VK_RIGHT_ALT: u16 = 0xBE;

/// Every key this tool may hold, in the order `release_all` releases them.
pub const CANONICAL_KEYS: [u16; 4] = [VK_LEFT_TAP, VK_RIGHT_TAP, VK_LEFT_ALT, VK_RIGHT_ALT];

/// Default detection regions for 1920x1080 (same as `defaultCoords` in the
/// AHK script).
pub const DEFAULT_LEFT: Rect = Rect::new(122, 733, 322, 871);
pub const DEFAULT_RIGHT: Rect = Rect::new(1607, 741, 1830, 881);
pub const DEFAULT_RAPID: Rect = Rect::new(1605, 1065, 1797, 1079);

/// The three detection regions in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRegions {
    pub left: Rect,
    pub right: Rect,
    pub rapid: Rect,
}

/// The four colours of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub blue: Color,
    pub pink: Color,
    pub green: Color,
    pub black: Color,
}

/// The keys the tool presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyMap {
    pub left_tap: u16,
    pub left_alt: u16,
    pub right_tap: u16,
    pub right_alt: u16,
}

/// The timings of the decision layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timings {
    /// How long green may be missing before the held key is released.
    pub green_release_grace_ms: u64,
    /// Gap between the two keys of the rapid sequence.
    pub rapid_interval_ms: u64,
    /// How many rapid rounds are played at most.
    pub rapid_max: u32,
    /// Gap between the two keys of a long press.
    pub long_press_gap_ms: u64,
    /// How long the capture layer may wait for a new frame while sensing.
    pub frame_timeout_ms: u32,
    /// How long the capture layer may wait during the rapid sequence.
    pub rapid_frame_timeout_ms: u32,
    /// Settle time after a blue tap.
    pub tap_settle_ms: u64,
}

/// Which colours are detected at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnabledColors {
    pub blue: bool,
    pub pink: bool,
    pub green: bool,
}

/// What a blue tap does when the player is still holding the same key.
///
/// Windows has one merged keyboard state, so the tool cannot send an
/// independent tap for a key the player physically holds. The policy
/// decides how the tool hands the key over at a tight same-lane junction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapCollisionPolicy {
    /// Wait (bounded, stop-aware) for the player's physical release and
    /// then send a clean tap; if the key is still held when the wait ends,
    /// send an up/down edge pulse so the game sees a fresh press edge.
    WaitPulse,
    /// Never send an up while the player holds the key: only one extra
    /// down is injected. Zero risk of cutting the player's hold, but the
    /// game has to treat the repeated make as the hit.
    DownOnly,
    /// No tap arbitration: the legacy down+up is always sent.
    Legacy,
}

impl TapCollisionPolicy {
    /// Parse the settings-file spelling; an unknown value falls back to
    /// the shipped default.
    pub fn parse(value: &str) -> TapCollisionPolicy {
        match value.trim().to_ascii_lowercase().as_str() {
            "down_only" | "downonly" => TapCollisionPolicy::DownOnly,
            "legacy" | "off" => TapCollisionPolicy::Legacy,
            _ => TapCollisionPolicy::WaitPulse,
        }
    }

    /// The settings-file spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            TapCollisionPolicy::WaitPulse => "wait_pulse",
            TapCollisionPolicy::DownOnly => "down_only",
            TapCollisionPolicy::Legacy => "legacy",
        }
    }
}

/// The human/tool collaboration policy.
///
/// When enabled, the tool never injects a key-up for a key the player is
/// physically holding, so manual holds are not cut by the automation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Collaboration {
    /// The master switch of the arbitration.
    pub enabled: bool,
    /// How a blue tap colliding with a physical hold is handled.
    pub tap_policy: TapCollisionPolicy,
    /// How long the tap waits for the physical release before pulsing.
    pub handoff_wait_ms: u64,
}

impl Default for Collaboration {
    fn default() -> Self {
        Collaboration {
            enabled: true,
            tap_policy: TapCollisionPolicy::WaitPulse,
            handoff_wait_ms: 25,
        }
    }
}

/// Everything the decision layer needs to know about the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeProfile {
    pub regions: PixelRegions,
    pub colors: Palette,
    pub keys: KeyMap,
    pub timings: Timings,
    pub enabled: EnabledColors,
    /// Per-channel colour tolerance (the old `ColorVariation`).
    pub tolerance: i32,
    /// The human/tool collaboration policy (physical-key arbitration).
    pub collaboration: Collaboration,
}

impl Default for RuntimeProfile {
    /// The values the tool has always used.
    fn default() -> Self {
        RuntimeProfile {
            regions: PixelRegions {
                left: DEFAULT_LEFT,
                right: DEFAULT_RIGHT,
                rapid: DEFAULT_RAPID,
            },
            colors: Palette {
                blue: BLUE,
                pink: PINK,
                green: GREEN,
                black: BLACK,
            },
            keys: KeyMap {
                left_tap: VK_LEFT_TAP,
                left_alt: VK_LEFT_ALT,
                right_tap: VK_RIGHT_TAP,
                right_alt: VK_RIGHT_ALT,
            },
            timings: Timings {
                green_release_grace_ms: 50,
                rapid_interval_ms: 10,
                rapid_max: 80,
                long_press_gap_ms: 25,
                frame_timeout_ms: 100,
                rapid_frame_timeout_ms: 0,
                tap_settle_ms: 5,
            },
            enabled: EnabledColors {
                blue: true,
                pink: true,
                green: true,
            },
            tolerance: 10,
            collaboration: Collaboration::default(),
        }
    }
}

impl RuntimeProfile {
    /// The keys this profile may hold, in release order.
    pub fn canonical_keys(&self) -> [u16; 4] {
        [
            self.keys.left_tap,
            self.keys.right_tap,
            self.keys.left_alt,
            self.keys.right_alt,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_shipped_constants() {
        let p = RuntimeProfile::default();
        assert_eq!(p.regions.left, DEFAULT_LEFT);
        assert_eq!(p.regions.right, DEFAULT_RIGHT);
        assert_eq!(p.regions.rapid, DEFAULT_RAPID);
        assert_eq!(p.colors.blue, BLUE);
        assert_eq!(p.colors.pink, PINK);
        assert_eq!(p.colors.green, GREEN);
        assert_eq!(p.colors.black, BLACK);
        assert_eq!(p.timings.green_release_grace_ms, 50);
        assert_eq!(p.timings.rapid_interval_ms, 10);
        assert_eq!(p.timings.rapid_max, 80);
        assert_eq!(p.timings.long_press_gap_ms, 25);
        assert_eq!(p.timings.frame_timeout_ms, 100);
        assert_eq!(p.timings.tap_settle_ms, 5);
        assert_eq!(p.tolerance, 10);
    }

    #[test]
    fn default_keys_are_the_shipped_virtual_keys() {
        let p = RuntimeProfile::default();
        assert_eq!(p.keys.left_tap, 0x5A, "Z");
        assert_eq!(p.keys.left_alt, 0x58, "X");
        assert_eq!(p.keys.right_tap, 0xBF, "/");
        assert_eq!(p.keys.right_alt, 0xBE, ".");
        assert_eq!(p.canonical_keys(), CANONICAL_KEYS);
    }
}
