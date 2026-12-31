//! State shared between the UI thread, the hotkey/overlay thread and the
//! detector thread.

use crate::core::profile::{PixelRegions, RuntimeProfile};
use crate::diagnostics::Diagnostics;
use crate::display::Display;
use crate::engine::events::{Event, EventKind};
use crate::error::AppError;
use crate::lang::Lang;
use crate::settings::model::{HotkeyAction, HotkeyCandidate, Settings};
use crate::AppWeak;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Result of registering one global hotkey.
#[derive(Clone, Debug)]
pub struct HotkeyInfo {
    /// Display name of the key ("F1").
    pub key: String,
    /// Whether the registration succeeded.
    pub ok: bool,
    /// Failure reason (Windows error code) when `ok` is false.
    pub error: Option<String>,
    /// Whether the action has a hotkey at all. A hotkey that is switched
    /// off is not registered, and that is on purpose.
    pub enabled: bool,
}

pub struct Shared {
    /// The settings of the tool.
    pub settings: Mutex<Settings>,
    /// The profile the runtime works with, resolved for the screen in
    /// front of the user. It is kept next to the settings so the worker
    /// does not have to build it again in every frame.
    pub runtime: Mutex<Arc<RuntimeProfile>>,
    /// The screen the regions are resolved for.
    pub display: Display,
    pub lang: Mutex<Lang>,
    pub running: AtomicBool,
    pub overlay_visible: AtomicBool,
    pub hits: AtomicU64,
    /// Last one-line notification shown in the status strip.
    pub toast_text: Mutex<String>,
    /// Which global hotkeys could be registered.
    pub hotkeys: Mutex<Vec<HotkeyInfo>>,
    /// Message-window handle of the hotkey/overlay thread (for PostMessage).
    pub win_hwnd: AtomicI64,
    pub ui: Mutex<Option<AppWeak>>,
    /// The legacy ini file, the compatibility mirror of the settings.
    pub settings_path: PathBuf,
    /// The settings file, the source of truth.
    pub toml_path: PathBuf,
    pub lang_dir: PathBuf,
    /// The diagnostics layer: the event history, the file log and the
    /// health snapshot.
    pub diag: Arc<Diagnostics>,
    /// Set when the interface has to be updated.
    ///
    /// The interface applies the state at most every 50 ms, so a dense
    /// chart cannot flood the event loop (the "refresh per hit" of the
    /// first versions).
    pub dirty: AtomicBool,
    /// Set when Windows refused an injected key: the user may want to
    /// start the tool as administrator.
    pub needs_admin: AtomicBool,
    /// Set when the user changed something: only then is the legacy ini
    /// file written, so the old settings survive an import untouched.
    pub legacy_dirty: AtomicBool,
}

impl Shared {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        settings: Settings,
        lang: Lang,
        display: Display,
        toml_path: PathBuf,
        settings_path: PathBuf,
        lang_dir: PathBuf,
        diag: Arc<Diagnostics>,
    ) -> Self {
        let runtime = Arc::new(settings.to_runtime(display.width, display.height));
        Shared {
            settings: Mutex::new(settings),
            runtime: Mutex::new(runtime),
            display,
            lang: Mutex::new(lang),
            running: AtomicBool::new(false),
            overlay_visible: AtomicBool::new(false),
            hits: AtomicU64::new(0),
            toast_text: Mutex::new(String::new()),
            hotkeys: Mutex::new(Vec::new()),
            win_hwnd: AtomicI64::new(0),
            ui: Mutex::new(None),
            settings_path,
            toml_path,
            lang_dir,
            diag,
            dirty: AtomicBool::new(true),
            needs_admin: AtomicBool::new(false),
            legacy_dirty: AtomicBool::new(false),
        }
    }

    /// The profile the core works with.
    pub fn profile(&self) -> RuntimeProfile {
        **lock(&self.runtime)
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
        let settings = lock(&self.settings);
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

    /// Take over new settings and rebuild the runtime profile.
    pub fn apply_settings(&self, settings: Settings) {
        let runtime = Arc::new(settings.to_runtime(self.display.width, self.display.height));
        *lock(&self.runtime) = runtime;
        *lock(&self.settings) = settings;
    }

    /// Write the settings file and, when the user changed something, the
    /// legacy ini file as well.
    pub fn save(&self) -> bool {
        let settings = lock(&self.settings).clone();
        let ok = crate::settings::store::save(&self.toml_path, &settings).is_ok();
        if self.legacy_dirty.load(Ordering::Acquire) {
            let legacy = crate::settings::legacy_ini::mirror(&settings, &self.display);
            let _ = legacy.save(&self.settings_path);
            self.legacy_dirty.store(false, Ordering::Release);
        }
        ok
    }

    /// Remember that the user changed something: the legacy ini file is
    /// written with the next save.
    pub fn mark_legacy_dirty(&self) {
        self.legacy_dirty.store(true, Ordering::Release);
    }

    pub fn toast(self: &Arc<Self>, msg: impl Into<String>) {
        *lock(&self.toast_text) = msg.into();
        self.refresh();
    }

    /// Mark the interface as out of date.
    ///
    /// The interface thread picks the state up at its next tick, so a burst
    /// of hits costs one update, not one update per hit.
    pub fn refresh(self: &Arc<Self>) {
        self.dirty.store(true, Ordering::Release);
    }

    /// Publish an event without touching the status line.
    pub fn publish(self: &Arc<Self>, event: Event) {
        self.diag.publish(event);
        self.refresh();
    }

    /// Show a failure.
    ///
    /// The message goes to the status line, the message and the advice go
    /// into the diagnostics, so the user sees what happened and what to do
    /// about it.
    pub fn report_error(self: &Arc<Self>, error: &AppError) {
        let (message, action) = {
            let lg = lock(&self.lang);
            error.texts(&lg)
        };
        self.diag.note_error(message.clone(), Some(action.clone()));
        self.diag.publish(Event::new(
            EventKind::Error,
            format!("{message} — {action}"),
        ));
        *lock(&self.toast_text) = message;
        self.refresh();
    }
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
