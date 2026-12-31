//! The events the engine publishes.
//!
//! The event stream is the only way out of the engine: the worker
//! publishes, the interface drains the channel and the diagnostics layer
//! keeps the history. Every failure travels the same way, so there is no
//! second reporting channel (and no `eprintln!` as a primary one).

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

/// One event of the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// What happened.
    pub kind: EventKind,
    /// The details: a key name, an error message, an advice.
    pub detail: String,
    /// Milliseconds since the epoch, so the log and the panel can show a
    /// wall clock time.
    pub at_ms: u64,
}

impl Event {
    /// A new event, stamped with the current time.
    pub fn new(kind: EventKind, detail: impl Into<String>) -> Event {
        Event {
            kind,
            detail: detail.into(),
            at_ms: now_ms(),
        }
    }

    /// A note for the log.
    pub fn log(detail: impl Into<String>) -> Event {
        Event::new(EventKind::Log, detail)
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
}
