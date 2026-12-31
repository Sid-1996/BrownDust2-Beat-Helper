//! Actions reachable from the GUI and from hotkeys (F1/F3/F4/F12).

use crate::engine::worker;
use crate::inject::sendinput;
use crate::settings::{DEFAULT_LEFT, DEFAULT_RAPID, DEFAULT_RIGHT};
use crate::state::Shared;
use crate::win;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn toggle_automation(s: &Arc<Shared>) {
    if s.running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let s2 = s.clone();
        std::thread::spawn(move || worker::run(s2));
        toast(s, "tooltip_automation_start");
    } else {
        s.running.store(false, Ordering::Release);
        sendinput::release_all();
        toast(s, "tooltip_automation_stop");
    }
    s.refresh();
}

pub fn restore_defaults(s: &Arc<Shared>) {
    {
        let mut st = s.settings.lock().unwrap();
        st.left = DEFAULT_LEFT;
        st.right = DEFAULT_RIGHT;
        st.rapid = DEFAULT_RAPID;
    }
    save(s);
    win::post(s, win::MSG_SYNC_OVERLAYS);
    toast(s, "tooltip_restore");
}

pub fn set_tolerance(s: &Arc<Shared>, value: i32) {
    s.settings.lock().unwrap().variation = value.clamp(1, 50);
    save(s);
    s.refresh();
}

/// Enable/disable detection for one colour ("blue" | "pink" | "green").
pub fn set_color_detection(s: &Arc<Shared>, color: &str, enabled: bool) {
    {
        let mut st = s.settings.lock().unwrap();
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
    s.settings.lock().unwrap().language = code.to_string();
    save(s);
    *s.lang.lock().unwrap() = crate::lang::Lang::load(&s.lang_dir, code);
    crate::apply_texts(ui, s);
    s.refresh();
}

pub fn safe_exit(s: &Arc<Shared>) {
    s.running.store(false, Ordering::Release);
    sendinput::release_all();
    save(s);
    let _ = slint::quit_event_loop();
}

fn save(s: &Arc<Shared>) {
    if !s.save() {
        s.toast(
            s.lang
                .lock()
                .unwrap()
                .get("tooltip_settings_save_fail")
                .to_string(),
        );
    }
}

fn toast(s: &Arc<Shared>, key: &str) {
    let msg = s.lang.lock().unwrap().get(key).to_string();
    s.toast(msg);
}
