//! The settings of the running tool.
//!
//! The settings are an immutable snapshot: whoever changes them builds a
//! new one and swaps it in. The readers take the snapshot and work with
//! it — they never see a half-changed set of settings, and a frame of the
//! detector never copies the settings.

use crate::core::profile::{PixelRegions, RuntimeProfile};
use crate::display::Display;
use crate::settings::model::{HotkeyAction, HotkeyCandidate, Settings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The settings of the tool, as they are right now.
pub struct SettingsService {
    /// The settings of the moment. The snapshot itself is immutable; the
    /// mutex only guards the swap.
    current: Mutex<Arc<Settings>>,
    /// The screen the regions are resolved for.
    display: Display,
    /// The settings file, the source of truth.
    toml_path: PathBuf,
    /// The legacy ini file, the compatibility mirror.
    ini_path: PathBuf,
    /// Set when the user changed something: only then is the legacy ini
    /// file written, so the old settings survive an import untouched.
    legacy_dirty: AtomicBool,
}

impl SettingsService {
    /// The settings of the tool.
    pub fn new(
        settings: Settings,
        display: Display,
        toml_path: PathBuf,
        ini_path: PathBuf,
    ) -> Arc<SettingsService> {
        Arc::new(SettingsService {
            current: Mutex::new(Arc::new(settings)),
            display,
            toml_path,
            ini_path,
            legacy_dirty: AtomicBool::new(false),
        })
    }

    /// The settings of the moment.
    pub fn current(&self) -> Arc<Settings> {
        lock(&self.current).clone()
    }

    /// Change the settings.
    ///
    /// A new snapshot is built and swapped in, so a reader always sees
    /// either the old or the new settings, never a mixture.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> Arc<Settings> {
        let mut settings = (**lock(&self.current)).clone();
        change(&mut settings);
        let settings = Arc::new(settings);
        *lock(&self.current) = settings.clone();
        settings
    }

    /// The profile the worker works with.
    pub fn profile(&self) -> Arc<RuntimeProfile> {
        let settings = self.current();
        Arc::new(settings.to_runtime(self.display.width, self.display.height))
    }

    /// The detection regions in the pixels of the screen in front of the
    /// user.
    ///
    /// The overlay and the detector use the same values, so what the user
    /// sees and what the tool reads are the same place.
    pub fn regions(&self) -> PixelRegions {
        self.profile().regions
    }

    /// The hotkeys that are to be registered: the action and the key.
    pub fn hotkey_plan(&self) -> Vec<(HotkeyAction, HotkeyCandidate)> {
        let settings = self.current();
        let mut plan = Vec::new();
        for action in HotkeyAction::ALL {
            let Some(binding) = settings.hotkey(action) else {
                continue;
            };
            if !binding.enabled {
                continue;
            }
            if let Some(candidate) = binding.selected_candidate() {
                plan.push((action, candidate.clone()));
            }
        }
        plan
    }

    /// Write the settings file and, when the user changed something, the
    /// legacy ini file as well.
    pub fn save(&self) -> bool {
        let settings = self.current();
        let ok = crate::settings::store::save(&self.toml_path, &settings).is_ok();
        if self.legacy_dirty.swap(false, Ordering::AcqRel) {
            let legacy = crate::settings::legacy_ini::mirror(&settings, &self.display);
            let _ = legacy.save(&self.ini_path);
        }
        ok
    }

    /// Remember that the user changed something: the legacy ini file is
    /// written with the next save.
    pub fn mark_legacy_dirty(&self) {
        self.legacy_dirty.store(true, Ordering::Release);
    }

    /// The screen of the user.
    pub fn display(&self) -> Display {
        self.display
    }
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::model::HotkeyAction;

    fn service() -> Arc<SettingsService> {
        SettingsService::new(
            Settings::default(),
            Display {
                width: 1920,
                height: 1080,
                dpi: 96,
            },
            std::path::PathBuf::from("settings.toml"),
            std::path::PathBuf::from("Brown_Dust2_Settings.ini"),
        )
    }

    #[test]
    fn the_settings_are_an_immutable_snapshot() {
        let service = service();
        let before = service.current();
        service.update(|settings| {
            if let Some(profile) = settings.active_mut() {
                profile.colors.tolerance = 42;
            }
        });
        let after = service.current();
        assert_eq!(before.active().unwrap().colors.tolerance, 10);
        assert_eq!(after.active().unwrap().colors.tolerance, 42);
    }

    #[test]
    fn the_profile_follows_the_settings() {
        let service = service();
        let profile = service.profile();
        assert_eq!(profile.regions.left, crate::core::profile::DEFAULT_LEFT);
        service.update(|settings| {
            if let Some(profile) = settings.active_mut() {
                profile.regions.left = crate::settings::model::NormRect {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 0.5,
                    y2: 0.5,
                };
            }
        });
        let profile = service.profile();
        assert_eq!(profile.regions.left.x1, 0);
        assert_eq!(profile.regions.left.x2, 960);
    }

    #[test]
    fn the_hotkey_plan_holds_the_enabled_keys() {
        let service = service();
        let plan = service.hotkey_plan();
        assert!(
            plan.iter()
                .any(|(action, _)| *action == HotkeyAction::ToggleAutomation),
            "the automation hotkey must be in the plan"
        );
    }
}
