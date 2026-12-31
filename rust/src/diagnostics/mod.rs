//! The diagnostics layer.
//!
//! Everything the user cannot see but needs when something goes wrong ends
//! up here: the last 256 events in memory, an optional file log in
//! `%LOCALAPPDATA%`, the health snapshot and the diagnostic summary the
//! user can paste into a bug report.
//!
//! The layer never holds screen content: only events, counters and the
//! settings summary. That keeps the export safe to share.

pub mod clipboard;
pub mod log;
pub mod report;
pub mod ring;

use crate::engine::events::Event;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

/// How many events are kept in memory.
pub const RING_CAPACITY: usize = 256;

/// The health of the tool, as far as it can be told without a game.
#[derive(Clone, Debug, Default)]
pub struct Health {
    /// How many notes were hit.
    pub hits: u64,
    /// How many key injections Windows refused.
    pub inject_failures: u64,
    /// Whether the capture session is alive.
    pub capture_ok: bool,
    /// The last capture failure, if there was one.
    pub capture_error: Option<String>,
    /// The last failure of any kind.
    pub last_error: Option<String>,
    /// The advice that belongs to the last failure.
    pub last_error_action: Option<String>,
}

/// The diagnostics of the running tool.
#[derive(Debug)]
pub struct Diagnostics {
    ring: Mutex<ring::Ring>,
    log: Mutex<Option<log::FileLog>>,
    subscribers: Mutex<Vec<Sender<Event>>>,
    health: Mutex<Health>,
}

impl Diagnostics {
    /// A diagnostics layer with an empty history.
    pub fn new() -> Diagnostics {
        Diagnostics::with_log_dir(log::log_dir().as_deref(), true)
    }

    /// A diagnostics layer whose file log goes into the given directory.
    ///
    /// The directory comes from the settings: `None` (or a switch that is
    /// off) keeps the events in memory only.
    pub fn with_log_dir(dir: Option<&std::path::Path>, enabled: bool) -> Diagnostics {
        Diagnostics {
            ring: Mutex::new(ring::Ring::new(RING_CAPACITY)),
            // The tests keep their writes out of the log of the user.
            log: Mutex::new(if cfg!(test) {
                None
            } else if enabled {
                match dir {
                    Some(d) => log::FileLog::open_in(d, crate::engine::events::now_ms()),
                    None => log::FileLog::open(crate::engine::events::now_ms()),
                }
            } else {
                None
            }),
            subscribers: Mutex::new(Vec::new()),
            health: Mutex::new(Health::default()),
        }
    }

    /// Publish an event: it goes into the history, into the file log and to
    /// every subscriber (the interface).
    pub fn publish(&self, event: Event) {
        // The events that only concern the interface (a toast, the list of
        // the hotkeys, the hint about the administrator rights) are not
        // written into the history: they would drown the failures.
        if let Some(kind) = event.kind() {
            let record = ring::Record {
                at_ms: event.at_ms(),
                kind,
                detail: event.detail(),
            };
            {
                let mut ring = lock(&self.ring);
                ring.push(record);
            }
            {
                let mut file = lock(&self.log);
                if let Some(log) = file.as_mut() {
                    // The file log names a failure by its code: the
                    // message is written for the user, the code is
                    // written to be searched for.
                    let tag = match &event {
                        Event::Error { code, .. } if !code.is_empty() => code.as_str(),
                        _ => kind.code(),
                    };
                    log.write_line(&format!(
                        "{} [{}] {}",
                        log::stamp(event.at_ms()),
                        tag,
                        event.detail()
                    ));
                }
            }
        }
        {
            let subs = lock(&self.subscribers);
            for sub in subs.iter() {
                // A subscriber that does not read fast enough must not
                // block the worker.
                let _ = sub.send(event.clone());
            }
        }
    }

    /// Subscribe to the events. The receiver is drained by the interface.
    pub fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = channel();
        let mut subs = lock(&self.subscribers);
        subs.push(tx);
        rx
    }

    /// The last events, oldest first.
    pub fn events(&self, max: usize) -> Vec<ring::Record> {
        let ring = lock(&self.ring);
        ring.snapshot(max)
    }

    /// The health snapshot.
    pub fn health(&self) -> Health {
        lock(&self.health).clone()
    }

    /// Count a hit.
    pub fn note_hit(&self) {
        let mut health = lock(&self.health);
        health.hits += 1;
    }

    /// Count a refused key injection.
    pub fn note_inject_failure(&self) {
        let mut health = lock(&self.health);
        health.inject_failures += 1;
    }

    /// The capture session works again.
    pub fn note_capture_ok(&self) {
        let mut health = lock(&self.health);
        health.capture_ok = true;
        health.capture_error = None;
    }

    /// The capture session died.
    pub fn note_capture_error(&self, message: String) {
        let mut health = lock(&self.health);
        health.capture_ok = false;
        health.capture_error = Some(message);
    }

    /// Remember the last failure and its advice.
    pub fn note_error(&self, message: String, action: Option<String>) {
        let mut health = lock(&self.health);
        health.last_error = Some(message);
        health.last_error_action = action;
    }

    /// The path of the file log, if there is one.
    pub fn log_path(&self) -> Option<std::path::PathBuf> {
        let file = lock(&self.log);
        file.as_ref().map(|f| f.path().to_path_buf())
    }
}

impl Default for Diagnostics {
    fn default() -> Self {
        Diagnostics::new()
    }
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
///
/// A panic in another thread must not make the whole tool unusable.
pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_events_are_kept_in_order() {
        let d = Diagnostics::new();
        d.publish(Event::log("first"));
        d.publish(Event::log("second"));
        let events = d.events(10);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].detail, "first");
        assert_eq!(events[1].detail, "second");
    }

    #[test]
    fn the_history_is_bounded() {
        let d = Diagnostics::new();
        for n in 0..(RING_CAPACITY + 20) {
            d.publish(Event::log(format!("event {n}")));
        }
        let events = d.events(1000);
        assert_eq!(events.len(), RING_CAPACITY);
        assert_eq!(events[0].detail, "event 20");
    }

    #[test]
    fn the_health_counts_hits_and_failures() {
        let d = Diagnostics::new();
        d.note_hit();
        d.note_hit();
        d.note_inject_failure();
        d.note_capture_error("lost".into());
        let h = d.health();
        assert_eq!(h.hits, 2);
        assert_eq!(h.inject_failures, 1);
        assert!(!h.capture_ok);
        assert_eq!(h.capture_error.as_deref(), Some("lost"));
    }

    #[test]
    fn a_subscriber_receives_the_events() {
        let d = Diagnostics::new();
        let rx = d.subscribe();
        d.publish(Event::error("boom".into(), String::new(), "boom"));
        let event = rx.try_recv().expect("the event must arrive");
        assert_eq!(event.detail(), "boom");
    }
}
