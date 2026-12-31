//! State shared between the UI thread, the hotkey/overlay thread and the
//! detector thread.

use crate::core::profile::GameProfile;
use crate::lang::Lang;
use crate::settings::Settings;
use crate::AppWeak;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64};
use std::sync::{Arc, Mutex};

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
}

impl Shared {
    pub fn new(settings: Settings, lang: Lang, settings_path: PathBuf, lang_dir: PathBuf) -> Self {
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
        }
    }

    /// The current settings as the game profile the core works with.
    pub fn profile(&self) -> GameProfile {
        GameProfile::from(&*self.settings.lock().unwrap())
    }

    pub fn save(&self) -> bool {
        let s = self.settings.lock().unwrap().clone();
        s.save(&self.settings_path).is_ok()
    }

    pub fn toast(self: &Arc<Self>, msg: impl Into<String>) {
        *self.toast_text.lock().unwrap() = msg.into();
        self.refresh();
    }

    /// Push current state to the Slint window (safe from any thread).
    pub fn refresh(self: &Arc<Self>) {
        let Some(weak) = self.ui.lock().unwrap().clone() else {
            return;
        };
        let s = self.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| crate::sync(&ui, &s));
    }
}
