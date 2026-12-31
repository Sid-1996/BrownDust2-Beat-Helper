//! The player layer: which keys a human is physically holding.
//!
//! The tool has two logical layers that share one Windows keyboard state:
//!
//! * the **tool layer** — the events the `KeyLedger` injects with
//!   `SendInput`;
//! * the **player layer** — the real keyboard events observed by the
//!   `WH_KEYBOARD_LL` hook in `win.rs`.
//!
//! Windows merges both into a single key state, so the ledger consults
//! this type before it injects a key-up: while the player physically holds
//! a key, an injected up would cut the player's hold, so it is suppressed.
//!
//! The type is lock free on purpose, like the ledger: the keyboard hook
//! callback and the panic hook may both touch it without waiting for a
//! mutex another thread holds.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The number of virtual-key codes that exist (VK codes are 0..=254).
const KEY_COUNT: usize = 256;

/// The physical key state and the arbitration counters.
#[derive(Debug)]
pub struct HumanKeys {
    /// Whether the player is currently holding each virtual key.
    down: [AtomicBool; KEY_COUNT],
    /// The keys this layer tracks. Empty means every key is tracked (the
    /// unit-test default); the running tool passes its known keys, so the
    /// diagnostics never list unrelated keys such as W/A/S/D.
    tracked: Vec<u16>,
    /// The master switch of the arbitration. When off, the ledger behaves
    /// exactly as it did before the collaboration feature.
    enabled: AtomicBool,
    /// Physical key events observed (injected events are not counted).
    events: AtomicU64,
    /// Tool key-ups suppressed because the player held the key.
    suppressed: AtomicU64,
    /// Blue taps that collided with a physical hold.
    collisions: AtomicU64,
}

impl HumanKeys {
    /// A player layer that tracks every key.
    ///
    /// The running tool uses [`HumanKeys::with_tracked`]; this constructor
    /// is kept for the unit tests and ad-hoc use.
    #[allow(dead_code)]
    pub fn new(enabled: bool) -> HumanKeys {
        Self::with_tracked(enabled, Vec::new())
    }

    /// A player layer tracking only the keys the tool may press.
    pub fn with_tracked(enabled: bool, tracked: Vec<u16>) -> HumanKeys {
        HumanKeys {
            down: [const { AtomicBool::new(false) }; KEY_COUNT],
            tracked,
            enabled: AtomicBool::new(enabled),
            events: AtomicU64::new(0),
            suppressed: AtomicU64::new(0),
            collisions: AtomicU64::new(0),
        }
    }

    /// The tracked keys; an empty slice means every key is tracked.
    pub fn tracked_keys(&self) -> &[u16] {
        &self.tracked
    }

    /// Whether a key belongs to the tracked set.
    fn is_tracked(&self, vk: u16) -> bool {
        self.tracked.is_empty() || self.tracked.contains(&vk)
    }

    /// Switch the arbitration on or off at runtime.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    /// Whether the arbitration is active.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// Record one physical key transition.
    ///
    /// The caller (the low-level keyboard hook) must already have filtered
    /// out events Windows marked as injected: this type has no way to tell
    /// a real event from a synthetic one.
    pub fn record(&self, vk: u16, is_down: bool) {
        if !self.is_tracked(vk) {
            return;
        }
        let Some(slot) = self.slot(vk) else {
            return;
        };
        slot.store(is_down, Ordering::Release);
        self.events.fetch_add(1, Ordering::Relaxed);
    }

    /// Seed the state without counting an event (startup polling).
    pub fn seed(&self, vk: u16, is_down: bool) {
        if !self.is_tracked(vk) {
            return;
        }
        if let Some(slot) = self.slot(vk) {
            slot.store(is_down, Ordering::Release);
        }
    }

    /// Whether the player is physically holding the key right now.
    pub fn is_down(&self, vk: u16) -> bool {
        self.slot(vk)
            .map(|slot| slot.load(Ordering::Acquire))
            .unwrap_or(false)
    }

    /// The keys the player is holding right now, in VK order.
    pub fn held_keys(&self) -> Vec<u16> {
        let mut held = Vec::new();
        for vk in 0..KEY_COUNT as u16 {
            if self.down[vk as usize].load(Ordering::Acquire) {
                held.push(vk);
            }
        }
        held
    }

    /// Count one suppressed tool key-up.
    pub fn note_suppressed(&self) {
        self.suppressed.fetch_add(1, Ordering::Relaxed);
    }

    /// Count one blue tap that collided with a physical hold.
    pub fn note_collision(&self) {
        self.collisions.fetch_add(1, Ordering::Relaxed);
    }

    /// How many tool key-ups were suppressed so far.
    pub fn suppressed_count(&self) -> u64 {
        self.suppressed.load(Ordering::Relaxed)
    }

    /// How many tap collisions were handled so far.
    pub fn collision_count(&self) -> u64 {
        self.collisions.load(Ordering::Relaxed)
    }

    /// How many physical key events were observed so far.
    #[allow(dead_code)]
    pub fn event_count(&self) -> u64 {
        self.events.load(Ordering::Relaxed)
    }

    /// The slot of a virtual key, when the code is in range.
    fn slot(&self, vk: u16) -> Option<&AtomicBool> {
        self.down.get(vk as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_Z: u16 = 0x5A;

    #[test]
    fn records_physical_transitions() {
        let human = HumanKeys::new(true);
        assert!(!human.is_down(VK_Z));
        human.record(VK_Z, true);
        assert!(human.is_down(VK_Z));
        human.record(VK_Z, false);
        assert!(!human.is_down(VK_Z));
        assert_eq!(human.event_count(), 2);
    }

    #[test]
    fn seed_sets_state_without_counting_events() {
        let human = HumanKeys::new(true);
        human.seed(VK_Z, true);
        assert!(human.is_down(VK_Z));
        assert_eq!(human.event_count(), 0);
    }

    #[test]
    fn held_keys_are_listed_in_vk_order() {
        let human = HumanKeys::new(true);
        human.record(0xBF, true);
        human.record(VK_Z, true);
        assert_eq!(human.held_keys(), vec![VK_Z, 0xBF]);
    }

    #[test]
    fn unknown_vk_codes_are_ignored() {
        let human = HumanKeys::new(true);
        human.record(0xFFFF, true);
        assert!(!human.is_down(0xFFFF));
    }

    #[test]
    fn the_switch_is_read_at_every_check() {
        let human = HumanKeys::new(false);
        assert!(!human.is_enabled());
        human.set_enabled(true);
        assert!(human.is_enabled());
    }

    #[test]
    fn counters_only_move_through_their_notes() {
        let human = HumanKeys::new(true);
        human.note_suppressed();
        human.note_suppressed();
        human.note_collision();
        assert_eq!(human.suppressed_count(), 2);
        assert_eq!(human.collision_count(), 1);
    }
}
