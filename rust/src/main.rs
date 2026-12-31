#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! BrownDust2 Beat Helper — Rust / Slint / DXGI build.
//!
//! The settings live in `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml`
//! (typed, versioned, hand editable). It is the only file the tool owns:
//! the ini file of the old AHK build is gone (decision of 2027-01-01), and
//! the language packs (`lang/*.ini`) stay where they are.
//!
//! The failures are first class citizens: every error is a typed value
//! with a message and an advice (`crate::error`), every event travels
//! through one channel (`crate::engine::events`), and the diagnostics
//! layer keeps the history, the file log and the summary the user can
//! paste into a bug report.
//!
//! This file is the assembly: it builds the parts, hands them to each
//! other and runs the interface. The worker lives in the background from
//! the start of the tool until it leaves; the automation is switched on
//! and off with commands.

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
mod ui;
mod win;

use crate::actions::Actions;
use crate::core::profile::CANONICAL_KEYS;
use crate::diagnostics::Diagnostics;
use crate::engine::events::Event;
use crate::engine::snapshot::UiSnapshot;
use crate::engine::Engine;
use crate::error::AppError;
use crate::inject::human::HumanKeys;
use crate::inject::ledger::KeyLedger;
use crate::inject::sendinput::SendInputInjector;
use crate::lang::LangStore;
use crate::settings::service::SettingsService;
use slint::ComponentHandle as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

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

    // The settings: the TOML file is the source of truth. When it is not
    // there yet, the defaults are written.
    let toml_path = settings::paths::settings_file();
    let lang_dir = settings::paths::lang_dir();
    let outcome = settings::load_or_default(&toml_path);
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

    // The parts of the tool. They are handed to each other explicitly:
    // no module can reach the state of another one.
    let settings = SettingsService::new(st, display, toml_path);
    let lang = LangStore::new(lg, lang_dir);

    // The one ledger of the running tool: every key goes through it, and
    // every ending of the tool releases through it. The canonical keys are
    // always known, even when the profile names other ones.
    let mut known = CANONICAL_KEYS.to_vec();
    for key in settings.profile().canonical_keys() {
        if !known.contains(&key) {
            known.push(key);
        }
    }
    // The player layer: the physical-key state the ledger arbitrates
    // against. It tracks exactly the keys the tool may press, and its
    // switch follows the persisted collaboration setting.
    let human = Arc::new(HumanKeys::with_tracked(
        settings.current().global.collaboration.enabled,
        known.clone(),
    ));
    let keys = Arc::new(KeyLedger::with_human(
        Arc::new(SendInputInjector::new()),
        &known,
        Some(human),
    ));
    // A panic releases the keys before anything else happens.
    inject::ledger::install_panic_hook(keys.clone());
    // Startup: let go of the keys an earlier run may have left down. The
    // player layer is still empty here, so every known key is swept — a
    // stale injected key must not be mistaken for a physical hold. The
    // hook seeds the real physical state once the platform thread starts.
    keys.release_all();

    // The interface subscribes to the events before anything can
    // publish: the platform thread registers the hotkeys as soon as it
    // starts, and the result must not be lost.
    let events = diag.subscribe();

    // The worker: it lives in the background from now on. The automation
    // is switched on and off with commands.
    let engine = Engine::start(engine::worker::WorkerContext {
        ledger: keys.clone(),
        diag: diag.clone(),
        lang: lang.clone(),
        profile: settings.profile(),
    })
    .expect("the worker must start");

    // The platform thread: the hotkeys and the overlays.
    let platform = win::Platform::new();
    let actions = Arc::new(Actions {
        settings: settings.clone(),
        lang: lang.clone(),
        engine: engine.clone(),
        platform: platform.clone(),
        diag: diag.clone(),
        ledger: keys.clone(),
    });
    win::start(platform, actions.clone());

    // Deliberately no forced elevation: the tool runs with whatever
    // integrity the user launched it with (normally medium). Forcing
    // admin broke the F3 overlay mouse hook (UIPI) and annoyed users;
    // overlay dragging is native now and does not need it. Note that
    // if the game itself runs elevated, UIPI may block SendInput from
    // this process — the user can then restart the tool as
    // administrator with the button in the interface.
    let app = ui::App::new().expect("create Slint window");
    ui::apply_texts(&app, &lang, &settings);

    // The state the interface shows. It belongs to the interface thread
    // alone: the events arrive through one channel and are merged here.
    let snapshot = Arc::new(Mutex::new(UiSnapshot::new()));
    {
        let state = snapshot.clone();
        let guard = lock(&state);
        ui::sync(&app, &guard, &settings, &lang);
    }

    {
        let a = actions.clone();
        app.on_toggle_automation(move || a.toggle_automation());
    }
    {
        let a = actions.clone();
        app.on_restore_defaults(move || a.restore_defaults());
    }
    {
        let a = actions.clone();
        app.on_toggle_overlay(move || a.platform.post(win::MSG_TOGGLE_OVERLAYS));
    }
    {
        let a = actions.clone();
        app.on_exit_app(move || a.safe_exit());
    }
    {
        let a = actions.clone();
        app.on_tolerance_changed(move |v| a.set_tolerance(v));
    }
    {
        let a = actions.clone();
        app.on_detect_changed(move |color, enabled| a.set_color_detection(color.as_str(), enabled));
    }
    {
        let a = actions.clone();
        app.on_collaboration_changed(move |enabled| a.set_collaboration(enabled));
    }
    {
        let a = actions.clone();
        app.on_hotkey_toggled(move |action, enabled| {
            a.set_hotkey_enabled(action.as_str(), enabled)
        });
    }
    {
        let a = actions.clone();
        app.on_restart_as_admin(move || a.restart_as_admin());
    }
    {
        let a = actions.clone();
        let weak = app.as_weak();
        app.on_language_changed(move |i| {
            let Some((code, _)) = lang::list(a.lang.dir()).get(i as usize).cloned() else {
                return;
            };
            if let Some(h) = weak.upgrade() {
                a.set_language(&h, &code);
            }
        });
    }
    {
        let a = actions.clone();
        let state = snapshot.clone();
        app.on_copy_diagnostics(move || {
            let guard = lock(&state);
            ui::copy_diagnostics(&guard, &a.settings, &a.lang, &a.diag, &a.ledger);
        });
    }
    {
        let a = actions.clone();
        app.window().on_close_requested(move || {
            a.safe_exit();
            slint::CloseRequestResponse::HideWindow
        });
    }

    // The interface picks up the state at most every 50 ms: the events of
    // the worker are drained and merged into the latest snapshot.
    let timer = slint::Timer::default();
    {
        let weak = app.as_weak();
        let state = snapshot.clone();
        let settings = settings.clone();
        let lang = lang.clone();
        let diag = diag.clone();
        let ledger = keys.clone();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(UI_TICK_MS),
            move || {
                let Some(app) = weak.upgrade() else {
                    return;
                };
                let lg = lang.get();
                let mut guard = lock(&state);
                // The events are merged into the snapshot: the latest value
                // wins, so a burst of hits costs one update.
                let mut changed = false;
                while let Ok(event) = events.try_recv() {
                    changed = guard.apply(&event, &lg) || changed;
                }
                if changed {
                    ui::sync(&app, &guard, &settings, &lang);
                }
                ui::update_diagnostics(&app, &guard, &diag, &lg, &ledger);
            },
        );
    }

    // The welcome message goes first, so a later warning (language pack,
    // hotkeys) stays visible instead of being overwritten by it.
    diag.publish(Event::toast(lg_startup_text(&lang)));
    if let Some(msg) = language_warning(&lang) {
        diag.publish(Event::toast(msg));
    }
    if lang.get().failed {
        // No pack at all: the diagnostics know why.
        actions.report_error(&AppError::Lang(crate::error::LangError::MissingPack {
            code: settings.current().global.language.clone(),
        }));
    }
    // The keys the pack does not hold are named right away, so the user
    // sees a readable text instead of an empty field.
    let missing = lang.get().missing_required();
    if !missing.is_empty() {
        let list = missing.join(", ");
        actions.report_error(&AppError::Lang(crate::error::LangError::MissingKey {
            key: missing[0].clone(),
        }));
        diag.publish(Event::error(list, String::new(), "lang_missing_key"));
    }
    if let Some(reason) = outcome.error {
        actions.report_error(&AppError::Settings(crate::error::SettingsError::Parse(
            reason,
        )));
    }

    let _timer = timer;
    app.run().expect("run Slint event loop");

    // The worker ends with the tool: no thread is left behind.
    engine.shutdown();
}

/// The welcome message of the tool.
fn lg_startup_text(lang: &LangStore) -> String {
    lang.get().get("tooltip_startup").to_string()
}

/// Warning shown when the requested language pack is not available.
fn language_warning(lang: &LangStore) -> Option<String> {
    let lg = lang.get();
    if lg.failed {
        // Without any pack the wording cannot come from lang/*.ini, so the
        // file that has to be restored is named instead.
        return Some(format!(
            "{}: {}",
            lang.dir().join("zh-TW.ini").display(),
            lang::LANG_LOAD_FAIL_HINT
        ));
    }
    let code = lg.fallback_from.clone()?;
    Some(
        lg.get("tooltip_language_load_fail")
            .replace("{code}", &code),
    )
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
