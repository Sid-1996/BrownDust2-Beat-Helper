//! The state the interface shows.
//!
//! The interface owns this snapshot and nobody else: the worker cannot
//! write into it and the platform thread cannot either. The events
//! arrive through one channel and are merged here, and the latest value
//! wins — a burst of hits costs one update, not one update per hit.
//!
//! The snapshot is read-only for everybody else: the interface renders
//! it, it never shares it.

use crate::engine::events::{Event, HotkeyInfo};
use crate::lang::Lang;

/// The state the interface renders.
#[derive(Clone, Debug, Default)]
pub struct UiSnapshot {
    /// Whether the automation runs.
    pub running: bool,
    /// How many notes were hit.
    pub hits: u64,
    /// The last one-line notification of the status strip.
    pub toast: String,
    /// The last failure, with its advice.
    pub last_error: Option<String>,
    /// Which global hotkeys could be registered.
    pub hotkeys: Vec<HotkeyInfo>,
    /// Whether Windows refused an injected key: the user may want to
    /// start the tool as administrator.
    pub needs_admin: bool,
}

impl UiSnapshot {
    /// A snapshot of a tool that does nothing yet.
    pub fn new() -> UiSnapshot {
        UiSnapshot::default()
    }

    /// Merge one event into the snapshot.
    ///
    /// The latest value wins: the state of the snapshot is always the
    /// state of the last event. Returns whether something changed, so the
    /// interface knows whether it has to redraw.
    pub fn apply(&mut self, event: &Event, lang: &Lang) -> bool {
        match event {
            Event::Status { running, .. } => {
                if self.running == *running {
                    return false;
                }
                self.running = *running;
                self.toast = lang
                    .get(if *running {
                        "tooltip_automation_start"
                    } else {
                        "tooltip_automation_stop"
                    })
                    .to_string();
                true
            }
            Event::Hit { .. } => {
                self.hits += 1;
                true
            }
            Event::Error {
                message, advice, ..
            } => {
                self.toast = message.clone();
                self.last_error = Some(format!("{message} — {advice}"));
                true
            }
            Event::Hotkeys { infos, .. } => {
                self.hotkeys = infos.clone();
                true
            }
            Event::NeedsAdmin { .. } => {
                self.needs_admin = true;
                true
            }
            Event::Toast { text, .. } => {
                self.toast = text.clone();
                true
            }
            // The settings are read again by the interface, not copied
            // into the snapshot.
            Event::SettingsChanged { .. } => true,
            Event::InjectFailed { .. }
            | Event::CaptureLost { .. }
            | Event::HotkeyFailed { .. }
            | Event::Log { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;

    fn lang() -> Lang {
        Lang::load(std::path::Path::new("does-not-exist"), "en-US")
    }

    #[test]
    fn the_latest_value_wins() {
        let mut snapshot = UiSnapshot::new();
        let lang = lang();
        // A burst of events: only the last value of every field is kept.
        snapshot.apply(&Event::status(true), &lang);
        snapshot.apply(&Event::hit("0x5A".into()), &lang);
        snapshot.apply(&Event::status(false), &lang);
        assert!(!snapshot.running, "the last status wins");
        assert_eq!(snapshot.hits, 1);
    }

    #[test]
    fn a_burst_of_hits_costs_one_update() {
        let mut snapshot = UiSnapshot::new();
        let lang = lang();
        let mut changed = false;
        for _ in 0..100 {
            changed = snapshot.apply(&Event::hit("0x5A".into()), &lang) || changed;
        }
        assert!(changed, "the interface has to redraw once");
        assert_eq!(snapshot.hits, 100, "every hit is counted");
    }

    #[test]
    fn the_same_status_twice_changes_nothing() {
        let mut snapshot = UiSnapshot::new();
        let lang = lang();
        assert!(snapshot.apply(&Event::status(true), &lang));
        assert!(
            !snapshot.apply(&Event::status(true), &lang),
            "the same status must not redraw the interface"
        );
    }

    #[test]
    fn the_error_shows_the_message_and_keeps_the_advice() {
        let mut snapshot = UiSnapshot::new();
        let lang = lang();
        snapshot.apply(
            &Event::error(
                "the key was refused".into(),
                "start as admin".into(),
                "inject_blocked",
            ),
            &lang,
        );
        assert_eq!(snapshot.toast, "the key was refused");
        assert_eq!(
            snapshot.last_error.as_deref(),
            Some("the key was refused — start as admin")
        );
    }

    #[test]
    fn the_toast_is_the_last_one() {
        let mut snapshot = UiSnapshot::new();
        let lang = lang();
        snapshot.apply(&Event::toast("first".into()), &lang);
        snapshot.apply(&Event::toast("second".into()), &lang);
        assert_eq!(snapshot.toast, "second");
    }

    #[test]
    fn the_hotkeys_and_the_admin_hint_are_kept() {
        let mut snapshot = UiSnapshot::new();
        let lang = lang();
        let infos = vec![HotkeyInfo {
            key: "F1".into(),
            ok: true,
            error: None,
            enabled: true,
        }];
        snapshot.apply(&Event::hotkeys(infos), &lang);
        snapshot.apply(&Event::needs_admin(), &lang);
        assert_eq!(snapshot.hotkeys.len(), 1);
        assert!(snapshot.needs_admin);
    }
}
