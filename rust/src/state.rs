//! State shared between the UI thread, the hotkey/overlay thread and the
//! detector thread.

use crate::core::profile::GameProfile;
use crate::diagnostics::Diagnostics;
use crate::engine::events::{Event, EventKind};
use crate::error::AppError;
use crate::lang::Lang;
use crate::settings::Settings;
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
}

pub struct Shared {
    pub settings: Mutex<Settings>,
    pub lang: Mutex<Lang>,
    pub running: AtomicBool,
    pub overlay_visible: AtomicBool,
    pub hits: AtomicU64,
    /// Last one-line notification shown in the status strip.
    pub toast_text: Mutex<String>,
    /// Which global hotkeys could be registered (F1/F3/F4/F12).
    pub hotkeys: Mutex<Vec<HotkeyInfo>>,
    /// Message-window handle of the hotkey/overlay thread (for PostMessage).
    pub win_hwnd: AtomicI64,
    pub ui: Mutex<Option<AppWeak>>,
    pub settings_path: PathBuf,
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
}

impl Shared {
    pub fn new(
        settings: Settings,
        lang: Lang,
        settings_path: PathBuf,
        lang_dir: PathBuf,
        diag: Arc<Diagnostics>,
    ) -> Self {
        Shared {
            settings: Mutex::new(settings),
            lang: Mutex::new(lang),
            running: AtomicBool::new(false),
            overlay_visible: AtomicBool::new(false),
            hits: AtomicU64::new(0),
            toast_text: Mutex::new(String::new()),
            hotkeys: Mutex::new(Vec::new()),
            win_hwnd: AtomicI64::new(0),
            ui: Mutex::new(None),
            settings_path,
            lang_dir,
            diag,
            dirty: AtomicBool::new(true),
        }
    }

    /// The current settings as the game profile the core works with.
    pub fn profile(&self) -> GameProfile {
        GameProfile::from(&*lock(&self.settings))
    }

    pub fn save(&self) -> bool {
        let s = lock(&self.settings).clone();
        s.save(&self.settings_path).is_ok()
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
