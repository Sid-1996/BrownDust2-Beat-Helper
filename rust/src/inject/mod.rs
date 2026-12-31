//! The inject layer: keys in, events out.

pub mod ledger;
pub mod sendinput;

use crate::core::profile::CANONICAL_KEYS;

/// Sends key events to the game.
pub trait InputInjector {
    /// Press a virtual key. False when Windows refused the event.
    fn key_down(&mut self, vk: u16) -> bool;
    /// Release a virtual key. False when Windows refused the event.
    fn key_up(&mut self, vk: u16) -> bool;

    /// Press and release a virtual key as one injection (AHK's tap).
    fn tap(&mut self, vk: u16) -> bool {
        let down = self.key_down(vk);
        let up = self.key_up(vk);
        down && up
    }

    /// Release every key this tool may hold.
    ///
    /// Every key is released, not only the ones that are down: the old code
    /// did the same, and a key-up for a key that is not down is harmless.
    fn release_all(&mut self) {
        for vk in CANONICAL_KEYS {
            self.key_up(vk);
        }
    }
}
