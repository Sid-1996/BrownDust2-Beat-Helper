//! The actions behind the interface and the hotkeys.
//!
//! The actions are the only place where the parts of the tool meet: the
//! interface, the hotkeys and the overlay all end up here. Everything
//! they need is handed to them explicitly — the settings, the language
//! pack, the worker, the platform thread and the event stream — so no
//! module can reach the state of another one.

use crate::diagnostics::Diagnostics;
use crate::engine::events::Event;
use crate::engine::Engine;
use crate::error::{AppError, LangError, SettingsError};
use crate::inject::ledger::KeyLedger;
use crate::lang::LangStore;
use crate::settings::model::{HotkeyAction, Settings};
use crate::settings::service::SettingsService;
use crate::win::{self, Platform};
use std::sync::Arc;

/// Everything the actions need.
#[derive(Clone)]
pub struct Actions {
    /// The settings of the user.
    pub settings: Arc<SettingsService>,
    /// The language pack.
    pub lang: Arc<LangStore>,
    /// The worker of the tool.
    pub engine: Arc<Engine>,
    /// The platform thread (hotkeys and overlays).
    pub platform: Arc<Platform>,
    /// The event stream: the only way out of the worker.
    pub diag: Arc<Diagnostics>,
    /// The one way to the keyboard.
    pub ledger: Arc<KeyLedger>,
}

impl Actions {
    /// Switch the automation on or off.
    ///
    /// The worker is told what to do; it is the only one that runs the
    /// automation, so a second start cannot start a second worker.
    pub fn toggle_automation(&self) {
        self.engine.toggle();
    }

    /// Restore the default regions.
    ///
    /// The defaults are fractions of the screen, so they land on the same
    /// place on every resolution: the box is recalculated, not moved back
    /// to the pixels of 1920x1080.
    pub fn restore_defaults(&self) {
        self.mutate(|settings| {
            if let Some(profile) = settings.active_mut() {
                profile.regions = crate::settings::model::Regions::defaults();
            }
        });
        self.platform.post(win::MSG_SYNC_OVERLAYS);
        self.toast("tooltip_restore");
    }

    /// Set the tolerance of the colours.
    pub fn set_tolerance(&self, value: i32) {
        self.mutate(|settings| {
            if let Some(profile) = settings.active_mut() {
                profile.colors.tolerance = value.clamp(1, 50);
            }
        });
    }

    /// Enable/disable detection for one colour ("blue" | "pink" | "green").
    pub fn set_color_detection(&self, color: &str, enabled: bool) {
        self.mutate(|settings| {
            let Some(profile) = settings.active_mut() else {
                return;
            };
            match color {
                "blue" => profile.colors.enabled.blue = enabled,
                "pink" => profile.colors.enabled.pink = enabled,
                "green" => profile.colors.enabled.green = enabled,
                _ => {}
            }
        });
    }

    /// Switch the human/tool collaboration on or off.
    ///
    /// The ledger's player layer is switched immediately (so a release
    /// already in flight sees the new state) and the persisted profile is
    /// sent to the worker for the tap hand-off policy.
    pub fn set_collaboration(&self, enabled: bool) {
        self.mutate(|settings| {
            settings.global.collaboration.enabled = enabled;
        });
        if let Some(human) = self.ledger.human() {
            human.set_enabled(enabled);
        }
    }

    /// Switch language, persist it and re-label the window.
    pub fn set_language(&self, ui: &crate::ui::App, code: &str) {
        self.mutate(|settings| settings.global.language = code.to_string());
        let missing = self
            .lang
            .replace(crate::lang::Lang::load(self.lang.dir(), code));
        crate::ui::apply_texts(ui, &self.lang, &self.settings);
        // The keys the pack does not hold are named in the diagnostics
        // instead of showing up as the key itself.
        if !missing.is_empty() {
            let list = missing.join(", ");
            self.diag
                .publish(Event::error(list, String::new(), "lang_missing_key"));
            self.report_error(&AppError::Lang(LangError::MissingKey {
                key: missing[0].clone(),
            }));
        }
    }

    /// Switch a hotkey on or off.
    ///
    /// The key of an action is not arbitrary: the user picks one of a few
    /// candidates (or none at all), so the tool never swallows a key the
    /// game needs.
    pub fn set_hotkey_enabled(&self, action: &str, enabled: bool) {
        let Some(action) = HotkeyAction::from_str(action) else {
            return;
        };
        self.mutate(|settings| {
            if let Some(binding) = settings.hotkeys.get_mut(action.as_str()) {
                binding.enabled = enabled;
            }
        });
        self.toast(if enabled {
            "tooltip_hotkey_enabled"
        } else {
            "tooltip_hotkey_disabled"
        });
    }

    /// Start the tool again with administrator rights.
    ///
    /// Only the user can decide that: the program never elevates itself.
    /// The keys are let go before the tool leaves.
    pub fn restart_as_admin(&self) {
        match crate::elevate::restart_as_admin() {
            Ok(()) => {
                // The elevated instance is running; this one leaves.
                self.safe_exit();
            }
            Err(e) => self.report_error(&AppError::Settings(SettingsError::Io(e))),
        }
    }

    /// Leave the tool: the keys are let go, the settings are written and
    /// the interface loop ends.
    pub fn safe_exit(&self) {
        // The automation stops and every key is let go — the one release
        // path.
        self.engine.stop();
        self.ledger.release_all();
        // The settings are written; nothing else is.
        self.settings.save();
        let _ = slint::quit_event_loop();
    }

    /// Change the settings and write them out.
    fn mutate(&self, change: impl FnOnce(&mut Settings)) {
        self.settings.update(change);
        if !self.settings.save() {
            self.report_error(&AppError::Settings(SettingsError::Io(
                "the settings file could not be written".into(),
            )));
        }
        self.settings_changed();
    }

    /// Change the settings without writing them out.
    ///
    /// The overlay windows write their position on every step of a drag;
    /// the file is only written when the drag ends.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) {
        self.settings.update(change);
        self.settings_changed();
    }

    /// Write the settings out.
    pub fn save_settings(&self) {
        if !self.settings.save() {
            self.toast("tooltip_settings_save_fail");
        }
    }

    /// The settings changed: the worker gets the new profile and the
    /// interface reads the settings again.
    fn settings_changed(&self) {
        self.engine.update_profile(self.settings.profile());
        self.diag.publish(Event::settings_changed());
    }

    /// Show a failure.
    ///
    /// The message goes to the status line, the message and the advice go
    /// into the diagnostics, so the user sees what happened and what to do
    /// about it.
    pub fn report_error(&self, error: &AppError) {
        let (message, action) = {
            let lg = self.lang.get();
            error.texts(&lg)
        };
        self.diag.note_error(message.clone(), Some(action.clone()));
        self.diag
            .publish(Event::error(message, action, error.code()));
    }

    /// Show a one-line notification in the status strip.
    pub fn toast(&self, key: &str) {
        let msg = self.lang.get().get(key).to_string();
        self.diag.publish(Event::toast(msg));
    }
}
