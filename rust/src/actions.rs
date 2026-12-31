//! Actions reachable from the GUI and from hotkeys (F1/F3/F4/F12).

use crate::engine::events::{Event, EventKind};
use crate::engine::worker;
use crate::error::{AppError, InjectError, LangError, SettingsError};
use crate::inject::ledger;
use crate::settings::{DEFAULT_LEFT, DEFAULT_RAPID, DEFAULT_RIGHT};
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

pub fn restore_defaults(s: &Arc<Shared>) {
    {
        let mut st = lock(&s.settings);
        st.left = DEFAULT_LEFT;
        st.right = DEFAULT_RIGHT;
        st.rapid = DEFAULT_RAPID;
    }
    save(s);
    win::post(s, win::MSG_SYNC_OVERLAYS);
    toast(s, "tooltip_restore");
}

pub fn set_tolerance(s: &Arc<Shared>, value: i32) {
    lock(&s.settings).variation = value.clamp(1, 50);
    save(s);
    s.refresh();
}

/// Enable/disable detection for one colour ("blue" | "pink" | "green").
pub fn set_color_detection(s: &Arc<Shared>, color: &str, enabled: bool) {
    {
        let mut st = lock(&s.settings);
        match color {
            "blue" => st.enable_blue = enabled,
            "pink" => st.enable_pink = enabled,
            "green" => st.enable_green = enabled,
            _ => return,
        }
    }
    save(s);
    s.refresh();
}

/// Switch language, persist it and re-label the window.
pub fn set_language(s: &Arc<Shared>, ui: &crate::App, code: &str) {
    lock(&s.settings).language = code.to_string();
    save(s);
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

pub fn safe_exit(s: &Arc<Shared>) {
    s.running.store(false, Ordering::Release);
    // The one release path: the ledger lets go of every key it holds.
    ledger::release_all_active();
    save(s);
    let _ = slint::quit_event_loop();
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
