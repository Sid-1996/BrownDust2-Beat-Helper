//! Actions reachable from the GUI and from hotkeys.

use crate::engine::events::{Event, EventKind};
use crate::engine::worker;
use crate::error::{AppError, InjectError, LangError, SettingsError};
use crate::inject::ledger;
use crate::settings::model::{HotkeyAction, Settings};
use crate::state::{lock, Shared};
use crate::win;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn toggle_automation(s: &Arc<Shared>) {
    if s.running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let Some(keys) = ledger::active() else {
            // Without the ledger no key may be pressed: the automation
            // would not be able to let go of the keys again.
            s.running.store(false, Ordering::Release);
            s.report_error(&AppError::Inject(InjectError::Unknown(
                "the key ledger is not there".into(),
            )));
            return;
        };
        let s2 = s.clone();
        let _ = std::thread::spawn(move || worker::run(s2, keys));
        toast(s, "tooltip_automation_start");
        s.publish(Event::new(EventKind::StatusChanged, "started"));
    } else {
        s.running.store(false, Ordering::Release);
        // The one release path: the ledger lets go of every key it holds.
        ledger::release_all_active();
        toast(s, "tooltip_automation_stop");
        s.publish(Event::new(EventKind::StatusChanged, "stopped"));
    }
    s.refresh();
}

/// Restore the default regions.
///
/// The defaults are fractions of the screen, so they land on the same
/// place on every resolution: the box is recalculated, not moved back to
/// the pixels of 1920x1080.
pub fn restore_defaults(s: &Arc<Shared>) {
    mutate(s, |settings| {
        if let Some(profile) = settings.active_mut() {
            profile.regions = crate::settings::model::Regions::defaults();
        }
    });
    win::post(s, win::MSG_SYNC_OVERLAYS);
    toast(s, "tooltip_restore");
}

pub fn set_tolerance(s: &Arc<Shared>, value: i32) {
    mutate(s, |settings| {
        if let Some(profile) = settings.active_mut() {
            profile.colors.tolerance = value.clamp(1, 50);
        }
    });
}

/// Enable/disable detection for one colour ("blue" | "pink" | "green").
pub fn set_color_detection(s: &Arc<Shared>, color: &str, enabled: bool) {
    mutate(s, |settings| {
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

/// Switch language, persist it and re-label the window.
pub fn set_language(s: &Arc<Shared>, ui: &crate::App, code: &str) {
    mutate(s, |settings| settings.global.language = code.to_string());
    *lock(&s.lang) = crate::lang::Lang::load(&s.lang_dir, code);
    crate::apply_texts(ui, s);
    s.refresh();
    // The keys the pack does not hold are named in the diagnostics instead
    // of showing up as the key itself.
    let missing = lock(&s.lang).take_missing();
    if !missing.is_empty() {
        let list = missing.join(", ");
        s.publish(Event::new(EventKind::Error, list));
        s.report_error(&AppError::Lang(LangError::MissingKey {
            key: missing[0].clone(),
        }));
    }
}

/// Switch a hotkey on or off.
///
/// The key of an action is not arbitrary: the user picks one of a few
/// candidates (or none at all), so the tool never swallows a key the game
/// needs.
pub fn set_hotkey_enabled(s: &Arc<Shared>, action: &str, enabled: bool) {
    let Some(action) = HotkeyAction::from_str(action) else {
        return;
    };
    mutate(s, |settings| {
        if let Some(binding) = settings.hotkeys.get_mut(action.as_str()) {
            binding.enabled = enabled;
        }
    });
    toast(
        s,
        if enabled {
            "tooltip_hotkey_enabled"
        } else {
            "tooltip_hotkey_disabled"
        },
    );
}

/// Start the tool again with administrator rights.
///
/// Only the user can decide that: the program never elevates itself.
/// The keys are let go before the tool leaves.
pub fn restart_as_admin(s: &Arc<Shared>) {
    match crate::elevate::restart_as_admin() {
        Ok(()) => {
            // The elevated instance is running; this one leaves.
            safe_exit(s);
        }
        Err(e) => s.report_error(&AppError::Settings(SettingsError::Io(e))),
    }
}

pub fn safe_exit(s: &Arc<Shared>) {
    s.running.store(false, Ordering::Release);
    // The one release path: the ledger lets go of every key it holds.
    ledger::release_all_active();
    save(s);
    let _ = slint::quit_event_loop();
}

/// Change the settings and write them out.
///
/// The legacy ini file is written as well: it is the mirror the old build
/// reads. It is only written when the user changed something, so the old
/// settings survive an import untouched.
fn mutate(s: &Arc<Shared>, f: impl FnOnce(&mut Settings)) {
    let mut settings = lock(&s.settings).clone();
    f(&mut settings);
    s.apply_settings(settings);
    s.mark_legacy_dirty();
    save(s);
}

fn save(s: &Arc<Shared>) {
    if !s.save() {
        s.report_error(&AppError::Settings(SettingsError::Io(
            "the settings file could not be written".into(),
        )));
    }
}

fn toast(s: &Arc<Shared>, key: &str) {
    let msg = lock(&s.lang).get(key).to_string();
    s.toast(msg);
}
