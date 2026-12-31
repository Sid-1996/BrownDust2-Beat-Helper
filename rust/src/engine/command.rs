//! The commands the worker takes.
//!
//! The worker is not called: it is told. The interface and the platform
//! thread send a command and wait for the events that come back, so the
//! state of the worker stays private to the worker.

use crate::core::profile::RuntimeProfile;
use std::sync::Arc;

/// What the worker is told to do.
#[derive(Clone, Debug)]
pub enum Command {
    /// Start the automation. A second start while it runs does nothing:
    /// there is only ever one worker.
    Start,
    /// Stop the automation and let go of every key.
    Stop,
    /// The settings changed: the worker works with the new profile.
    UpdateProfile(Arc<RuntimeProfile>),
    /// The tool is leaving: the worker ends and releases every key.
    Quit,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_can_be_sent() {
        let profile = Arc::new(RuntimeProfile::default());
        let commands = [
            Command::Start,
            Command::Stop,
            Command::UpdateProfile(profile),
            Command::Quit,
        ];
        assert_eq!(commands.len(), 4);
    }
}
