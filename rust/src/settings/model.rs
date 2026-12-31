//! The typed settings model of the tool.
//!
//! The model is the single source of truth of the settings. It is written
//! to `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml` and read back
//! from there. The ini file of the old AHK build is gone (decision of
//! 2027-01-01): the TOML file is the only file the tool owns.
//!
//! Everything that describes the game lives in a profile; the global
//! settings hold what belongs to the installation (language, log file,
//! behaviour switches). The model knows nothing about Windows: the pixel
//! rectangles of the runtime profile are derived from the normalised ones
//! with the size of the screen in front of the user.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::core::color::Color;
use crate::core::geometry::{NormalizedRect, Rect};
use crate::core::profile::{
    Collaboration as CoreCollaboration, EnabledColors as CoreEnabledColors, KeyMap as CoreKeyMap,
    Palette, PixelRegions, RuntimeProfile, TapCollisionPolicy as CoreTapPolicy,
    Timings as CoreTimings,
};

/// The version of the file format this build writes.
pub const SCHEMA_VERSION: u32 = 3;

/// The id of the profile the tool ships with.
pub const DEFAULT_PROFILE_ID: &str = "brown-dust-2";

/// The width of the resolution the shipped defaults were measured on.
pub const BASE_WIDTH: i32 = 1920;

/// The height of the resolution the shipped defaults were measured on.
pub const BASE_HEIGHT: i32 = 1080;

/// A rectangle as a fraction of the screen it was measured on.
///
/// `x1`/`x2` are fractions of the screen width, `y1`/`y2` fractions of
/// the screen height. The fractions do not depend on the resolution, so
/// the same value describes the region on a 1440p screen and on a 4K one.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct NormRect {
    /// Left edge, as a fraction of the screen width.
    pub x1: f64,
    /// Top edge, as a fraction of the screen height.
    pub y1: f64,
    /// Right edge, as a fraction of the screen width.
    pub x2: f64,
    /// Bottom edge, as a fraction of the screen height.
    pub y2: f64,
}

impl NormRect {
    /// The rectangle in the pixels of a screen of `w` x `h`.
    pub fn to_pixels(self, w: i32, h: i32) -> Rect {
        self.to_core().to_pixels(w, h)
    }

    /// The rectangle as a fraction of a screen of `w` x `h`.
    pub fn from_pixels(r: Rect, w: i32, h: i32) -> NormRect {
        NormRect::from_core(r.to_normalized(w, h))
    }

    /// The rectangle in the type the core works with.
    pub fn to_core(self) -> NormalizedRect {
        NormalizedRect {
            x1: self.x1 as f32,
            y1: self.y1 as f32,
            x2: self.x2 as f32,
            y2: self.y2 as f32,
        }
    }

    /// The rectangle from the type the core works with.
    pub fn from_core(n: NormalizedRect) -> NormRect {
        NormRect {
            x1: n.x1 as f64,
            y1: n.y1 as f64,
            x2: n.x2 as f64,
            y2: n.y2 as f64,
        }
    }
}

/// The three detection regions, as fractions of the screen.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Regions {
    /// The lane of the left hand.
    pub left: NormRect,
    /// The lane of the right hand.
    pub right: NormRect,
    /// The row of the rapid-hit markers.
    pub rapid: NormRect,
}

impl Regions {
    /// The regions the tool ships with, measured on 1920x1080.
    ///
    /// They are fractions of the screen, so they land on the same place
    /// on every resolution: the left lane starts at 6.4 % of the width
    /// and at 67.9 % of the height on every screen.
    pub fn defaults() -> Regions {
        Regions {
            left: NormRect::from_pixels(
                crate::core::profile::DEFAULT_LEFT,
                BASE_WIDTH,
                BASE_HEIGHT,
            ),
            right: NormRect::from_pixels(
                crate::core::profile::DEFAULT_RIGHT,
                BASE_WIDTH,
                BASE_HEIGHT,
            ),
            rapid: NormRect::from_pixels(
                crate::core::profile::DEFAULT_RAPID,
                BASE_WIDTH,
                BASE_HEIGHT,
            ),
        }
    }

    /// The regions in the pixels of a screen of `w` x `h`.
    pub fn to_pixels(self, w: i32, h: i32) -> PixelRegions {
        PixelRegions {
            left: self.left.to_pixels(w, h),
            right: self.right.to_pixels(w, h),
            rapid: self.rapid.to_pixels(w, h),
        }
    }
}

/// An RGB colour of the palette.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rgb {
    /// The red channel.
    pub r: u8,
    /// The green channel.
    pub g: u8,
    /// The blue channel.
    pub b: u8,
}

impl Rgb {
    /// The colour in the type the core works with.
    pub fn to_color(self) -> Color {
        Color::rgb(self.r, self.g, self.b)
    }
}

impl From<Color> for Rgb {
    fn from(c: Color) -> Rgb {
        Rgb {
            r: c.r,
            g: c.g,
            b: c.b,
        }
    }
}

/// Which colours are looked for at all.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnabledColors {
    /// The blue tap note.
    pub blue: bool,
    /// The pink long-press note.
    pub pink: bool,
    /// The green hold note.
    pub green: bool,
}

/// The palette of the game and the tolerance of the comparison.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Colors {
    /// The blue tap note.
    pub blue: Rgb,
    /// The pink long-press note.
    pub pink: Rgb,
    /// The green hold note.
    pub green: Rgb,
    /// The black rapid marker.
    pub black: Rgb,
    /// The per-channel tolerance of the comparison.
    pub tolerance: i32,
    /// Which colours are looked for.
    pub enabled: EnabledColors,
}

/// The keys the tool presses.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyMap {
    /// The key of a tap in the left lane.
    pub left_tap: u16,
    /// The second key of a long press in the left lane.
    pub left_alt: u16,
    /// The key of a tap in the right lane.
    pub right_tap: u16,
    /// The second key of a long press in the right lane.
    pub right_alt: u16,
}

impl KeyMap {
    /// The keys in the type the core works with.
    pub fn to_core(self) -> CoreKeyMap {
        CoreKeyMap {
            left_tap: self.left_tap,
            left_alt: self.left_alt,
            right_tap: self.right_tap,
            right_alt: self.right_alt,
        }
    }
}

/// The timings of the decision layer, in milliseconds.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Timings {
    /// How long green may be missing before the held key is released.
    pub green_release_grace_ms: u64,
    /// Gap between the two keys of the rapid sequence.
    pub rapid_interval_ms: u64,
    /// How many rapid rounds are played at most.
    pub rapid_max: u32,
    /// Gap between the two keys of a long press.
    pub long_press_gap_ms: u64,
    /// How long the capture layer may wait for a new frame.
    pub frame_timeout_ms: u32,
    /// How long the capture layer may wait during the rapid sequence.
    pub rapid_frame_timeout_ms: u32,
    /// Settle time after a blue tap.
    pub tap_settle_ms: u64,
}

impl Timings {
    /// The timings in the type the core works with.
    pub fn to_core(self) -> CoreTimings {
        CoreTimings {
            green_release_grace_ms: self.green_release_grace_ms,
            rapid_interval_ms: self.rapid_interval_ms,
            rapid_max: self.rapid_max,
            long_press_gap_ms: self.long_press_gap_ms,
            frame_timeout_ms: self.frame_timeout_ms,
            rapid_frame_timeout_ms: self.rapid_frame_timeout_ms,
            tap_settle_ms: self.tap_settle_ms,
        }
    }
}

/// Everything the tool knows about the game.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GameProfile {
    /// The name shown to the user.
    pub display_name: String,
    /// The version of the game the profile was made for.
    pub version: String,
    /// The detection regions.
    pub regions: Regions,
    /// The palette and the tolerance.
    pub colors: Colors,
    /// The keys that are pressed.
    pub keys: KeyMap,
    /// The timings of the decision layer.
    pub timings: Timings,
}

impl Default for GameProfile {
    fn default() -> Self {
        let runtime = RuntimeProfile::default();
        GameProfile {
            display_name: "Brown Dust 2".to_string(),
            version: "1.0".to_string(),
            regions: Regions::defaults(),
            colors: Colors {
                blue: runtime.colors.blue.into(),
                pink: runtime.colors.pink.into(),
                green: runtime.colors.green.into(),
                black: runtime.colors.black.into(),
                tolerance: runtime.tolerance,
                enabled: EnabledColors {
                    blue: runtime.enabled.blue,
                    pink: runtime.enabled.pink,
                    green: runtime.enabled.green,
                },
            },
            keys: KeyMap {
                left_tap: runtime.keys.left_tap,
                left_alt: runtime.keys.left_alt,
                right_tap: runtime.keys.right_tap,
                right_alt: runtime.keys.right_alt,
            },
            timings: Timings {
                green_release_grace_ms: runtime.timings.green_release_grace_ms,
                rapid_interval_ms: runtime.timings.rapid_interval_ms,
                rapid_max: runtime.timings.rapid_max,
                long_press_gap_ms: runtime.timings.long_press_gap_ms,
                frame_timeout_ms: runtime.timings.frame_timeout_ms,
                rapid_frame_timeout_ms: runtime.timings.rapid_frame_timeout_ms,
                tap_settle_ms: runtime.timings.tap_settle_ms,
            },
        }
    }
}

impl GameProfile {
    /// The profile the runtime works with, for a screen of `w` x `h`.
    ///
    /// The regions are the only part that depends on the screen: the
    /// fractions are turned back into the pixels of the display in front
    /// of the user.
    pub fn to_runtime(&self, w: i32, h: i32) -> RuntimeProfile {
        RuntimeProfile {
            regions: self.regions.to_pixels(w, h),
            colors: Palette {
                blue: self.colors.blue.to_color(),
                pink: self.colors.pink.to_color(),
                green: self.colors.green.to_color(),
                black: self.colors.black.to_color(),
            },
            keys: self.keys.to_core(),
            timings: self.timings.to_core(),
            enabled: CoreEnabledColors {
                blue: self.colors.enabled.blue,
                pink: self.colors.enabled.pink,
                green: self.colors.enabled.green,
            },
            tolerance: self.colors.tolerance,
            // Global behaviour, not profile data: `Settings::to_runtime`
            // overlays the user's collaboration settings afterwards.
            collaboration: CoreCollaboration::default(),
        }
    }
}

/// What a global hotkey does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HotkeyAction {
    /// Show or hide the detection overlays.
    ToggleOverlay,
    /// Start or stop the automation.
    ToggleAutomation,
    /// Restore the default regions.
    RestoreDefaults,
    /// Leave the tool.
    Exit,
}

impl HotkeyAction {
    /// Every action, in a fixed order.
    pub const ALL: [HotkeyAction; 4] = [
        HotkeyAction::ToggleOverlay,
        HotkeyAction::ToggleAutomation,
        HotkeyAction::RestoreDefaults,
        HotkeyAction::Exit,
    ];

    /// The name of the action, as it is written in the settings file.
    pub fn as_str(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "toggle_overlay",
            HotkeyAction::ToggleAutomation => "toggle_automation",
            HotkeyAction::RestoreDefaults => "restore_defaults",
            HotkeyAction::Exit => "exit",
        }
    }

    /// The action of a name, if there is one.
    pub fn from_str(name: &str) -> Option<HotkeyAction> {
        HotkeyAction::ALL.into_iter().find(|a| a.as_str() == name)
    }
}

/// One key the user can pick for an action.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyCandidate {
    /// The name of the key, as it is shown to the user ("F3").
    pub key: String,
    /// The virtual-key code of the key.
    pub vk: u32,
}

/// The hotkey of one action.
///
/// The candidates are a fixed, small list: the tool does not offer an
/// arbitrary combination, because a global hotkey that swallows a key the
/// game needs is worse than no hotkey at all. An action can also be
/// switched off completely.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyBinding {
    /// Whether the action has a hotkey at all.
    pub enabled: bool,
    /// The index of the candidate that is used.
    pub selected: usize,
    /// The keys the user can pick from.
    pub candidates: Vec<HotkeyCandidate>,
}

impl HotkeyBinding {
    /// The candidate that is used, if there is one.
    pub fn selected_candidate(&self) -> Option<&HotkeyCandidate> {
        self.candidates
            .get(self.selected)
            .or_else(|| self.candidates.first())
    }
}

fn candidate(key: &str, vk: u32) -> HotkeyCandidate {
    HotkeyCandidate {
        key: key.to_string(),
        vk,
    }
}

/// The hotkeys the tool ships with.
///
/// Every action keeps its old key first, so the behaviour does not change
/// for a user who never touches the settings.
pub fn default_hotkeys() -> BTreeMap<String, HotkeyBinding> {
    let mut map = BTreeMap::new();
    for (action, candidates) in [
        (
            HotkeyAction::ToggleOverlay,
            [
                candidate("F3", 0x72),
                candidate("F5", 0x74),
                candidate("F6", 0x75),
            ],
        ),
        (
            HotkeyAction::ToggleAutomation,
            [
                candidate("F4", 0x73),
                candidate("F7", 0x76),
                candidate("F8", 0x77),
            ],
        ),
        (
            HotkeyAction::RestoreDefaults,
            [
                candidate("F1", 0x70),
                candidate("F2", 0x71),
                candidate("F9", 0x78),
            ],
        ),
        (
            HotkeyAction::Exit,
            [
                candidate("F12", 0x7B),
                candidate("F10", 0x79),
                candidate("F11", 0x7A),
            ],
        ),
    ] {
        map.insert(
            action.as_str().to_string(),
            HotkeyBinding {
                enabled: true,
                selected: 0,
                candidates: candidates.to_vec(),
            },
        );
    }
    map
}

/// The human/tool collaboration settings.
///
/// The tool observes the player's physical key presses and withholds the
/// injected key-ups that would cut a manual hold. The tap policy only
/// matters at a tight same-lane hand-off (a blue tap arriving while the
/// player still holds the green key of the same side).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollaborationSettings {
    /// The master switch of the arbitration.
    #[serde(default = "collaboration_enabled_default")]
    pub enabled: bool,
    /// How a colliding blue tap is handled: "wait_pulse" | "down_only" |
    /// "legacy".
    #[serde(default = "tap_policy_default")]
    pub tap_policy: String,
    /// How long the tap waits for the physical release before pulsing.
    #[serde(default = "handoff_wait_default")]
    pub handoff_wait_ms: u64,
}

fn collaboration_enabled_default() -> bool {
    true
}

fn tap_policy_default() -> String {
    CoreTapPolicy::WaitPulse.as_str().to_string()
}

fn handoff_wait_default() -> u64 {
    25
}

impl Default for CollaborationSettings {
    fn default() -> Self {
        CollaborationSettings {
            enabled: collaboration_enabled_default(),
            tap_policy: tap_policy_default(),
            handoff_wait_ms: handoff_wait_default(),
        }
    }
}

impl CollaborationSettings {
    /// The policy in the shape the runtime works with.
    pub fn to_core(&self) -> CoreCollaboration {
        CoreCollaboration {
            enabled: self.enabled,
            tap_policy: CoreTapPolicy::parse(&self.tap_policy),
            handoff_wait_ms: self.handoff_wait_ms.clamp(0, 500),
        }
    }
}

/// The settings of the installation, not of the game.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GlobalSettings {
    /// The language pack in use ("zh-TW").
    pub language: String,
    /// Whether the events are written to a log file.
    pub log_to_file: bool,
    /// Where the log files go; the default is the local application data.
    pub log_path: Option<String>,
    /// Whether the tool offers to start the automation right away.
    pub autostart_automation: bool,
    /// Whether the user is offered the elevated restart when the input is
    /// rejected.
    pub admin_restart_prompt: bool,
    /// The human/tool collaboration (physical-key arbitration).
    #[serde(default)]
    pub collaboration: CollaborationSettings,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        GlobalSettings {
            language: "zh-TW".to_string(),
            log_to_file: true,
            log_path: None,
            autostart_automation: false,
            admin_restart_prompt: true,
            collaboration: CollaborationSettings::default(),
        }
    }
}

/// The settings of the tool.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// The version of the file format.
    pub schema_version: u32,
    /// The settings of the installation.
    pub global: GlobalSettings,
    /// The profile in use.
    pub active_profile: String,
    /// The profiles the tool knows.
    pub profiles: BTreeMap<String, GameProfile>,
    /// The hotkeys, by action.
    pub hotkeys: BTreeMap<String, HotkeyBinding>,
}

impl Default for Settings {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert(DEFAULT_PROFILE_ID.to_string(), GameProfile::default());
        Settings {
            schema_version: SCHEMA_VERSION,
            global: GlobalSettings::default(),
            active_profile: DEFAULT_PROFILE_ID.to_string(),
            profiles,
            hotkeys: default_hotkeys(),
        }
    }
}

impl Settings {
    /// The profile in use.
    pub fn active(&self) -> Option<&GameProfile> {
        self.profiles
            .get(&self.active_profile)
            .or_else(|| self.profiles.get(DEFAULT_PROFILE_ID))
    }

    /// The profile in use, changed.
    pub fn active_mut(&mut self) -> Option<&mut GameProfile> {
        let id = if self.profiles.contains_key(&self.active_profile) {
            self.active_profile.clone()
        } else {
            DEFAULT_PROFILE_ID.to_string()
        };
        self.profiles.get_mut(&id)
    }

    /// The hotkey of an action.
    pub fn hotkey(&self, action: HotkeyAction) -> Option<&HotkeyBinding> {
        self.hotkeys.get(action.as_str())
    }

    /// Switch to another profile. Returns false when there is none.
    /// The model supports several profiles; the interface shows one
    /// (the decision of 2026-12-31).
    #[allow(dead_code)]
    pub fn set_active_profile(&mut self, id: &str) -> bool {
        if !self.profiles.contains_key(id) {
            return false;
        }
        self.active_profile = id.to_string();
        true
    }

    /// Add a profile under a new name. Returns false when the name is taken.
    #[allow(dead_code)]
    pub fn add_profile(&mut self, id: &str, profile: GameProfile) -> bool {
        if id.is_empty() || self.profiles.contains_key(id) {
            return false;
        }
        self.profiles.insert(id.to_string(), profile);
        true
    }

    /// The settings in the shape the runtime works with.
    pub fn to_runtime(&self, w: i32, h: i32) -> RuntimeProfile {
        let mut profile = self
            .active()
            .map(|p| p.to_runtime(w, h))
            .unwrap_or_default();
        // Collaboration is a global behaviour switch, not part of a game
        // profile, so it is overlaid after the profile conversion.
        profile.collaboration = self.global.collaboration.to_core();
        profile
    }

    /// Repair the settings that a hand-edited file may have broken.
    ///
    /// A missing profile, an unknown active profile, a tolerance out of
    /// range or a hotkey selection that points nowhere are replaced by
    /// the values the tool ships with, so a broken file never stops the
    /// tool from starting.
    pub fn sanitized(mut self) -> Settings {
        self.schema_version = SCHEMA_VERSION;
        if !self.profiles.contains_key(DEFAULT_PROFILE_ID) {
            self.profiles
                .insert(DEFAULT_PROFILE_ID.to_string(), GameProfile::default());
        }
        if !self.profiles.contains_key(&self.active_profile) {
            self.active_profile = DEFAULT_PROFILE_ID.to_string();
        }
        if self.global.language.trim().is_empty() {
            self.global.language = GlobalSettings::default().language;
        }
        // A hand-edited wait outside the supported range is clamped; an
        // unknown policy string is normalised to the shipped default.
        self.global.collaboration.handoff_wait_ms =
            self.global.collaboration.handoff_wait_ms.clamp(0, 500);
        self.global.collaboration.tap_policy =
            CoreTapPolicy::parse(&self.global.collaboration.tap_policy)
                .as_str()
                .to_string();
        for profile in self.profiles.values_mut() {
            profile.colors.tolerance = profile.colors.tolerance.clamp(1, 50);
        }
        let defaults = default_hotkeys();
        for action in HotkeyAction::ALL {
            let key = action.as_str().to_string();
            let fallback = defaults.get(action.as_str()).cloned().unwrap_or_default();
            let binding = self.hotkeys.entry(key).or_insert_with(|| fallback.clone());
            if binding.candidates.is_empty() || binding.selected >= binding.candidates.len() {
                *binding = fallback;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_carry_the_shipped_regions() {
        let settings = Settings::default();
        let profile = settings.active().unwrap();
        assert_eq!(profile.regions, Regions::defaults());
        assert_eq!(profile.colors.tolerance, 10);
        assert!(profile.colors.enabled.blue);
    }

    #[test]
    fn the_default_regions_are_the_shipped_pixels_of_1920x1080() {
        let regions = Regions::defaults();
        assert_eq!(
            regions.left.to_pixels(1920, 1080),
            crate::core::profile::DEFAULT_LEFT
        );
        assert_eq!(
            regions.right.to_pixels(1920, 1080),
            crate::core::profile::DEFAULT_RIGHT
        );
        assert_eq!(
            regions.rapid.to_pixels(1920, 1080),
            crate::core::profile::DEFAULT_RAPID
        );
    }

    #[test]
    fn the_default_regions_scale_with_the_resolution() {
        let regions = Regions::defaults();
        let at_1440p = regions.left.to_pixels(2560, 1440);
        assert_eq!(
            at_1440p.x1, 163,
            "the left lane starts at 6.4 % of the width"
        );
        assert_eq!(at_1440p.y1, 977, "and at 67.9 % of the height");
        let at_1200p = regions.left.to_pixels(1920, 1200);
        assert_eq!(at_1200p.y1, 814, "the height scales with the screen");
    }

    #[test]
    fn a_fraction_survives_the_round_trip() {
        let rect = Rect::new(122, 733, 322, 871);
        let norm = NormRect::from_pixels(rect, 1920, 1080);
        assert_eq!(norm.to_pixels(1920, 1080), rect);
        assert!((norm.x1 - 122.0 / 1920.0).abs() < 1e-6);
    }

    #[test]
    fn a_hotkey_can_be_switched_off() {
        let mut settings = Settings::default();
        settings
            .hotkeys
            .get_mut(HotkeyAction::ToggleOverlay.as_str())
            .unwrap()
            .enabled = false;
        assert!(
            !settings
                .hotkey(HotkeyAction::ToggleOverlay)
                .unwrap()
                .enabled
        );
        assert!(settings.hotkey(HotkeyAction::Exit).unwrap().enabled);
    }

    #[test]
    fn every_action_has_a_candidate_list_with_the_old_key_first() {
        let settings = Settings::default();
        assert_eq!(
            settings
                .hotkey(HotkeyAction::ToggleOverlay)
                .unwrap()
                .selected_candidate()
                .unwrap()
                .key,
            "F3"
        );
        assert_eq!(
            settings
                .hotkey(HotkeyAction::ToggleAutomation)
                .unwrap()
                .selected_candidate()
                .unwrap()
                .key,
            "F4"
        );
        assert_eq!(
            settings
                .hotkey(HotkeyAction::RestoreDefaults)
                .unwrap()
                .selected_candidate()
                .unwrap()
                .key,
            "F1"
        );
        assert_eq!(
            settings
                .hotkey(HotkeyAction::Exit)
                .unwrap()
                .selected_candidate()
                .unwrap()
                .key,
            "F12"
        );
    }

    #[test]
    fn a_broken_file_is_repaired_instead_of_being_refused() {
        let mut settings = Settings {
            active_profile: "does-not-exist".to_string(),
            ..Default::default()
        };
        settings.profiles.clear();
        settings
            .profiles
            .insert("other".to_string(), GameProfile::default());
        settings.profiles.get_mut("other").unwrap().colors.tolerance = 999;
        let fixed = settings.sanitized();
        assert_eq!(fixed.active_profile, DEFAULT_PROFILE_ID);
        assert!(fixed.profiles.contains_key(DEFAULT_PROFILE_ID));
    }

    #[test]
    fn a_tolerance_out_of_range_is_clamped() {
        let mut settings = Settings::default();
        settings.active_mut().unwrap().colors.tolerance = 999;
        let fixed = settings.sanitized();
        assert_eq!(fixed.active().unwrap().colors.tolerance, 50);
    }

    #[test]
    fn collaboration_defaults_are_the_shipped_policy() {
        let settings = Settings::default();
        let collaboration = settings.to_runtime(1920, 1080).collaboration;
        assert!(collaboration.enabled);
        assert_eq!(
            collaboration.tap_policy,
            crate::core::profile::TapCollisionPolicy::WaitPulse
        );
        assert_eq!(collaboration.handoff_wait_ms, 25);
    }

    #[test]
    fn an_old_global_section_without_collaboration_still_parses() {
        // Settings files written before the collaboration feature have no
        // [global.collaboration] table at all.
        let toml = r#"
language = "en-US"
log_to_file = false
autostart_automation = false
admin_restart_prompt = true
"#;
        let global: GlobalSettings = toml::from_str(toml).expect("old global section parses");
        assert!(global.collaboration.enabled);
        assert_eq!(global.collaboration.handoff_wait_ms, 25);
    }

    #[test]
    fn collaboration_values_reach_the_runtime_profile() {
        let mut settings = Settings::default();
        settings.global.collaboration.enabled = false;
        settings.global.collaboration.tap_policy = "down_only".to_string();
        settings.global.collaboration.handoff_wait_ms = 7;
        let collaboration = settings.to_runtime(1920, 1080).collaboration;
        assert!(!collaboration.enabled);
        assert_eq!(
            collaboration.tap_policy,
            crate::core::profile::TapCollisionPolicy::DownOnly
        );
        assert_eq!(collaboration.handoff_wait_ms, 7);
    }

    #[test]
    fn an_unknown_tap_policy_falls_back_to_wait_pulse() {
        assert_eq!(CoreTapPolicy::parse("nonsense"), CoreTapPolicy::WaitPulse);
        assert_eq!(CoreTapPolicy::parse("LEGACY"), CoreTapPolicy::Legacy);
    }

    #[test]
    fn several_profiles_can_be_kept() {
        let mut settings = Settings::default();
        let other = GameProfile {
            display_name: "Other".to_string(),
            ..Default::default()
        };
        assert!(settings.add_profile("other", other));
        assert!(!settings.add_profile("other", GameProfile::default()));
        assert!(settings.set_active_profile("other"));
        assert_eq!(settings.active().unwrap().display_name, "Other");
        assert!(!settings.set_active_profile("nope"));
        assert_eq!(settings.profiles.len(), 2);
    }
}
