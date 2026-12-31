//! Language packs in `lang/*.ini` — plain `key=value`, no sections, `` `n ``
//! in values becomes a newline (same format the AHK version reads).
//!
//! A key the pack does not hold no longer shows up as the key itself: the
//! interface shows a readable placeholder and the missing key is recorded,
//! so the diagnostics panel can name it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Shown when no language pack could be read at all. The pack cannot
/// provide its own wording in that case, so only the file to restore is
/// named here; every other message comes from `lang/*.ini`.
pub const LANG_LOAD_FAIL_HINT: &str = "[lang]";

/// The last resort when the pack does not even hold the placeholder key.
pub const LANG_MISSING_TEXT: &str = "⚠ missing translation";

/// The key the packs hold for the "this key is missing" case.
const MISSING_KEY: &str = "msg_missing_key";

/// Every key the interface and the error messages rely on.
///
/// The test below makes sure both packs hold all of them: a new text that
/// only lands in one language pack fails the build.
pub const REQUIRED_KEYS: &[&str] = &[
    "admin_restart",
    "author",
    "btn_copy_diagnostics",
    "btn_exit",
    "btn_overlay",
    "btn_restore",
    "btn_start",
    "btn_stop",
    "color_tolerance",
    "controls",
    "detect_title",
    "diagnostics_capture",
    "diagnostics_copied",
    "diagnostics_copy_failed",
    "diagnostics_events",
    "diagnostics_health",
    "diagnostics_held_keys",
    "diagnostics_inject_failures",
    "diagnostics_none",
    "diagnostics_title",
    "difficulty",
    "display_info",
    "drag_help",
    "enable_blue",
    "enable_green",
    "enable_pink",
    "err_capture_access_lost",
    "err_capture_access_lost_action",
    "err_capture_fixture",
    "err_capture_fixture_action",
    "err_capture_no_output",
    "err_capture_no_output_action",
    "err_capture_windows",
    "err_capture_windows_action",
    "err_hotkey_register",
    "err_hotkey_register_action",
    "err_hotkey_taken",
    "err_hotkey_taken_action",
    "err_hotkey_unavailable",
    "err_hotkey_unavailable_action",
    "err_inject_blocked",
    "err_inject_blocked_action",
    "err_inject_queue_full",
    "err_inject_queue_full_action",
    "err_inject_unknown",
    "err_inject_unknown_action",
    "err_lang_missing_key",
    "err_lang_missing_key_action",
    "err_lang_missing_pack",
    "err_lang_missing_pack_action",
    "err_lang_parse",
    "err_lang_parse_action",
    "err_settings_io",
    "err_settings_io_action",
    "err_settings_parse",
    "err_settings_parse_action",
    "err_settings_schema",
    "err_settings_schema_action",
    "event_capture_lost",
    "event_error",
    "event_hit",
    "event_hotkey",
    "event_inject_failed",
    "event_log",
    "event_status",
    "f12_help",
    "f1_help",
    "f3_help",
    "f4_help",
    "hits",
    "hotkey_exit",
    "hotkey_restore_defaults",
    "hotkey_state_disabled",
    "hotkey_state_fail",
    "hotkey_state_ok",
    "hotkey_status",
    "hotkey_title",
    "hotkey_toggle_automation",
    "hotkey_toggle_overlay",
    "language",
    "language_name",
    "language_status_fallback",
    "language_status_ok",
    "left_button",
    "msg_missing_key",
    "parameters",
    "permissions",
    "rapid_hit",
    "report_build",
    "report_capture",
    "report_events",
    "report_generated",
    "report_held_keys",
    "report_hits",
    "report_hotkeys",
    "report_inject_failures",
    "report_language",
    "report_log",
    "report_none",
    "report_off",
    "report_on",
    "report_os",
    "report_privilege",
    "report_privilege_admin",
    "report_privilege_user",
    "report_profile",
    "report_state_fail",
    "report_state_ok",
    "report_title",
    "report_version",
    "resolution",
    "right_button",
    "settings_imported",
    "settings_saved",
    "status_ready",
    "status_running",
    "status_stopped",
    "status_text",
    "system_requirements",
    "title",
    "tolerance_hint",
    "tooltip_automation_start",
    "tooltip_automation_stop",
    "tooltip_capture_interrupted",
    "tooltip_exit",
    "tooltip_hotkey_disabled",
    "tooltip_hotkey_enabled",
    "tooltip_hotkey_failed",
    "tooltip_input_blocked",
    "tooltip_language_load_fail",
    "tooltip_move",
    "tooltip_overlay_hide",
    "tooltip_overlay_show",
    "tooltip_position_updated",
    "tooltip_resize",
    "tooltip_restore",
    "tooltip_settings_save_fail",
    "tooltip_size_updated",
    "tooltip_startup",
    "version",
    "warning",
];

#[derive(Debug, Default)]
pub struct Lang {
    entries: HashMap<String, String>,
    /// True when no language pack could be loaded at all.
    pub failed: bool,
    /// The language code the user asked for, when it was not available and
    /// the fallback pack had to be used instead.
    pub fallback_from: Option<String>,
    /// The keys the interface asked for but the pack does not hold.
    missing: Mutex<Vec<String>>,
}

impl Lang {
    /// Load the pack for `code`, falling back to `zh-TW` when the
    /// requested pack is missing or empty.
    pub fn load(lang_dir: &Path, code: &str) -> Lang {
        let mut l = Lang::default();
        for (index, c) in [code, "zh-TW"].iter().enumerate() {
            let path = lang_dir.join(format!("{c}.ini"));
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let entries = parse(&text);
            if entries.is_empty() {
                continue;
            }
            l.entries = entries;
            if index == 1 {
                l.fallback_from = Some(code.to_string());
            }
            break;
        }
        l.failed = l.entries.is_empty();
        l
    }

    /// The text of one key.
    ///
    /// A key the pack does not hold yields a readable placeholder (the pack
    /// carries the wording for that case) and is remembered, so the
    /// diagnostics panel can name it. The key itself is never shown.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(value) = self.entries.get(key) {
            return value.as_str();
        }
        self.note_missing(key);
        match self.entries.get(MISSING_KEY) {
            Some(value) => value.as_str(),
            None => LANG_MISSING_TEXT,
        }
    }

    /// Whether the pack holds the key.
    pub fn has(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// The keys of `REQUIRED_KEYS` the pack does not hold.
    ///
    /// The interface and the error messages rely on them, so a pack that
    /// lacks one of them is reported at startup instead of showing an
    /// empty text later.
    pub fn missing_required(&self) -> Vec<String> {
        REQUIRED_KEYS
            .iter()
            .filter(|key| !self.has(key))
            .map(|key| key.to_string())
            .collect()
    }

    /// The text of one key with its placeholders filled in.
    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.get(key).to_string();
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// Add or replace one entry. Used by the tests and by the fallback of
    /// a pack that has to be completed.
    #[allow(dead_code)]
    pub fn insert(&mut self, key: &str, value: &str) {
        self.entries.insert(key.to_string(), value.to_string());
    }

    /// The keys the interface asked for but the pack does not hold.
    #[allow(dead_code)]
    pub fn missing_keys(&self) -> Vec<String> {
        self.missing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Take the missing keys, so they are reported only once.
    pub fn take_missing(&mut self) -> Vec<String> {
        let mut missing = self.missing.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *missing)
    }

    /// Remember that a key was asked for but is not there.
    fn note_missing(&self, key: &str) {
        let mut missing = self.missing.lock().unwrap_or_else(|e| e.into_inner());
        if !missing.iter().any(|k| k == key) {
            missing.push(key.to_string());
        }
    }
}

fn parse(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().replace("`n", "\n"));
        }
    }
    map
}

/// One entry per `*.ini` in the language directory. The display name comes
/// from the pack's `language_name` key, falling back to the file name.
pub fn list(lang_dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(lang_dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("ini") {
            continue;
        }
        let Some(code) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = std::fs::read_to_string(&p)
            .ok()
            .and_then(|t| parse(&t).remove("language_name"))
            .unwrap_or_else(|| code.to_string());
        out.push((code.to_string(), name));
    }
    out.sort();
    out
}

/// The language pack of the running tool.
///
/// The pack is replaced as a whole: the readers take the pack of the
/// moment and work with it, so a reader never sees a half-loaded pack.
pub struct LangStore {
    current: Mutex<Arc<Lang>>,
    /// The directory the packs live in.
    dir: PathBuf,
}

impl LangStore {
    /// The pack of the tool.
    pub fn new(lang: Lang, dir: PathBuf) -> Arc<LangStore> {
        Arc::new(LangStore {
            current: Mutex::new(Arc::new(lang)),
            dir,
        })
    }

    /// The pack of the moment.
    pub fn get(&self) -> Arc<Lang> {
        lock(&self.current).clone()
    }

    /// Replace the pack: the user picked another language.
    ///
    /// The keys the new pack does not hold are taken out of it and handed
    /// back, so the diagnostics can name them.
    pub fn replace(&self, lang: Lang) -> Vec<String> {
        let mut lang = lang;
        let missing = lang.take_missing();
        *lock(&self.current) = Arc::new(lang);
        missing
    }

    /// The directory the packs live in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("bd2-lang-test-{}-{}", name, std::process::id()));
        p
    }

    /// The language packs of the repository.
    fn packs_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("lang")
    }

    fn pack_keys(path: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(path).expect("the language pack must be readable");
        let mut keys: Vec<String> = parse(&text).into_keys().collect();
        keys.sort();
        keys
    }

    #[test]
    fn missing_pack_is_reported_as_failed() {
        let dir = scratch("missing");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let l = Lang::load(&dir, "en-US");
        assert!(l.failed, "missing pack must be reported");
        assert!(l.fallback_from.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fallback_pack_is_reported_with_the_requested_code() {
        let dir = scratch("fallback");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("zh-TW.ini"),
            "title=測試\nlanguage_name=繁體中文\n",
        )
        .unwrap();
        let l = Lang::load(&dir, "en-US");
        assert!(!l.failed, "fallback pack must not count as failure");
        assert_eq!(l.fallback_from.as_deref(), Some("en-US"));
        assert_eq!(l.get("title"), "測試");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn empty_pack_falls_back_to_the_default_one() {
        let dir = scratch("empty");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("en-US.ini"), "; only a comment\n").unwrap();
        std::fs::write(dir.join("zh-TW.ini"), "title=測試\n").unwrap();
        let l = Lang::load(&dir, "en-US");
        assert!(!l.failed);
        assert_eq!(l.fallback_from.as_deref(), Some("en-US"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_key_shows_a_readable_text_and_not_the_key() {
        let mut l = Lang::default();
        l.insert("msg_missing_key", "⚠️ 缺少翻譯");
        let text = l.get("f1_help");
        assert_ne!(text, "f1_help", "the key itself must not be shown");
        assert_eq!(text, "⚠️ 缺少翻譯");
        assert_eq!(l.missing_keys(), vec!["f1_help".to_string()]);
    }

    #[test]
    fn the_both_packs_hold_the_same_keys() {
        let dir = packs_dir();
        let zh = pack_keys(&dir.join("zh-TW.ini"));
        let en = pack_keys(&dir.join("en-US.ini"));
        assert_eq!(zh, en, "the two language packs must hold the same keys");
    }

    #[test]
    fn the_both_packs_hold_every_key_the_code_asks_for() {
        let dir = packs_dir();
        for (name, keys) in [
            ("zh-TW.ini", pack_keys(&dir.join("zh-TW.ini"))),
            ("en-US.ini", pack_keys(&dir.join("en-US.ini"))),
        ] {
            for key in REQUIRED_KEYS {
                assert!(keys.iter().any(|k| k == key), "{name} lacks the key {key}");
            }
        }
    }
}
