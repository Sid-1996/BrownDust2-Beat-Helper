//! The inject layer: keys in, events out.
//!
//! The layer has exactly one way to press and one way to release a key:
//! the `KeyLedger`. Everything else in the tool asks the ledger, so the
//! bookkeeping of "which key is down" lives in one place only.

pub mod human;
pub mod ledger;
pub mod sendinput;

/// Sends key events to the game.
///
/// The methods take `&self`: the ledger shares one injector between the
/// worker thread, the interface thread and the panic hook, so the injector
/// has to be usable from all of them at the same time.
pub trait InputInjector: Send + Sync {
    /// Press a virtual key. False when Windows refused the event.
    fn key_down(&self, vk: u16) -> bool;
    /// Release a virtual key. False when Windows refused the event.
    fn key_up(&self, vk: u16) -> bool;
}
