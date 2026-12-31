//! Which keys this tool holds down — and the only way they are released.
//!
//! This module is the structural guarantee behind S4 ("a crash must not
//! take the keys with it"):
//!
//! * the ledger is the only place that knows which keys are down;
//! * every press and every release goes through it;
//! * there is exactly one release path, `release_all`, and every ending
//!   of the tool uses it — the normal stop, the error stop, the DXGI
//!   interruption and the panic;
//! * a RAII guard releases the keys even when the panic unwinds, and the
//!   panic hook releases them before anything else happens.
//!
//! The bookkeeping uses atomics instead of a lock: the panic hook must be
//! able to read the held keys without waiting for a mutex a panicking
//! thread may hold.

use crate::inject::human::HumanKeys;
use crate::inject::InputInjector;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;

/// How many keys can be down at the same time.
const MAX_HELD: usize = 8;

/// The keys that are down. Lock free on purpose: see the module comment.
#[derive(Debug)]
struct Held {
    slots: [AtomicU16; MAX_HELD],
}

impl Held {
    fn new() -> Held {
        Held {
            slots: [const { AtomicU16::new(0) }; MAX_HELD],
        }
    }

    /// Remember a key as down.
    fn press(&self, vk: u16) {
        if vk == 0 {
            return;
        }
        if self.keys().contains(&vk) {
            // The key is down already: pressing it twice must not hold it
            // twice.
            return;
        }
        for slot in self.slots.iter() {
            if slot.load(Ordering::Acquire) == 0
                && slot
                    .compare_exchange(0, vk, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                return;
            }
        }
    }

    /// Forget a key that was released.
    fn release(&self, vk: u16) {
        for slot in self.slots.iter() {
            if slot.load(Ordering::Acquire) == vk {
                let _ = slot.compare_exchange(vk, 0, Ordering::AcqRel, Ordering::Acquire);
            }
        }
    }

    /// The keys that are down.
    fn keys(&self) -> Vec<u16> {
        self.slots
            .iter()
            .filter_map(|slot| {
                let vk = slot.load(Ordering::Acquire);
                if vk == 0 {
                    None
                } else {
                    Some(vk)
                }
            })
            .collect()
    }

    /// Forget every key.
    fn clear(&self) {
        for slot in self.slots.iter() {
            slot.store(0, Ordering::Release);
        }
    }
}

/// The bookkeeping of the keys this tool pressed.
pub struct KeyLedger {
    /// The only way to reach Windows.
    injector: Arc<dyn InputInjector>,
    /// The keys this tool may hold.
    known: Vec<u16>,
    /// The keys that are down right now.
    held: Held,
    /// The player layer: the keys a human is physically holding. When
    /// absent, or when its switch is off, the ledger behaves exactly as it
    /// did before the collaboration feature.
    human: Option<Arc<HumanKeys>>,
}

impl KeyLedger {
    /// A ledger for the keys this tool may press, without a player layer.
    ///
    /// The running tool uses [`KeyLedger::with_human`]; this constructor is
    /// kept for the unit tests and embeddings that do not collaborate.
    #[allow(dead_code)]
    pub fn new(injector: Arc<dyn InputInjector>, known: &[u16]) -> KeyLedger {
        Self::with_human(injector, known, None)
    }

    /// A ledger that arbitrates against the player's physical key state.
    pub fn with_human(
        injector: Arc<dyn InputInjector>,
        known: &[u16],
        human: Option<Arc<HumanKeys>>,
    ) -> KeyLedger {
        KeyLedger {
            injector,
            known: known.to_vec(),
            held: Held::new(),
            human,
        }
    }

    /// The player layer, when collaboration is wired in.
    pub fn human(&self) -> Option<&Arc<HumanKeys>> {
        self.human.as_ref()
    }

    /// Whether the player is physically holding `vk` and the arbitration is
    /// switched on.
    fn physically_held(&self, vk: u16) -> bool {
        self.human
            .as_ref()
            .is_some_and(|human| human.is_enabled() && human.is_down(vk))
    }

    /// Whether the collaboration arbitration is active at all.
    pub fn collaboration_active(&self) -> bool {
        self.human.as_ref().is_some_and(|human| human.is_enabled())
    }

    /// Whether the player is physically holding `vk` with arbitration on.
    pub fn player_down(&self, vk: u16) -> bool {
        self.physically_held(vk)
    }

    /// Count one blue tap that collided with a physical hold.
    pub fn note_tap_collision(&self) {
        if let Some(human) = &self.human {
            human.note_collision();
        }
    }

    /// The keys the player is physically holding right now.
    pub fn human_held(&self) -> Vec<u16> {
        self.human
            .as_ref()
            .map(|human| human.held_keys())
            .unwrap_or_default()
    }

    /// How many tool releases were suppressed by the arbitration.
    pub fn suppressed_count(&self) -> u64 {
        self.human
            .as_ref()
            .map(|human| human.suppressed_count())
            .unwrap_or(0)
    }

    /// How many taps collided with a physical hold.
    pub fn collision_count(&self) -> u64 {
        self.human
            .as_ref()
            .map(|human| human.collision_count())
            .unwrap_or(0)
    }

    /// Press a key. This is the only way a key goes down.
    pub fn press(&self, vk: u16) -> bool {
        let ok = self.injector.key_down(vk);
        // The key is remembered even when Windows refused the press: a
        // refused press can still have left the key down.
        self.held.press(vk);
        ok
    }

    /// Release a key. This is the only way a key comes up again.
    ///
    /// While the player physically holds the same key, the injected up is
    /// withheld: it would cut the player's hold. The tool's own claim is
    /// dropped anyway, and the player's physical release ends the key.
    pub fn release(&self, vk: u16) -> bool {
        if self.physically_held(vk) {
            self.held.release(vk);
            if let Some(human) = &self.human {
                human.note_suppressed();
            }
            // Not an injection failure: the up was withheld on purpose.
            return true;
        }
        let ok = self.injector.key_up(vk);
        self.held.release(vk);
        ok
    }

    /// Release a key without arbitration.
    ///
    /// The tap hand-off pulse needs a real up even while the player holds
    /// the key, so the game sees a fresh up/down edge.
    pub fn release_forced(&self, vk: u16) -> bool {
        let ok = self.injector.key_up(vk);
        self.held.release(vk);
        ok
    }

    /// Forget the tool's claim on a key the player just released
    /// physically. The physical up already moved the merged key state, so
    /// a stale tool claim must not linger in the diagnostics.
    pub fn note_physical_up(&self, vk: u16) {
        self.held.release(vk);
    }

    /// Press and release a key as one action.
    pub fn tap(&self, vk: u16) -> bool {
        let down = self.press(vk);
        let up = self.release(vk);
        down && up
    }

    /// The single release path: let go of every key this tool may hold.
    ///
    /// Every ending of the tool calls this — the normal stop, the error
    /// stop, the DXGI interruption, the panic. Keys the player physically
    /// holds are left alone (their physical release ends them); every
    /// other known key is sent up, so a stuck injected key cannot survive.
    /// It returns how many ups were actually sent successfully.
    pub fn release_all(&self) -> usize {
        let mut released = 0;
        let mut seen: Vec<u16> = Vec::new();
        for vk in self.known.iter().chain(self.held.keys().iter()) {
            if seen.contains(vk) {
                // Every key comes up exactly once.
                continue;
            }
            seen.push(*vk);
            if self.physically_held(*vk) {
                // The player owns this key right now: do not cut their
                // hold. The claim is cleared with the rest below.
                if let Some(human) = &self.human {
                    human.note_suppressed();
                }
                continue;
            }
            if self.injector.key_up(*vk) {
                released += 1;
            }
        }
        self.held.clear();
        released
    }

    /// The keys that are down right now.
    pub fn held(&self) -> Vec<u16> {
        self.held.keys()
    }
}

/// Releases the keys when it is dropped.
///
/// The worker holds one of these: when the worker ends — normally, because
/// of an error or because a panic unwound the stack — the guard lets go of
/// the keys.
pub struct ReleaseGuard {
    ledger: Arc<KeyLedger>,
}

impl ReleaseGuard {
    /// A guard for the given ledger.
    pub fn new(ledger: Arc<KeyLedger>) -> ReleaseGuard {
        ReleaseGuard { ledger }
    }
}

impl Drop for ReleaseGuard {
    fn drop(&mut self) {
        self.ledger.release_all();
    }
}

/// Install the panic hook.
///
/// The hook does the minimum: it lets go of the keys and writes one line
/// into the log. No interface work, no lock that a panicking thread could
/// be holding.
pub fn install_panic_hook(ledger: Arc<KeyLedger>) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // The one release path: the panic lets go of every key.
        let released = ledger.release_all();
        crate::diagnostics::log::append_line(
            crate::engine::events::now_ms(),
            &format!("panic: {info} (released {released} key(s))"),
        );
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::profile::{VK_LEFT_ALT, VK_LEFT_TAP, VK_RIGHT_ALT, VK_RIGHT_TAP};
    use std::sync::Mutex;

    /// The tests share the one registered ledger, so they run one after the
    /// other.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// An injector that remembers every event.
    #[derive(Debug, Default)]
    struct Mock {
        events: Mutex<Vec<(u16, bool)>>,
    }

    impl Mock {
        /// How many key ups of that key the mock has seen.
        fn ups_of(&self, vk: u16) -> usize {
            self.events
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|(k, up)| *k == vk && *up)
                .count()
        }
    }

    impl InputInjector for Mock {
        fn key_down(&self, vk: u16) -> bool {
            self.events
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((vk, false));
            true
        }

        fn key_up(&self, vk: u16) -> bool {
            self.events
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((vk, true));
            true
        }
    }

    fn ledger_with(mock: Arc<Mock>) -> Arc<KeyLedger> {
        Arc::new(KeyLedger::new(
            mock,
            &[VK_LEFT_TAP, VK_RIGHT_TAP, VK_LEFT_ALT, VK_RIGHT_ALT],
        ))
    }

    #[test]
    fn the_ledger_remembers_what_is_down() {
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock);
        ledger.press(VK_LEFT_TAP);
        assert_eq!(ledger.held(), vec![VK_LEFT_TAP]);
        ledger.press(VK_LEFT_TAP);
        assert_eq!(
            ledger.held(),
            vec![VK_LEFT_TAP],
            "pressing twice must not duplicate"
        );
        ledger.release(VK_LEFT_TAP);
        assert!(ledger.held().is_empty());
    }

    #[test]
    fn release_all_lets_go_of_every_known_key() {
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock.clone());
        ledger.press(VK_LEFT_TAP);
        ledger.release_all();
        assert_eq!(mock.ups_of(VK_LEFT_TAP), 1);
        assert!(ledger.held().is_empty());
    }

    #[test]
    fn the_normal_stop_releases_every_key() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock.clone());
        ledger.press(VK_LEFT_TAP);
        ledger.press(VK_RIGHT_TAP);
        // The normal stop of the worker.
        ledger.release_all();
        assert!(mock.ups_of(VK_LEFT_TAP) >= 1, "Z must come up");
        assert!(mock.ups_of(VK_RIGHT_TAP) >= 1, "/ must come up");
    }

    #[test]
    fn the_error_stop_releases_every_key() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock.clone());
        ledger.press(VK_LEFT_TAP);
        ledger.press(VK_RIGHT_TAP);
        // The error stop of the worker: the capture session could not be
        // opened at all.
        crate::engine::worker::on_capture_failure(&ledger, &crate::error::CaptureError::NoOutput);
        assert!(mock.ups_of(VK_LEFT_TAP) >= 1, "Z must come up");
        assert!(mock.ups_of(VK_RIGHT_TAP) >= 1, "/ must come up");
    }

    #[test]
    fn the_dxgi_interruption_releases_every_key() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock.clone());
        ledger.press(VK_LEFT_TAP);
        ledger.press(VK_RIGHT_TAP);
        // The DXGI interruption of the worker: the session died while the
        // automation was running.
        crate::engine::worker::on_dxgi_interruption(
            &ledger,
            &crate::error::CaptureError::AccessLost,
        );
        assert!(mock.ups_of(VK_LEFT_TAP) >= 1, "Z must come up");
        assert!(mock.ups_of(VK_RIGHT_TAP) >= 1, "/ must come up");
    }

    #[test]
    fn the_panic_releases_every_key() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock.clone());
        // The crash line of the hook goes into a scratch directory, not
        // into the log of the user.
        let dir = std::env::temp_dir().join(format!("bd2-panic-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var(crate::diagnostics::log::LOG_DIR_ENV, &dir);
        install_panic_hook(ledger.clone());
        ledger.press(VK_LEFT_TAP);
        ledger.press(VK_RIGHT_TAP);
        let result = std::panic::catch_unwind(|| {
            panic!("the worker crashed");
        });
        assert!(result.is_err(), "the panic must be caught by the test");
        assert!(mock.ups_of(VK_LEFT_TAP) >= 1, "Z must come up");
        assert!(mock.ups_of(VK_RIGHT_TAP) >= 1, "/ must come up");
        std::env::remove_var(crate::diagnostics::log::LOG_DIR_ENV);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_guard_releases_the_keys_when_it_is_dropped() {
        let mock = Arc::new(Mock::default());
        let ledger = ledger_with(mock.clone());
        ledger.press(VK_LEFT_TAP);
        {
            let _guard = ReleaseGuard::new(ledger.clone());
            assert_eq!(ledger.held(), vec![VK_LEFT_TAP]);
        }
        assert!(mock.ups_of(VK_LEFT_TAP) >= 1, "Z must come up");
    }

    fn human_ledger(mock: Arc<Mock>, human: Arc<HumanKeys>) -> Arc<KeyLedger> {
        Arc::new(KeyLedger::with_human(
            mock,
            &[VK_LEFT_TAP, VK_RIGHT_TAP, VK_LEFT_ALT, VK_RIGHT_ALT],
            Some(human),
        ))
    }

    #[test]
    fn release_withholds_the_up_while_the_player_holds_the_key() {
        let mock = Arc::new(Mock::default());
        let human = Arc::new(HumanKeys::new(true));
        let ledger = human_ledger(mock.clone(), human.clone());
        human.record(VK_LEFT_TAP, true);
        ledger.press(VK_LEFT_TAP);

        assert!(ledger.release(VK_LEFT_TAP), "withheld up is not a failure");
        assert_eq!(
            mock.ups_of(VK_LEFT_TAP),
            0,
            "no injected up may cut the player"
        );
        assert!(ledger.held().is_empty(), "the tool claim is still dropped");
        assert_eq!(human.suppressed_count(), 1);
    }

    #[test]
    fn release_still_sends_the_up_of_a_key_the_player_does_not_hold() {
        let mock = Arc::new(Mock::default());
        let human = Arc::new(HumanKeys::new(true));
        let ledger = human_ledger(mock.clone(), human.clone());
        // The player holds Z, but the tool releases "/".
        human.record(VK_LEFT_TAP, true);
        ledger.press(VK_RIGHT_TAP);

        ledger.release(VK_RIGHT_TAP);
        assert_eq!(mock.ups_of(VK_RIGHT_TAP), 1);
        assert_eq!(mock.ups_of(VK_LEFT_TAP), 0);
    }

    #[test]
    fn release_all_skips_only_the_player_held_keys() {
        let mock = Arc::new(Mock::default());
        let human = Arc::new(HumanKeys::new(true));
        let ledger = human_ledger(mock.clone(), human.clone());
        human.record(VK_LEFT_TAP, true);
        ledger.press(VK_LEFT_TAP);
        ledger.press(VK_RIGHT_TAP);

        ledger.release_all();
        assert_eq!(mock.ups_of(VK_LEFT_TAP), 0, "the player's Z survives");
        assert!(mock.ups_of(VK_RIGHT_TAP) >= 1, "the tool's / is released");
        assert!(ledger.held().is_empty());
    }

    #[test]
    fn a_disabled_human_layer_restores_the_legacy_release() {
        let mock = Arc::new(Mock::default());
        let human = Arc::new(HumanKeys::new(false));
        let ledger = human_ledger(mock.clone(), human.clone());
        human.record(VK_LEFT_TAP, true);
        ledger.press(VK_LEFT_TAP);

        ledger.release(VK_LEFT_TAP);
        assert_eq!(
            mock.ups_of(VK_LEFT_TAP),
            1,
            "arbitration off: the up goes out"
        );
        assert_eq!(human.suppressed_count(), 0);
    }

    #[test]
    fn note_physical_up_clears_a_stale_tool_claim() {
        let mock = Arc::new(Mock::default());
        let human = Arc::new(HumanKeys::new(true));
        let ledger = human_ledger(mock, human);
        ledger.press(VK_LEFT_TAP);
        assert_eq!(ledger.held(), vec![VK_LEFT_TAP]);

        ledger.note_physical_up(VK_LEFT_TAP);
        assert!(ledger.held().is_empty());
    }

    #[test]
    fn release_forced_sends_the_up_even_while_the_player_holds() {
        let mock = Arc::new(Mock::default());
        let human = Arc::new(HumanKeys::new(true));
        let ledger = human_ledger(mock.clone(), human.clone());
        human.record(VK_LEFT_TAP, true);

        assert!(ledger.release_forced(VK_LEFT_TAP));
        assert_eq!(
            mock.ups_of(VK_LEFT_TAP),
            1,
            "the pulse needs a real up edge"
        );
        assert_eq!(
            human.suppressed_count(),
            0,
            "forced releases are not counted"
        );
    }
}
