//! The typed errors of the tool.
//!
//! Every failure a user can run into has a name, a short message and the
//! action the user should take. Both texts are keys of `lang/*.ini`, so
//! they are shown in the language the user picked; the error type itself
//! only carries the data.
//!
//! The errors are the only way failures leave the layers: they travel
//! through the event stream (crate::engine::events) and end up in the
//! diagnostics panel. `eprintln!` is not a reporting channel any more.

use crate::lang::Lang;

/// The error of the whole application.
#[derive(Debug, Clone)]
pub enum AppError {
    /// The screen could not be captured.
    Capture(CaptureError),
    /// The key could not be injected.
    Inject(InjectError),
    /// A global hotkey could not be registered.
    Hotkey(HotkeyError),
    /// The settings file could not be read or written.
    Settings(SettingsError),
    /// The language pack is missing or incomplete.
    Lang(LangError),
}

impl AppError {
    /// The key of the short message shown in the interface.
    pub fn message_key(&self) -> &'static str {
        match self {
            AppError::Capture(e) => e.message_key(),
            AppError::Inject(e) => e.message_key(),
            AppError::Hotkey(e) => e.message_key(),
            AppError::Settings(e) => e.message_key(),
            AppError::Lang(e) => e.message_key(),
        }
    }

    /// The key of the advice shown next to the message.
    pub fn action_key(&self) -> &'static str {
        match self {
            AppError::Capture(e) => e.action_key(),
            AppError::Inject(e) => e.action_key(),
            AppError::Hotkey(e) => e.action_key(),
            AppError::Settings(e) => e.action_key(),
            AppError::Lang(e) => e.action_key(),
        }
    }

    /// The values of the placeholders of the two texts.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            AppError::Capture(e) => e.args(),
            AppError::Inject(e) => e.args(),
            AppError::Hotkey(e) => e.args(),
            AppError::Settings(e) => e.args(),
            AppError::Lang(e) => e.args(),
        }
    }

    /// The message and the advice, in the language of the user.
    pub fn texts(&self, lang: &Lang) -> (String, String) {
        let owned = self.args();
        let args: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
        (
            lang.format(self.message_key(), &args),
            lang.format(self.action_key(), &args),
        )
    }

    /// A short name of the failure, used in the diagnostics panel.
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Capture(e) => e.code(),
            AppError::Inject(e) => e.code(),
            AppError::Hotkey(e) => e.code(),
            AppError::Settings(e) => e.code(),
            AppError::Lang(e) => e.code(),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Capture(e) => write!(f, "{e}"),
            AppError::Inject(e) => write!(f, "{e}"),
            AppError::Hotkey(e) => write!(f, "{e}"),
            AppError::Settings(e) => write!(f, "{e}"),
            AppError::Lang(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AppError::Capture(e) => Some(e),
            AppError::Inject(e) => Some(e),
            AppError::Hotkey(e) => Some(e),
            AppError::Settings(e) => Some(e),
            AppError::Lang(e) => Some(e),
        }
    }
}

/// Why a frame could not be captured.
#[derive(Debug, Clone)]
pub enum CaptureError {
    /// The duplication session was lost (display change, fullscreen switch).
    AccessLost,
    /// No output contains the primary monitor's origin.
    NoOutput,
    /// Windows refused the operation.
    Windows(windows::core::Error),
    /// A recorded fixture could not be read.
    Fixture(String),
}

impl CaptureError {
    /// The key of the short message.
    pub fn message_key(&self) -> &'static str {
        match self {
            CaptureError::AccessLost => "err_capture_access_lost",
            CaptureError::NoOutput => "err_capture_no_output",
            CaptureError::Windows(_) => "err_capture_windows",
            CaptureError::Fixture(_) => "err_capture_fixture",
        }
    }

    /// The key of the advice.
    pub fn action_key(&self) -> &'static str {
        match self {
            CaptureError::AccessLost => "err_capture_access_lost_action",
            CaptureError::NoOutput => "err_capture_no_output_action",
            CaptureError::Windows(_) => "err_capture_windows_action",
            CaptureError::Fixture(_) => "err_capture_fixture_action",
        }
    }

    /// The values of the placeholders.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            CaptureError::Windows(e) => vec![("error", e.to_string())],
            CaptureError::Fixture(e) => vec![("error", e.clone())],
            _ => Vec::new(),
        }
    }

    /// A short name of the failure.
    pub fn code(&self) -> &'static str {
        match self {
            CaptureError::AccessLost => "capture_access_lost",
            CaptureError::NoOutput => "capture_no_output",
            CaptureError::Windows(_) => "capture_windows",
            CaptureError::Fixture(_) => "capture_fixture",
        }
    }
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::AccessLost => write!(f, "the duplication session was lost"),
            CaptureError::NoOutput => write!(f, "no output contains the primary monitor"),
            CaptureError::Windows(e) => write!(f, "{e}"),
            CaptureError::Fixture(e) => write!(f, "the fixture could not be read: {e}"),
        }
    }
}

impl std::error::Error for CaptureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CaptureError::Windows(e) => Some(e),
            _ => None,
        }
    }
}

impl From<windows::core::Error> for CaptureError {
    fn from(e: windows::core::Error) -> Self {
        CaptureError::Windows(e)
    }
}

/// Why a key could not be injected.
#[derive(Debug, Clone)]
pub enum InjectError {
    /// Windows refused the input: an elevated game rejects synthetic input
    /// through UIPI.
    Blocked,
    /// The input queue of the window was full.
    ///
    /// The model names the case; the injector does not tell the two
    /// failures apart yet.
    #[allow(dead_code)]
    QueueFull,
    /// Something else went wrong.
    ///
    /// The model names the case; every refused injection is reported as
    /// a blocked one today.
    #[allow(dead_code)]
    Unknown(String),
}

impl InjectError {
    /// The key of the short message.
    pub fn message_key(&self) -> &'static str {
        match self {
            InjectError::Blocked => "err_inject_blocked",
            InjectError::QueueFull => "err_inject_queue_full",
            InjectError::Unknown(_) => "err_inject_unknown",
        }
    }

    /// The key of the advice.
    pub fn action_key(&self) -> &'static str {
        match self {
            InjectError::Blocked => "err_inject_blocked_action",
            InjectError::QueueFull => "err_inject_queue_full_action",
            InjectError::Unknown(_) => "err_inject_unknown_action",
        }
    }

    /// The values of the placeholders.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            InjectError::Unknown(e) => vec![("error", e.clone())],
            _ => Vec::new(),
        }
    }

    /// A short name of the failure.
    pub fn code(&self) -> &'static str {
        match self {
            InjectError::Blocked => "inject_blocked",
            InjectError::QueueFull => "inject_queue_full",
            InjectError::Unknown(_) => "inject_unknown",
        }
    }
}

impl std::fmt::Display for InjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InjectError::Blocked => write!(f, "the injected key was rejected by windows"),
            InjectError::QueueFull => write!(f, "the input queue was full"),
            InjectError::Unknown(e) => write!(f, "the key could not be injected: {e}"),
        }
    }
}

impl std::error::Error for InjectError {}

/// Why a global hotkey could not be registered.
#[derive(Debug, Clone)]
pub enum HotkeyError {
    /// Another process owns the key already.
    AlreadyRegistered { key: String },
    /// Windows refused the registration.
    AccessDenied { key: String, code: u32 },
    /// The hotkeys could not be set up at all.
    Unavailable { reason: String },
}

impl HotkeyError {
    /// The key of the short message.
    pub fn message_key(&self) -> &'static str {
        match self {
            HotkeyError::AlreadyRegistered { .. } => "err_hotkey_taken",
            HotkeyError::AccessDenied { .. } => "err_hotkey_register",
            HotkeyError::Unavailable { .. } => "err_hotkey_unavailable",
        }
    }

    /// The key of the advice.
    pub fn action_key(&self) -> &'static str {
        match self {
            HotkeyError::AlreadyRegistered { .. } => "err_hotkey_taken_action",
            HotkeyError::AccessDenied { .. } => "err_hotkey_register_action",
            HotkeyError::Unavailable { .. } => "err_hotkey_unavailable_action",
        }
    }

    /// The values of the placeholders.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            HotkeyError::AlreadyRegistered { key } => vec![("key", key.clone())],
            HotkeyError::AccessDenied { key, code } => {
                vec![("key", key.clone()), ("error", format!("0x{code:08X}"))]
            }
            HotkeyError::Unavailable { reason } => vec![("error", reason.clone())],
        }
    }

    /// A short name of the failure.
    pub fn code(&self) -> &'static str {
        match self {
            HotkeyError::AlreadyRegistered { .. } => "hotkey_taken",
            HotkeyError::AccessDenied { .. } => "hotkey_register_failed",
            HotkeyError::Unavailable { .. } => "hotkey_unavailable",
        }
    }
}

impl std::fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HotkeyError::AlreadyRegistered { key } => {
                write!(f, "the hotkey {key} is already registered")
            }
            HotkeyError::AccessDenied { key, code } => {
                write!(f, "the hotkey {key} could not be registered (0x{code:08X})")
            }
            HotkeyError::Unavailable { reason } => {
                write!(f, "the hotkeys could not be set up: {reason}")
            }
        }
    }
}

impl std::error::Error for HotkeyError {}

/// Why the settings file could not be used.
#[derive(Debug, Clone)]
pub enum SettingsError {
    /// The file could not be read or written.
    Io(String),
    /// The file holds something this build does not understand.
    Parse(String),
    /// The file was written by a newer version of the tool.
    SchemaTooNew(String),
}

impl SettingsError {
    /// The key of the short message.
    pub fn message_key(&self) -> &'static str {
        match self {
            SettingsError::Io(_) => "err_settings_io",
            SettingsError::Parse(_) => "err_settings_parse",
            SettingsError::SchemaTooNew(_) => "err_settings_schema",
        }
    }

    /// The key of the advice.
    pub fn action_key(&self) -> &'static str {
        match self {
            SettingsError::Io(_) => "err_settings_io_action",
            SettingsError::Parse(_) => "err_settings_parse_action",
            SettingsError::SchemaTooNew(_) => "err_settings_schema_action",
        }
    }

    /// The values of the placeholders.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            SettingsError::Io(e) => vec![("error", e.clone())],
            SettingsError::Parse(e) => vec![("error", e.clone())],
            SettingsError::SchemaTooNew(e) => vec![("error", e.clone())],
        }
    }

    /// A short name of the failure.
    pub fn code(&self) -> &'static str {
        match self {
            SettingsError::Io(_) => "settings_io",
            SettingsError::Parse(_) => "settings_parse",
            SettingsError::SchemaTooNew(_) => "settings_schema_too_new",
        }
    }
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsError::Io(e) => write!(f, "the settings file could not be used: {e}"),
            SettingsError::Parse(e) => write!(f, "the settings file could not be parsed: {e}"),
            SettingsError::SchemaTooNew(e) => {
                write!(f, "the settings file was written by a newer version: {e}")
            }
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<std::io::Error> for SettingsError {
    fn from(e: std::io::Error) -> Self {
        SettingsError::Io(e.to_string())
    }
}

/// Why a language pack could not be used.
#[derive(Debug, Clone)]
pub enum LangError {
    /// The pack of the requested language does not exist.
    MissingPack { code: String },
    /// The pack does not hold a key the interface asked for.
    MissingKey { key: String },
    /// The pack could not be read.
    ///
    /// The model names the case; a pack that cannot be read is reported
    /// as a missing one today.
    #[allow(dead_code)]
    Parse(String),
}

impl LangError {
    /// The key of the short message.
    pub fn message_key(&self) -> &'static str {
        match self {
            LangError::MissingPack { .. } => "err_lang_missing_pack",
            LangError::MissingKey { .. } => "err_lang_missing_key",
            LangError::Parse(_) => "err_lang_parse",
        }
    }

    /// The key of the advice.
    pub fn action_key(&self) -> &'static str {
        match self {
            LangError::MissingPack { .. } => "err_lang_missing_pack_action",
            LangError::MissingKey { .. } => "err_lang_missing_key_action",
            LangError::Parse(_) => "err_lang_parse_action",
        }
    }

    /// The values of the placeholders.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            LangError::MissingPack { code } => vec![("code", code.clone())],
            LangError::MissingKey { key } => vec![("key", key.clone())],
            LangError::Parse(e) => vec![("error", e.clone())],
        }
    }

    /// A short name of the failure.
    pub fn code(&self) -> &'static str {
        match self {
            LangError::MissingPack { .. } => "lang_missing_pack",
            LangError::MissingKey { .. } => "lang_missing_key",
            LangError::Parse(_) => "lang_parse",
        }
    }
}

impl std::fmt::Display for LangError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LangError::MissingPack { code } => write!(f, "the language pack {code} is missing"),
            LangError::MissingKey { key } => write!(f, "the language pack lacks the key {key}"),
            LangError::Parse(e) => write!(f, "the language pack could not be read: {e}"),
        }
    }
}

impl std::error::Error for LangError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;

    fn lang() -> Lang {
        let mut l = Lang::default();
        l.insert("err_capture_access_lost", "capture lost");
        l.insert("err_capture_access_lost_action", "switch the display mode");
        l
    }

    #[test]
    fn every_error_has_a_message_and_an_advice() {
        let errors = vec![
            AppError::Capture(CaptureError::AccessLost),
            AppError::Capture(CaptureError::NoOutput),
            AppError::Capture(CaptureError::Fixture("broken".into())),
            AppError::Inject(InjectError::Blocked),
            AppError::Inject(InjectError::QueueFull),
            AppError::Inject(InjectError::Unknown("odd".into())),
            AppError::Hotkey(HotkeyError::AlreadyRegistered { key: "F1".into() }),
            AppError::Hotkey(HotkeyError::AccessDenied {
                key: "F3".into(),
                code: 0x80070581,
            }),
            AppError::Settings(SettingsError::Io("disk".into())),
            AppError::Settings(SettingsError::Parse("junk".into())),
            AppError::Settings(SettingsError::SchemaTooNew("v9".into())),
            AppError::Lang(LangError::MissingPack {
                code: "en-US".into(),
            }),
            AppError::Lang(LangError::MissingKey {
                key: "f1_help".into(),
            }),
            AppError::Lang(LangError::Parse("broken".into())),
        ];
        for e in errors {
            assert!(!e.message_key().is_empty(), "{e:?} needs a message key");
            assert!(!e.action_key().is_empty(), "{e:?} needs an advice key");
            assert!(!e.code().is_empty(), "{e:?} needs a code");
            assert!(!e.to_string().is_empty(), "{e:?} needs a display text");
        }
    }

    #[test]
    fn the_advice_is_rendered_in_the_language_of_the_user() {
        let e = AppError::Capture(CaptureError::AccessLost);
        let (msg, action) = e.texts(&lang());
        assert_eq!(msg, "capture lost");
        assert_eq!(action, "switch the display mode");
    }

    #[test]
    fn the_placeholders_are_filled_in() {
        let e = AppError::Hotkey(HotkeyError::AccessDenied {
            key: "F3".into(),
            code: 0x80070581,
        });
        let args = e.args();
        assert_eq!(args[0], ("key", "F3".to_string()));
        assert_eq!(args[1], ("error", "0x80070581".to_string()));
    }
}
