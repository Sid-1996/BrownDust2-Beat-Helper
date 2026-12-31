//! The interface: the Slint window and the state it shows.
//!
//! The interface reads an immutable snapshot: the events of the engine
//! are merged into it (the latest value wins) and the window is drawn
//! from it. The interface never reaches into the state of the worker —
//! everything it shows arrives as an event.

use crate::diagnostics::report::Summary;
use crate::diagnostics::{clipboard, Diagnostics};
use crate::engine::events::{Event, HotkeyInfo};
use crate::engine::snapshot::UiSnapshot;
use crate::inject::ledger::KeyLedger;
use crate::lang::{Lang, LangStore};
use crate::settings::model::HotkeyAction;
use crate::settings::service::SettingsService;
use slint::{ModelRc, VecModel};
use std::path::Path;

slint::include_modules!();

/// Copy every translatable string from the active language pack into the UI.
pub fn apply_texts(ui: &App, lang: &LangStore, settings: &SettingsService) {
    let lg = lang.get();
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
    ui.set_collaboration_label(t("enable_collaboration"));
    ui.set_collaboration_hint(t("collaboration_hint"));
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

    let langs = crate::lang::list(lang.dir());
    let current = settings.current().global.language.clone();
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

/// Push the state (status, hits, toast) into the window.
pub fn sync(ui: &App, snapshot: &UiSnapshot, settings: &SettingsService, lang: &LangStore) {
    let lg = lang.get();
    ui.set_running(snapshot.running);
    ui.set_subheading(format!("DXGI · Rust · {} {}", lg.get("hits"), snapshot.hits).into());
    let settings_now = settings.current();
    let (tolerance, enabled) = match settings_now.active() {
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
    ui.set_enable_collaboration(settings_now.global.collaboration.enabled);
    for action in HotkeyAction::ALL {
        let on = settings_now
            .hotkey(action)
            .map(|b| b.enabled)
            .unwrap_or(true);
        match action {
            HotkeyAction::ToggleOverlay => ui.set_enable_hotkey_overlay(on),
            HotkeyAction::ToggleAutomation => ui.set_enable_hotkey_automation(on),
            HotkeyAction::RestoreDefaults => ui.set_enable_hotkey_restore(on),
            HotkeyAction::Exit => ui.set_enable_hotkey_exit(on),
        }
    }
    ui.set_toast(snapshot.toast.clone().into());
    ui.set_hotkey_status(hotkey_status_text(snapshot, &lg).into());
    ui.set_lang_status(language_status_text(&lg, lang.dir()).into());
    // The screen of the user, so the regions can be checked against it.
    let display = settings.display();
    ui.set_display_info(
        lg.format(
            "display_info",
            &[
                ("width", display.width.to_string().as_str()),
                ("height", display.height.to_string().as_str()),
                ("scale", display.scale_percent().to_string().as_str()),
            ],
        )
        .into(),
    );
    // The elevated restart is only offered when Windows refused a key.
    ui.set_admin_restart_available(snapshot.needs_admin);
}

/// Fill the diagnostics panel: the health of the tool and the last events.
pub fn update_diagnostics(
    ui: &App,
    snapshot: &UiSnapshot,
    diag: &Diagnostics,
    lang: &Lang,
    ledger: &KeyLedger,
) {
    let health = diag.health();
    let events = diag.events(12);
    let held = ledger.held();
    let human_held = ledger.human_held();
    let key_list = |keys: &[u16]| {
        keys.iter()
            .map(|vk| format!("0x{vk:02X}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let held_text = if held.is_empty() && human_held.is_empty() {
        lang.get("report_none").to_string()
    } else {
        let mut parts: Vec<String> = Vec::new();
        if !held.is_empty() {
            parts.push(format!(
                "{} {}",
                lang.get("diagnostics_held_tool"),
                key_list(&held)
            ));
        }
        if !human_held.is_empty() {
            parts.push(format!(
                "{} {}",
                lang.get("diagnostics_held_player"),
                key_list(&human_held)
            ));
        }
        parts.join(" · ")
    };
    let mut health_text = format!(
        "{}: {} · {}: {} · {}: {} · {}: {}",
        lang.get("diagnostics_capture"),
        lang.get(if health.capture_ok {
            "report_state_ok"
        } else {
            "report_state_fail"
        }),
        lang.get("diagnostics_inject_failures"),
        health.inject_failures,
        lang.get("hits"),
        health.hits,
        lang.get("diagnostics_held_keys"),
        held_text,
    );
    if ledger.collaboration_active() {
        health_text.push_str(&format!(
            " · {}: {}/{}",
            lang.get("diagnostics_collab"),
            ledger.suppressed_count(),
            ledger.collision_count()
        ));
    }
    let mut lines: Vec<String> = Vec::new();
    if let Some(error) = &snapshot.last_error {
        lines.push(format!("⚠ {error}"));
    }
    if events.is_empty() {
        lines.push(lang.get("diagnostics_none").to_string());
    } else {
        for event in events.iter().rev() {
            lines.push(format!(
                "{} {} {}",
                crate::diagnostics::log::clock(event.at_ms),
                lang.get(event.kind.label_key()),
                event.detail
            ));
        }
    }
    ui.set_diag_health(health_text.into());
    ui.set_diag_events(lines.join("\n").into());
}

/// The diagnostic summary the user can paste into a bug report.
pub fn build_report(
    snapshot: &UiSnapshot,
    settings: &SettingsService,
    lang: &LangStore,
    diag: &Diagnostics,
    ledger: &KeyLedger,
) -> String {
    let health = diag.health();
    let lg = lang.get();
    let summary = Summary {
        version: lg.get("version").to_string(),
        build: build_toolchain().to_string(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        elevated: is_elevated(),
        language: language_line(settings, &lg),
        hotkeys: hotkey_lines(snapshot),
        capture_ok: health.capture_ok,
        capture_error: health.capture_error.clone(),
        inject_failures: health.inject_failures,
        hits: health.hits,
        held_keys: ledger.held(),
        human_held_keys: ledger.human_held(),
        collab_enabled: ledger.collaboration_active(),
        collab_suppressed: ledger.suppressed_count(),
        collab_collisions: ledger.collision_count(),
        profile: profile_line(settings, &lg),
        events: diag.events(20),
        log_path: diag
            .log_path()
            .map(|path| path.to_string_lossy().to_string()),
    };
    crate::diagnostics::report::build(&lg, &summary)
}

/// Copy the diagnostic summary into the clipboard.
pub fn copy_diagnostics(
    snapshot: &UiSnapshot,
    settings: &SettingsService,
    lang: &LangStore,
    diag: &Diagnostics,
    ledger: &KeyLedger,
) {
    let text = build_report(snapshot, settings, lang, diag, ledger);
    let key = match clipboard::copy_text(&text) {
        Ok(()) => "diagnostics_copied",
        Err(_) => "diagnostics_copy_failed",
    };
    let msg = lang.get().get(key).to_string();
    diag.publish(Event::toast(msg));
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
fn language_line(settings: &SettingsService, lg: &Lang) -> String {
    let code = settings.current().global.language.clone();
    match lg.fallback_from.as_deref() {
        Some(from) => format!("{code} (fallback: {from})"),
        None => code,
    }
}

/// The hotkeys and their state.
fn hotkey_lines(snapshot: &UiSnapshot) -> Vec<(String, bool, Option<String>)> {
    snapshot
        .hotkeys
        .iter()
        .map(|i: &HotkeyInfo| (i.key.clone(), i.ok, i.error.clone()))
        .collect()
}

/// The profile in use: the tolerance, the colours and the three regions.
fn profile_line(settings: &SettingsService, lg: &Lang) -> String {
    let st = settings.current();
    let on = |value: bool| {
        if value {
            lg.get("report_on")
        } else {
            lg.get("report_off")
        }
    };
    let rect =
        |r: &crate::core::geometry::Rect| format!("{},{} {}x{}", r.x1, r.y1, r.width(), r.height());
    let regions = settings.regions();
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

/// Which global hotkeys could be registered, e.g. "F1 ✓  F12 ✗ (0x80070581)".
fn hotkey_status_text(snapshot: &UiSnapshot, lg: &Lang) -> String {
    let infos = &snapshot.hotkeys;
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
fn language_status_text(lg: &Lang, dir: &Path) -> String {
    if lg.failed {
        return format!(
            "{} {}: {}",
            lg.get("language"),
            crate::lang::LANG_LOAD_FAIL_HINT,
            dir.join("zh-TW.ini").display()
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
