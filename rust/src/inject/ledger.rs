//! Which keys this tool currently holds down.

use crate::inject::InputInjector;

/// The bookkeeping of the keys this tool pressed.
///
/// Phase 1 records what is down and offers the one release path that Phase
/// 2 builds on (panic hook, every exit). The full RAII guard is Phase 2.
#[derive(Debug, Default)]
pub struct KeyLedger {
    /// The keys this tool may press.
    known: Vec<u16>,
    /// The keys that are currently down.
    down: Vec<u16>,
}

impl KeyLedger {
    /// A ledger for the keys this tool may press.
    pub fn new(known: [u16; 4]) -> KeyLedger {
        KeyLedger {
            known: known.to_vec(),
            down: Vec::new(),
        }
    }

    /// Remember that a key was pressed.
    pub fn press(&mut self, vk: u16) {
        if !self.down.contains(&vk) {
            self.down.push(vk);
        }
    }

    /// Forget a key that was released.
    pub fn release(&mut self, vk: u16) {
        self.down.retain(|k| *k != vk);
    }

    /// The keys that are currently down.
    ///
    /// The diagnostics panel reads this in Phase 2.
    #[allow(dead_code)]
    pub fn held(&self) -> &[u16] {
        &self.down
    }

    /// Release every key this tool may hold.
    pub fn release_all(&mut self, injector: &mut dyn InputInjector) {
        for vk in self.known.clone() {
            injector.key_up(vk);
        }
        self.down.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        events: Vec<(u16, bool)>,
    }

    impl InputInjector for Fake {
        fn key_down(&mut self, vk: u16) -> bool {
            self.events.push((vk, false));
            true
        }
        fn key_up(&mut self, vk: u16) -> bool {
            self.events.push((vk, true));
            true
        }
    }

    #[test]
    fn the_ledger_remembers_what_is_down() {
        let mut ledger = KeyLedger::new([1, 2, 3, 4]);
        ledger.press(2);
        assert_eq!(ledger.held(), &[2]);
        ledger.press(2);
        assert_eq!(ledger.held(), &[2], "pressing twice must not duplicate");
        ledger.release(2);
        assert!(ledger.held().is_empty());
    }

    #[test]
    fn release_all_lets_go_of_every_known_key() {
        let mut ledger = KeyLedger::new([1, 2, 3, 4]);
        ledger.press(3);
        let mut fake = Fake::default();
        ledger.release_all(&mut fake);
        assert_eq!(
            fake.events,
            vec![(1, true), (2, true), (3, true), (4, true)]
        );
        assert!(ledger.held().is_empty());
    }
}
