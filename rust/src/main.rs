#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! BrownDust2 Beat Helper — Rust / Slint / DXGI build.
//!
//! The settings live in `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml`
//! (typed, versioned, hand editable). The legacy `Brown_Dust2_Settings.ini`
//! of the AHK build is imported once and kept in sync afterwards, and the
//! language packs (`lang/*.ini`) stay where they are.
//!
//! The failures are first class citizens: every error is a typed value
//! with a message and an advice (`crate::error`), every event travels
//! through one channel (`crate::engine::events`), and the diagnostics
//! layer keeps the history, the file log and the summary the user can
//! paste into a bug report.

mod actions;
mod capture;
mod core;
mod diagnostics;
mod display;
mod elevate;
mod engine;
mod error;
mod inject;
mod lang;
mod settings;
mod state;
mod win;

slint::include_modules!();

use crate::core::profile::CANONICAL_KEYS;
use crate::diagnostics::report::Summary;
use crate::diagnostics::{clipboard, Diagnostics};
use crate::engine::events::{Event, EventKind};
use crate::error::AppError;
use crate::inject::ledger::{self, KeyLedger};
use crate::inject::sendinput::SendInputInjector;
use crate::settings::model::HotkeyAction;
use crate::state::{lock, Shared};
use slint::{ModelRc, VecModel};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// Weak handle to the Slint window, usable from any thread.
pub type AppWeak = slint::Weak<App>;

/// How often the interface picks up the state.
///
/// Every update is merged into the latest one, so a dense chart cannot
/// flood the event loop with one update per hit.
const UI_TICK_MS: u64 = 50;

fn main() {
    // Detection regions are physical pixels; overlays must not be DPI-scaled.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // The screen in front of the user: the regions of the settings are
    // fractions of it and are turned back into pixels with its size.
    let display = display::Display::primary();

    // The settings: the TOML file is the source of truth, the legacy ini
    // file is imported once when there is no TOML file yet.
    let toml_path = settings::paths::settings_file();
    let ini_path = settings::paths::legacy_ini_file();
    let lang_dir = settings::paths::lang_dir();
    let outcome = settings::load_or_import(&toml_path, &ini_path, &display);
    let imported = outcome.imported.len();
    let st = outcome.settings;
    let lg = lang::Lang::load(&lang_dir, &st.global.language);

    // The log of the events follows the settings: the directory can be
    // changed, and the file log can be switched off.
    let log_dir: Option<std::path::PathBuf> = match st.global.log_path.as_ref() {
        Some(p) if !p.trim().is_empty() => Some(std::path::PathBuf::from(p)),
        _ => Some(settings::paths::log_dir()),
    };
    let diag = Arc::new(Diagnostics::with_log_dir(
        log_dir.as_deref(),
        st.global.log_to_file,
    ));
    let shared = Arc::new(Shared::new(
        st,
        lg,
        display,
        toml_path,
        ini_path,
        lang_dir,
        diag.clone(),
    ));

    if let Some(reason) = outcome.error {
        shared.report_error(&AppError::Settings(crate::error::SettingsError::Parse(
            reason,
        )));
    }

    // The keys the pack does not hold are named right away, so the user
    // sees a readable text instead of an empty field.
    let missing = lock(&shared.lang).missing_required();
    if !missing.is_empty() {
        let list = missing.join(", ");
        shared.publish(Event::new(EventKind::Error, list.clone()));
        shared.report_error(&AppError::Lang(crate::error::LangError::MissingKey {
            key: missing[0].clone(),
        }));
    }

    // The one ledger of the running tool: every key goes through it, and
    // every ending of the tool releases through it.
    let keys = Arc::new(KeyLedger::new(
        Arc::new(SendInputInjector::new()),
        &CANONICAL_KEYS,
    ));
    ledger::install(keys.clone());
    // A panic releases the keys before anything else happens.
    ledger::install_panic_hook();
    // Startup: let go of the keys an earlier run may have left down.
    keys.release_all();

    // Deliberately no forced elevation: the tool runs with whatever
    // integrity the user launched it with (normally medium). Forcing
    // admin broke the F3 overlay mouse hook (UIPI) and annoyed users;
    // overlay dragging is native now and does not need it. Note that
    // if the game itself runs elevated, UIPI may block SendInput from
    // this process — the user can then restart the tool as
    // administrator with the button in the interface.
    let ui = App::new().expect("create Slint window");
    apply_texts(&ui, &shared);
    sync(&ui, &shared);
    *lock(&shared.ui) = Some(ui.as_weak());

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
        ui.on_hotkey_toggled(move |action, enabled| {
            actions::set_hotkey_enabled(&s, action.as_str(), enabled)
        });
    }
    {
        let s = shared.clone();
        ui.on_restart_as_admin(move || actions::restart_as_admin(&s));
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
        ui.on_copy_diagnostics(move || {
            let text = build_report(&s);
            let key = match clipboard::copy_text(&text) {
                Ok(()) => "diagnostics_copied",
                Err(_) => "diagnostics_copy_failed",
            };
            let msg = lock(&s.lang).get(key).to_string();
            s.toast(msg);
        });
    }
    {
        let s = shared.clone();
        ui.window().on_close_requested(move || {
            actions::safe_exit(&s);
            slint::CloseRequestResponse::HideWindow
        });
    }

    // The interface picks up the state at most every 50 ms: the events of
    // the worker are drained and merged into the latest snapshot.
    let events = diag.subscribe();
    let timer = slint::Timer::default();
    {
        let weak = ui.as_weak();
        let s = shared.clone();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(UI_TICK_MS),
            move || {
                let Some(ui) = weak.upgrade() else {
                    return;
                };
                let mut snapshot = UiSnapshot::default();
                while let Ok(event) = events.try_recv() {
                    snapshot.apply(event);
                }
                if s.dirty.swap(false, Ordering::AcqRel) {
                    sync(&ui, &s);
                }
                update_diagnostics(&ui, &s, &snapshot);
            },
        );
    }

    // The welcome message goes first, so a later warning (language pack,
    // hotkeys) stays visible instead of being overwritten by it.
    shared.toast(lg_startup_text(&shared));
    if imported > 0 {
        let msg = {
            let lg = lock(&shared.lang);
            lg.format("settings_imported", &[("count", &imported.to_string())])
        };
        shared.toast(msg);
    }
    if let Some(msg) = language_warning(&shared) {
        shared.toast(msg);
    }
    win::start(shared.clone());
    let _timer = timer;
    ui.run().expect("run Slint event loop");
}

/// The state the interface applies, merged from the events of the worker.
#[derive(Default)]
struct UiSnapshot {
    /// The last failure, with its advice.
    last_error: Option<String>,
    /// The last status change of the automation.
    status: Option<String>,
    /// How many hits the drained events carried.
    hits: u64,
}

impl UiSnapshot {
    /// Merge one event into the snapshot. The latest value wins.
    fn apply(&mut self, event: Event) {
        match event.kind {
            EventKind::Error => self.last_error = Some(event.detail),
            EventKind::StatusChanged => self.status = Some(event.detail),
            EventKind::HitDetected => self.hits += 1,
            _ => {}
        }
    }
}

/// Fill the diagnostics panel: the health of the tool and the last events.
fn update_diagnostics(ui: &App, shared: &Arc<Shared>, snapshot: &UiSnapshot) {
    let health = shared.diag.health();
    let events = shared.diag.events(12);
    let (health_text, events_text) = {
        let lg = lock(&shared.lang);
        let held = ledger::active().map(|l| l.held()).unwrap_or_default();
        let held_text = if held.is_empty() {
            lg.get("report_none").to_string()
        } else {
            held.iter()
                .map(|vk| format!("0x{vk:02X}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let health_text = format!(
            "{}: {} · {}: {} · {}: {} · {}: {}",
            lg.get("diagnostics_capture"),
            lg.get(if health.capture_ok {
                "report_state_ok"
            } else {
                "report_state_fail"
            }),
            lg.get("diagnostics_inject_failures"),
            health.inject_failures,
            lg.get("hits"),
            health.hits,
            lg.get("diagnostics_held_keys"),
            held_text,
        );
        let mut lines: Vec<String> = Vec::new();
        if let Some(error) = &snapshot.last_error {
            lines.push(format!("⚠ {error}"));
        }
        if events.is_empty() {
            lines.push(lg.get("diagnostics_none").to_string());
        } else {
            for event in events.iter().rev() {
                lines.push(format!(
                    "{} {} {}",
                    diagnostics::log::clock(event.at_ms),
                    lg.get(event.kind.label_key()),
                    event.detail
                ));
            }
        }
        (health_text, lines.join("\n"))
    };
    ui.set_diag_health(health_text.into());
    ui.set_diag_events(events_text.into());
}

/// The diagnostic summary the user can paste into a bug report.
fn build_report(shared: &Arc<Shared>) -> String {
    let health = shared.diag.health();
    let summary = Summary {
        version: lock(&shared.lang).get("version").to_string(),
        build: build_toolchain().to_string(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        elevated: is_elevated(),
        language: language_line(shared),
        hotkeys: hotkey_lines(shared),
        capture_ok: health.capture_ok,
        capture_error: health.capture_error.clone(),
        inject_failures: health.inject_failures,
        hits: health.hits,
        held_keys: ledger::active().map(|l| l.held()).unwrap_or_default(),
        profile: profile_line(shared),
        events: shared.diag.events(20),
    };
    let lg = lock(&shared.lang);
    diagnostics::report::build(&lg, &summary)
}

/// The toolchain the build was made with.
fn build_toolchain() -> &'static str {
    option_env!("BD2_RUSTC_VERSION").unwrap_or("unknown")
}

/// Whether the tool runs with administrator rights.
fn is_elevated() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        let len = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
        if GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut std::ffi::c_void),
            len,
            &mut size,
        )
        .is_err()
        {
            return false;
        }
        elevation.TokenIsElevated != 0
    }
}

/// The language in use, with the fallback pack if there was one.
fn language_line(shared: &Arc<Shared>) -> String {
    let code = lock(&shared.settings).global.language.clone();
    let lg = lock(&shared.lang);
    match lg.fallback_from.as_deref() {
        Some(from) => format!("{code} (fallback: {from})"),
        None => code,
    }
}

/// The hotkeys and their state.
fn hotkey_lines(shared: &Arc<Shared>) -> Vec<(String, bool, Option<String>)> {
    lock(&shared.hotkeys)
        .iter()
        .map(|i| (i.key.clone(), i.ok, i.error.clone()))
        .collect()
}

/// The profile in use: the tolerance, the colours and the three regions.
fn profile_line(shared: &Arc<Shared>) -> String {
    let st = lock(&shared.settings).clone();
    let lg = lock(&shared.lang);
    let on = |value: bool| {
        if value {
            lg.get("report_on")
        } else {
            lg.get("report_off")
        }
    };
    let rect =
        |r: &crate::core::geometry::Rect| format!("{},{} {}x{}", r.x1, r.y1, r.width(), r.height());
    let regions = shared.regions();
    let (tolerance, enabled) = match st.active() {
        Some(p) => (p.colors.tolerance, p.colors.enabled),
        None => (
            10,
            crate::settings::model::EnabledColors {
                blue: true,
                pink: true,
                green: true,
            },
        ),
    };
    format!(
        "{}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {}",
        lg.get("color_tolerance"),
        tolerance,
        lg.get("enable_blue"),
        on(enabled.blue),
        lg.get("enable_pink"),
        on(enabled.pink),
        lg.get("enable_green"),
        on(enabled.green),
        lg.get("left_button"),
        rect(&regions.left),
        lg.get("right_button"),
        rect(&regions.right),
        lg.get("rapid_hit"),
        rect(&regions.rapid),
    )
}

fn lg_startup_text(s: &Shared) -> String {
    lock(&s.lang).get("tooltip_startup").to_string()
}

/// Warning shown when the requested language pack is not available.
fn language_warning(s: &Arc<Shared>) -> Option<String> {
    let lg = lock(&s.lang);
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
    let lg = lock(&s.lang);
    let infos = lock(&s.hotkeys);
    if infos.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    for i in infos.iter() {
        let mark = if !i.enabled {
            lg.get("hotkey_state_disabled")
        } else if i.ok {
            lg.get("hotkey_state_ok")
        } else {
            lg.get("hotkey_state_fail")
        };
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
    let lg = lock(&s.lang);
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
    let lg = lock(&s.lang);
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
    ui.set_diag_title(t("diagnostics_title"));
    ui.set_btn_copy_diagnostics(t("btn_copy_diagnostics"));
    ui.set_hotkey_title(t("hotkey_title"));
    ui.set_hotkey_overlay_label(t("hotkey_toggle_overlay"));
    ui.set_hotkey_automation_label(t("hotkey_toggle_automation"));
    ui.set_hotkey_restore_label(t("hotkey_restore_defaults"));
    ui.set_hotkey_exit_label(t("hotkey_exit"));
    ui.set_admin_restart_label(t("admin_restart"));
    ui.set_footer(format!("{} {}", lg.get("version"), lg.get("author")).into());
    drop(lg);

    let langs = lang::list(&s.lang_dir);
    let current = lock(&s.settings).global.language.clone();
    let names: Vec<slint::SharedString> = langs.iter().map(|l| l.1.clone().into()).collect();
    ui.set_languages(ModelRc::new(VecModel::from(names)));
    ui.set_lang_index(
        langs
            .iter()
            .position(|l| l.0 == current)
            .map(|i| i as i32)
            .unwrap_or(0),
    );
}

/// Push runtime state (status, hits, toast) into the window.
pub fn sync(ui: &App, s: &Shared) {
    ui.set_running(s.running.load(std::sync::atomic::Ordering::Acquire));
    let hits = s.hits.load(std::sync::atomic::Ordering::Relaxed);
    ui.set_subheading(format!("DXGI · Rust · {} {}", lock(&s.lang).get("hits"), hits).into());
    let settings = lock(&s.settings).clone();
    let (tolerance, enabled) = match settings.active() {
        Some(p) => (p.colors.tolerance, p.colors.enabled),
        None => (
            10,
            crate::settings::model::EnabledColors {
                blue: true,
                pink: true,
                green: true,
            },
        ),
    };
    ui.set_tolerance(tolerance);
    ui.set_enable_blue(enabled.blue);
    ui.set_enable_pink(enabled.pink);
    ui.set_enable_green(enabled.green);
    for action in HotkeyAction::ALL {
        let on = settings.hotkey(action).map(|b| b.enabled).unwrap_or(true);
        match action {
            HotkeyAction::ToggleOverlay => ui.set_enable_hotkey_overlay(on),
            HotkeyAction::ToggleAutomation => ui.set_enable_hotkey_automation(on),
            HotkeyAction::RestoreDefaults => ui.set_enable_hotkey_restore(on),
            HotkeyAction::Exit => ui.set_enable_hotkey_exit(on),
        }
    }
    ui.set_toast(lock(&s.toast_text).clone().into());
    ui.set_hotkey_status(hotkey_status_text(s).into());
    ui.set_lang_status(language_status_text(s).into());
    // The screen of the user, so the regions can be checked against it.
    let lg = lock(&s.lang);
    let width = s.display.width.to_string();
    let height = s.display.height.to_string();
    let scale = s.display.scale_percent().to_string();
    ui.set_display_info(
        lg.format(
            "display_info",
            &[
                ("width", width.as_str()),
                ("height", height.as_str()),
                ("scale", scale.as_str()),
            ],
        )
        .into(),
    );
    drop(lg);
    // The elevated restart is only offered when Windows refused a key.
    ui.set_admin_restart_available(s.needs_admin.load(Ordering::Acquire));
}
