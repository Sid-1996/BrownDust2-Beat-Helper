//! The events of the engine.
//!
//! The event stream is the only way out of the engine: the worker
//! publishes, the interface drains the channel and the diagnostics layer
//! keeps the history. Every failure travels the same way, so there is no
//! second reporting channel (and no `eprintln!` as a primary one).
//!
//! The events carry the data the interface needs, so the interface never
//! has to look into the state of the worker to show it.

/// What happened inside the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// The automation was switched on or off.
    StatusChanged,
    /// A note was hit.
    HitDetected,
    /// Windows refused an injected key.
    InjectFailed,
    /// The capture session died (display change, fullscreen switch).
    CaptureLost,
    /// A global hotkey was registered (or could not be).
    HotkeyChanged,
    /// Something failed; the detail carries the message and the advice.
    Error,
    /// A note for the log.
    Log,
}

impl EventKind {
    /// The key of the label shown in the diagnostics panel.
    pub fn label_key(&self) -> &'static str {
        match self {
            EventKind::StatusChanged => "event_status",
            EventKind::HitDetected => "event_hit",
            EventKind::InjectFailed => "event_inject_failed",
            EventKind::CaptureLost => "event_capture_lost",
            EventKind::HotkeyChanged => "event_hotkey",
            EventKind::Error => "event_error",
            EventKind::Log => "event_log",
        }
    }

    /// A short name of the kind, used in the file log.
    pub fn code(&self) -> &'static str {
        match self {
            EventKind::StatusChanged => "status",
            EventKind::HitDetected => "hit",
            EventKind::InjectFailed => "inject_failed",
            EventKind::CaptureLost => "capture_lost",
            EventKind::HotkeyChanged => "hotkey",
            EventKind::Error => "error",
            EventKind::Log => "log",
        }
    }
}

/// The result of registering one global hotkey.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// One event of the engine.
///
/// The variants carry the data the interface shows, so the interface
/// never has to ask the worker what it is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The automation was switched on or off.
    Status {
        /// Whether the automation runs now.
        running: bool,
        /// The short name of the state, for the history.
        detail: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// A note was hit.
    Hit {
        /// The key that was played.
        key: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// Windows refused an injected key.
    InjectFailed {
        /// The key Windows refused.
        key: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// The capture session died (display change, fullscreen switch).
    CaptureLost {
        /// What happened.
        detail: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// A global hotkey could not be registered.
    HotkeyFailed {
        /// The key that could not be registered.
        key: String,
        /// The message for the history.
        detail: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// The hotkeys are registered: the interface shows their state.
    Hotkeys {
        /// The state of every action.
        infos: Vec<HotkeyInfo>,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// Something failed.
    Error {
        /// The short message for the user.
        message: String,
        /// The advice for the user.
        advice: String,
        /// The machine readable name of the failure, for the file log.
        code: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// Windows refused the input: the user may want to start the tool as
    /// administrator.
    NeedsAdmin {
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// A one-line notification for the status strip.
    Toast {
        /// The text of the notification.
        text: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// The settings changed: the interface reads them again.
    SettingsChanged {
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
    /// A note for the log.
    Log {
        /// The note.
        detail: String,
        /// Milliseconds since the epoch.
        at_ms: u64,
    },
}

impl Event {
    /// The automation was switched on or off.
    pub fn status(running: bool) -> Event {
        Event::Status {
            running,
            detail: if running { "started" } else { "stopped" }.to_string(),
            at_ms: now_ms(),
        }
    }

    /// A note was hit.
    pub fn hit(key: String) -> Event {
        Event::Hit {
            key,
            at_ms: now_ms(),
        }
    }

    /// Windows refused an injected key.
    pub fn inject_failed(key: String) -> Event {
        Event::InjectFailed {
            key,
            at_ms: now_ms(),
        }
    }

    /// The capture session died.
    pub fn capture_lost(detail: String) -> Event {
        Event::CaptureLost {
            detail,
            at_ms: now_ms(),
        }
    }

    /// A global hotkey could not be registered.
    pub fn hotkey_failed(key: String, detail: String) -> Event {
        Event::HotkeyFailed {
            key,
            detail,
            at_ms: now_ms(),
        }
    }

    /// The hotkeys are registered.
    pub fn hotkeys(infos: Vec<HotkeyInfo>) -> Event {
        Event::Hotkeys {
            infos,
            at_ms: now_ms(),
        }
    }

    /// Something failed.
    pub fn error(message: String, advice: String, code: impl Into<String>) -> Event {
        Event::Error {
            message,
            advice,
            code: code.into(),
            at_ms: now_ms(),
        }
    }

    /// Windows refused the input.
    pub fn needs_admin() -> Event {
        Event::NeedsAdmin { at_ms: now_ms() }
    }

    /// A one-line notification for the status strip.
    pub fn toast(text: String) -> Event {
        Event::Toast {
            text,
            at_ms: now_ms(),
        }
    }

    /// The settings changed.
    pub fn settings_changed() -> Event {
        Event::SettingsChanged { at_ms: now_ms() }
    }

    /// A note for the log.
    pub fn log(detail: impl Into<String>) -> Event {
        Event::Log {
            detail: detail.into(),
            at_ms: now_ms(),
        }
    }

    /// The kind of the event for the history, if it is kept there.
    ///
    /// The events that only concern the interface (a toast, the list of
    /// the hotkeys, the hint about the administrator rights) are not
    /// written into the history: they would drown the failures.
    pub fn kind(&self) -> Option<EventKind> {
        match self {
            Event::Status { .. } => Some(EventKind::StatusChanged),
            Event::Hit { .. } => Some(EventKind::HitDetected),
            Event::InjectFailed { .. } => Some(EventKind::InjectFailed),
            Event::CaptureLost { .. } => Some(EventKind::CaptureLost),
            Event::HotkeyFailed { .. } => Some(EventKind::HotkeyChanged),
            Event::Error { .. } => Some(EventKind::Error),
            Event::Log { .. } => Some(EventKind::Log),
            Event::Hotkeys { .. }
            | Event::NeedsAdmin { .. }
            | Event::Toast { .. }
            | Event::SettingsChanged { .. } => None,
        }
    }

    /// The text of the event for the history and the file log.
    pub fn detail(&self) -> String {
        match self {
            Event::Status { detail, .. } => detail.clone(),
            Event::Hit { key, .. } => key.clone(),
            Event::InjectFailed { key, .. } => key.clone(),
            Event::CaptureLost { detail, .. } => detail.clone(),
            Event::HotkeyFailed { detail, .. } => detail.clone(),
            Event::Error {
                message, advice, ..
            } => {
                if advice.is_empty() {
                    message.clone()
                } else {
                    format!("{message} — {advice}")
                }
            }
            Event::Log { detail, .. } => detail.clone(),
            Event::Hotkeys { .. }
            | Event::NeedsAdmin { .. }
            | Event::Toast { .. }
            | Event::SettingsChanged { .. } => String::new(),
        }
    }

    /// When it happened, in milliseconds since the epoch.
    pub fn at_ms(&self) -> u64 {
        match self {
            Event::Status { at_ms, .. }
            | Event::Hit { at_ms, .. }
            | Event::InjectFailed { at_ms, .. }
            | Event::CaptureLost { at_ms, .. }
            | Event::HotkeyFailed { at_ms, .. }
            | Event::Hotkeys { at_ms, .. }
            | Event::Error { at_ms, .. }
            | Event::NeedsAdmin { at_ms, .. }
            | Event::Toast { at_ms, .. }
            | Event::SettingsChanged { at_ms, .. }
            | Event::Log { at_ms, .. } => *at_ms,
        }
    }
}

/// The current time in milliseconds since the epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_label_and_a_code() {
        let kinds = [
            EventKind::StatusChanged,
            EventKind::HitDetected,
            EventKind::InjectFailed,
            EventKind::CaptureLost,
            EventKind::HotkeyChanged,
            EventKind::Error,
            EventKind::Log,
        ];
        for k in kinds {
            assert!(!k.label_key().is_empty());
            assert!(!k.code().is_empty());
        }
    }

    #[test]
    fn the_failures_are_kept_in_the_history() {
        assert_eq!(Event::status(true).kind(), Some(EventKind::StatusChanged));
        assert_eq!(
            Event::hit("0x5A".into()).kind(),
            Some(EventKind::HitDetected)
        );
        assert_eq!(
            Event::inject_failed("0x5A".into()).kind(),
            Some(EventKind::InjectFailed)
        );
        assert_eq!(
            Event::capture_lost("gone".into()).kind(),
            Some(EventKind::CaptureLost)
        );
        assert_eq!(
            Event::hotkey_failed("F1".into(), "taken".into()).kind(),
            Some(EventKind::HotkeyChanged)
        );
        assert_eq!(
            Event::error("boom".into(), "restart".into(), "boom_code").kind(),
            Some(EventKind::Error)
        );
        assert_eq!(Event::log("note").kind(), Some(EventKind::Log));
    }

    #[test]
    fn the_interface_events_stay_out_of_the_history() {
        // They would drown the failures in the diagnostics panel.
        assert_eq!(Event::toast("hello".into()).kind(), None);
        assert_eq!(Event::hotkeys(Vec::new()).kind(), None);
        assert_eq!(Event::needs_admin().kind(), None);
        assert_eq!(Event::settings_changed().kind(), None);
    }

    #[test]
    fn the_error_carries_the_message_and_the_advice() {
        let event = Event::error(
            "the key was refused".into(),
            "start as admin".into(),
            "inject_blocked",
        );
        assert_eq!(event.detail(), "the key was refused — start as admin");
    }

    #[test]
    fn the_status_names_the_state() {
        assert_eq!(Event::status(true).detail(), "started");
        assert_eq!(Event::status(false).detail(), "stopped");
    }
}
