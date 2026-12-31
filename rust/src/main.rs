#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! BrownDust2 Beat Helper — Rust / Slint / DXGI build.
//! Settings (`Brown_Dust2_Settings.ini`) and language packs (`lang/*.ini`)
//! use the same files as the AHK version, so both builds can share them.

mod actions;
mod capture;
mod core;
mod engine;
mod inject;
mod lang;
mod settings;
mod state;
mod win;

slint::include_modules!();

use slint::{ModelRc, VecModel};
use state::Shared;
use std::sync::Arc;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// Weak handle to the Slint window, usable from any thread.
pub type AppWeak = slint::Weak<App>;

fn main() {
    // Detection regions are physical pixels; overlays must not be DPI-scaled.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let (settings_path, lang_dir) = settings::locate();
    let st = settings::Settings::load(&settings_path);
    let lg = lang::Lang::load(&lang_dir, &st.language);

    // Deliberately no forced elevation: the tool runs with whatever
    // integrity the user launched it with (normally medium). Forcing
    // admin broke the F3 overlay mouse hook (UIPI) and annoyed users;
    // overlay dragging is native now and does not need it. Note that
    // if the game itself runs elevated, UIPI may block SendInput from
    // this process — users who need that can still right-click
    // "Run as administrator" themselves.
    let shared = Arc::new(Shared::new(st, lg, settings_path, lang_dir));
    let ui = App::new().expect("create Slint window");
    apply_texts(&ui, &shared);
    sync(&ui, &shared);
    *shared.ui.lock().unwrap() = Some(ui.as_weak());

    {
        let s = shared.clone();
        ui.on_toggle_automation(move || actions::toggle_automation(&s));
    }
    {
        let s = shared.clone();
        ui.on_restore_defaults(move || actions::restore_defaults(&s));
    }
    {
        let s = shared.clone();
        ui.on_toggle_overlay(move || win::post(&s, win::MSG_TOGGLE_OVERLAYS));
    }
    {
        let s = shared.clone();
        ui.on_exit_app(move || actions::safe_exit(&s));
    }
    {
        let s = shared.clone();
        ui.on_tolerance_changed(move |v| actions::set_tolerance(&s, v));
    }
    {
        let s = shared.clone();
        ui.on_detect_changed(move |color, enabled| {
            actions::set_color_detection(&s, color.as_str(), enabled)
        });
    }
    {
        let s = shared.clone();
        let weak = ui.as_weak();
        ui.on_language_changed(move |i| {
            let Some((code, _)) = lang::list(&s.lang_dir).get(i as usize).cloned() else {
                return;
            };
            if let Some(h) = weak.upgrade() {
                actions::set_language(&s, &h, &code);
            }
        });
    }
    {
        let s = shared.clone();
        ui.window().on_close_requested(move || {
            actions::safe_exit(&s);
            slint::CloseRequestResponse::HideWindow
        });
    }

    // The welcome message goes first, so a later warning (language pack,
    // hotkeys) stays visible instead of being overwritten by it.
    shared.toast(lg_startup_text(&shared));
    if let Some(msg) = language_warning(&shared) {
        shared.toast(msg);
    }
    win::start(shared.clone());
    ui.run().expect("run Slint event loop");
}

fn lg_startup_text(s: &Shared) -> String {
    s.lang.lock().unwrap().get("tooltip_startup").to_string()
}

/// Warning shown when the requested language pack is not available.
fn language_warning(s: &Arc<Shared>) -> Option<String> {
    let lg = s.lang.lock().unwrap();
    if lg.failed {
        // Without any pack the wording cannot come from lang/*.ini, so the
        // file that has to be restored is named instead.
        return Some(format!(
            "{}: {}",
            s.lang_dir.join("zh-TW.ini").display(),
            lang::LANG_LOAD_FAIL_HINT
        ));
    }
    let code = lg.fallback_from.clone()?;
    Some(
        lg.get("tooltip_language_load_fail")
            .replace("{code}", &code),
    )
}

/// Which global hotkeys could be registered, e.g. "F1 ✓  F12 ✗ (0x80070581)".
fn hotkey_status_text(s: &Shared) -> String {
    let lg = s.lang.lock().unwrap();
    let infos = s.hotkeys.lock().unwrap();
    if infos.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    for i in infos.iter() {
        let mark = lg.get(if i.ok {
            "hotkey_state_ok"
        } else {
            "hotkey_state_fail"
        });
        match &i.error {
            Some(e) => parts.push(format!("{} {} ({})", i.key, mark, e)),
            None => parts.push(format!("{} {}", i.key, mark)),
        }
    }
    format!("{} {}", lg.get("hotkey_status"), parts.join("  "))
}

/// State of the language pack: loaded, replaced by the fallback pack or
/// not readable at all.
fn language_status_text(s: &Shared) -> String {
    let lg = s.lang.lock().unwrap();
    if lg.failed {
        return format!(
            "{} {}: {}",
            lg.get("language"),
            lang::LANG_LOAD_FAIL_HINT,
            s.lang_dir.join("zh-TW.ini").display()
        );
    }
    match &lg.fallback_from {
        Some(code) => format!(
            "{} {}",
            lg.get("language"),
            lg.get("language_status_fallback").replace("{code}", code)
        ),
        None => format!("{} {}", lg.get("language"), lg.get("language_status_ok")),
    }
}

/// Copy every translatable string from the active language pack into the UI.
pub fn apply_texts(ui: &App, s: &Shared) {
    let lg = s.lang.lock().unwrap();
    let t = |k: &str| slint::SharedString::from(lg.get(k));
    ui.set_heading(format!("{} {}", lg.get("title"), lg.get("version")).into());
    ui.set_status_running(t("status_running"));
    ui.set_status_stopped(t("status_stopped"));
    ui.set_lang_label(t("language"));
    ui.set_sys_title(t("system_requirements"));
    ui.set_sys_res(t("resolution"));
    ui.set_sys_diff(t("difficulty"));
    ui.set_sys_perm(t("permissions"));
    ui.set_ctrl_title(t("controls"));
    ui.set_ctrl_f1(t("f1_help"));
    ui.set_ctrl_f3(t("f3_help"));
    ui.set_ctrl_f4(t("f4_help"));
    ui.set_ctrl_f12(t("f12_help"));
    ui.set_ctrl_warn(t("warning"));
    ui.set_ctrl_drag(t("drag_help"));
    ui.set_param_title(t("parameters"));
    ui.set_tol_label(t("color_tolerance"));
    ui.set_tol_hint(t("tolerance_hint"));
    ui.set_detect_title(t("detect_title"));
    ui.set_blue_label(t("enable_blue"));
    ui.set_pink_label(t("enable_pink"));
    ui.set_green_label(t("enable_green"));
    ui.set_btn_start(t("btn_start"));
    ui.set_btn_stop(t("btn_stop"));
    ui.set_btn_overlay(t("btn_overlay"));
    ui.set_btn_restore(t("btn_restore"));
    ui.set_btn_exit(t("btn_exit"));
    ui.set_footer(format!("{} {}", lg.get("version"), lg.get("author")).into());
    drop(lg);

    let langs = lang::list(&s.lang_dir);
    let current = s.settings.lock().unwrap().language.clone();
    let names: Vec<slint::SharedString> = langs.iter().map(|l| l.1.clone().into()).collect();
    ui.set_languages(ModelRc::new(VecModel::from(names)));
    ui.set_lang_index(
        langs
            .iter()
            .position(|l| l.0 == current)
            .map(|i| i as i32)
            .unwrap_or(0),
    );
    ui.set_tolerance(s.settings.lock().unwrap().variation);
}

/// Push runtime state (status, hits, toast) into the window.
pub fn sync(ui: &App, s: &Shared) {
    ui.set_running(s.running.load(std::sync::atomic::Ordering::Acquire));
    let hits = s.hits.load(std::sync::atomic::Ordering::Relaxed);
    ui.set_subheading(
        format!(
            "DXGI · Rust · {} {}",
            s.lang.lock().unwrap().get("hits"),
            hits
        )
        .into(),
    );
    ui.set_tolerance(s.settings.lock().unwrap().variation);
    {
        let st = s.settings.lock().unwrap();
        ui.set_enable_blue(st.enable_blue);
        ui.set_enable_pink(st.enable_pink);
        ui.set_enable_green(st.enable_green);
    }
    ui.set_toast(s.toast_text.lock().unwrap().clone().into());
    ui.set_hotkey_status(hotkey_status_text(s).into());
    ui.set_lang_status(language_status_text(s).into());
}
