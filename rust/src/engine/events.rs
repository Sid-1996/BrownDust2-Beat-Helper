//! The events the engine publishes.
//!
//! Phase 2 turns these into the single way out of the engine (the UI and
//! the diagnostics read them instead of poking at a shared state object).
//!
//! Phase 1 only defines the vocabulary; nothing publishes it yet.
#![allow(dead_code)]

/// What happened inside the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// Automation was switched on.
    Started,
    /// Automation was switched off.
    Stopped,
    /// A note was hit.
    HitDetected,
    /// The capture session died (display change, fullscreen switch).
    CaptureLost,
    /// Windows refused the injected input (UIPI).
    InjectRejected,
}

/// One event of the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
}

impl Event {
    /// A new event.
    pub fn new(kind: EventKind) -> Event {
        Event { kind }
    }
}
