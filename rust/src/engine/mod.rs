//! The engine layer: the resident worker and the way into it.
//!
//! The engine is the only part of the tool that talks to the screen and
//! to the keyboard. The interface and the platform thread never touch it
//! directly: they send a command and read the events that come back.

pub mod cancel;
pub mod command;
pub mod events;
pub mod snapshot;
pub mod worker;

use crate::core::profile::RuntimeProfile;
use cancel::Cancellation;
use command::Command;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The worker of the tool.
///
/// The commands go in, the events come out. Nothing else reaches the
/// worker: the interface and the platform thread never touch the screen
/// or the keyboard.
pub struct Engine {
    /// The way to the worker.
    commands: Sender<Command>,
    /// The stop of the worker: it wakes the worker up at once.
    cancel: Arc<Cancellation>,
    /// The thread of the worker, joined when the tool leaves.
    join: Mutex<Option<JoinHandle<()>>>,
    /// Whether the automation is asked to run. The switch of the user is
    /// atomic, so two quick presses cannot start it twice.
    requested: std::sync::atomic::AtomicBool,
}

impl Engine {
    /// Start the worker thread. It lives until the tool leaves.
    pub fn start(ctx: worker::WorkerContext) -> std::io::Result<Arc<Engine>> {
        Engine::start_with(ctx, Box::new(worker::EnvSourceOpener))
    }

    /// Start the worker thread with a given opener.
    ///
    /// The tests use their own opener, so they can drive the worker
    /// without a game and without DXGI.
    pub(crate) fn start_with(
        ctx: worker::WorkerContext,
        opener: Box<dyn worker::SourceOpener>,
    ) -> std::io::Result<Arc<Engine>> {
        let (commands, rx) = mpsc::channel();
        let cancel = Arc::new(Cancellation::new());
        let thread_cancel = cancel.clone();
        let handle = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || worker::run(ctx, rx, thread_cancel, opener))?;
        Ok(Arc::new(Engine {
            commands,
            cancel,
            join: Mutex::new(Some(handle)),
            requested: std::sync::atomic::AtomicBool::new(false),
        }))
    }

    /// Send a command to the worker.
    pub fn send(&self, command: Command) {
        // A closed channel means the worker is gone: there is nothing to
        // do about it.
        let _ = self.commands.send(command);
    }

    /// Switch the automation on or off.
    ///
    /// The switch is atomic: two quick presses cannot start the
    /// automation twice, the second one stops it again.
    pub fn toggle(&self) {
        match self.requested.compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        ) {
            Ok(_) => self.send(Command::Start),
            Err(_) => {
                self.requested
                    .store(false, std::sync::atomic::Ordering::Release);
                self.stop();
            }
        }
    }

    /// Switch the automation off. The keys are let go at once.
    pub fn stop(&self) {
        self.requested
            .store(false, std::sync::atomic::Ordering::Release);
        // The stop wakes the worker up even if it waits for a frame or
        // is in the middle of a rapid sequence.
        self.cancel.cancel();
        self.send(Command::Stop);
    }

    /// The settings changed: the worker works with the new profile.
    pub fn update_profile(&self, profile: Arc<RuntimeProfile>) {
        self.send(Command::UpdateProfile(profile));
    }

    /// Let the worker end and wait for it: no thread is left behind.
    pub fn shutdown(&self) {
        self.cancel.cancel();
        self.send(Command::Quit);
        let handle = lock(&self.join).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
