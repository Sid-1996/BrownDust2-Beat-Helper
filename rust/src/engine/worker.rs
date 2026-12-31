//! The worker thread: capture -> detect -> decide -> inject.
//!
//! The worker is resident: it lives in the background from the start of
//! the tool until the tool leaves, and the automation is switched on and
//! off with commands. Nothing is spawned per toggle, so there is never a
//! second worker and no race between two of them.
//!
//! Every ending of the worker goes through the key ledger: the normal
//! stop, the error stop, the DXGI interruption and the panic (the panic
//! hook plus the RAII guard). The ledger is the only place that knows
//! which keys are down.

use crate::capture::dxgi::DxgiSource;
use crate::capture::error::CaptureError;
use crate::capture::fixture::{FixtureSource, Recorder};
use crate::capture::FrameSource;
use crate::core::decision::{Decision, Event};
use crate::core::detect::detect;
use crate::core::profile::{Collaboration, PixelRegions, RuntimeProfile, TapCollisionPolicy};
use crate::core::types::{Action, Frame};
use crate::diagnostics::Diagnostics;
use crate::engine::cancel::Cancellation;
use crate::engine::command::Command;
use crate::engine::events::Event as EngineEvent;
use crate::error::{AppError, InjectError};
use crate::inject::ledger::{KeyLedger, ReleaseGuard};
use crate::lang::LangStore;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How many consecutive rejected key injections are needed before the user
/// is warned. UIPI blocks every event of an elevated game, so a couple of
/// failures is enough to be sure the input is not reaching the game.
const INJECT_FAIL_THRESHOLD: u32 = 3;

/// How long the worker waits before it opens the capture session again,
/// after a failure.
const RETRY_MS: u64 = 300;

/// The longest the capture layer may wait in one piece.
///
/// The wait is cut into pieces of this size, so a stop is noticed within
/// one piece — even while the capture layer waits for a frame.
const CANCEL_SLICE_MS: u64 = 16;

/// The environment variable that makes the worker replay a recorded
/// fixture instead of capturing the desktop.
pub const REPLAY_ENV: &str = "BD2_REPLAY_FIXTURE";

/// Where the frames come from.
pub enum Source {
    /// The live desktop.
    Live(DxgiSource),
    /// A recorded fixture: a debugging aid that needs neither a game nor
    /// DXGI.
    Replay(FixtureSource),
    /// A double the tests drive the worker with.
    #[cfg(test)]
    Double(Box<dyn FrameSource>),
}

impl Source {
    /// The settings the frames belong to. A recording knows its own
    /// settings; the live desktop uses the ones of the user.
    fn effective_profile(&self, live: &RuntimeProfile) -> RuntimeProfile {
        match self {
            Source::Live(_) => *live,
            Source::Replay(s) => *s.profile(),
            #[cfg(test)]
            Source::Double(_) => *live,
        }
    }
}

impl FrameSource for Source {
    fn grab(
        &mut self,
        regions: &PixelRegions,
        timeout_ms: u32,
    ) -> Result<Option<&Frame>, CaptureError> {
        match self {
            Source::Live(s) => s.grab(regions, timeout_ms),
            Source::Replay(s) => s.grab(regions, timeout_ms),
            #[cfg(test)]
            Source::Double(s) => s.grab(regions, timeout_ms),
        }
    }
}

/// Opens the capture session of the worker.
///
/// The session is opened once and kept: switching the automation on and
/// off does not rebuild it. The tests use their own opener.
pub trait SourceOpener: Send + 'static {
    /// Open a capture session.
    fn open(&mut self) -> Result<Source, CaptureError>;
}

/// The opener of the live desktop — or of a recording, when the
/// environment names one.
pub struct EnvSourceOpener;

impl SourceOpener for EnvSourceOpener {
    fn open(&mut self) -> Result<Source, CaptureError> {
        if let Some(path) = std::env::var_os(REPLAY_ENV) {
            return Ok(Source::Replay(FixtureSource::open(std::path::Path::new(
                &path,
            ))?));
        }
        DxgiSource::start().map(Source::Live)
    }
}

/// What the worker needs to do its work.
pub struct WorkerContext {
    /// The one way to the keyboard.
    pub ledger: Arc<KeyLedger>,
    /// The event stream: the only way out of the worker.
    pub diag: Arc<Diagnostics>,
    /// The language pack, for the messages of the failures.
    pub lang: Arc<LangStore>,
    /// The profile the worker starts with.
    pub profile: Arc<RuntimeProfile>,
}

/// Run the worker until it is told to leave.
///
/// The worker waits for commands while nothing runs and does the work
/// while the automation runs. A stop is noticed between two frames at the
/// latest.
pub fn run(
    ctx: WorkerContext,
    rx: Receiver<Command>,
    cancel: Arc<Cancellation>,
    opener: Box<dyn SourceOpener>,
) {
    // The guard lets go of the keys when the worker ends — because the user
    // stopped it, because of an error, or because a panic unwound the
    // stack.
    let _guard = ReleaseGuard::new(ctx.ledger.clone());
    let mut worker = Worker::new(ctx, cancel.clone(), opener);
    loop {
        // 1. The commands that are already there.
        while let Ok(command) = rx.try_recv() {
            if worker.handle_command(command) {
                return;
            }
        }
        if !worker.running {
            // 2. Nothing to do: wait for the next command.
            let command = match rx.recv() {
                Ok(command) => command,
                // The tool is leaving and nobody sends a command any more.
                Err(_) => return,
            };
            if worker.handle_command(command) {
                return;
            }
            continue;
        }
        // 3. The automation runs.
        if cancel.is_cancelled() {
            worker.stop();
            continue;
        }
        worker.step();
    }
}

/// The state of the worker.
struct Worker {
    /// What the worker needs to do its work.
    ctx: WorkerContext,
    /// The stop of the worker.
    cancel: Arc<Cancellation>,
    /// The profile the worker works with.
    profile: Arc<RuntimeProfile>,
    /// The state machine of the decision layer.
    decision: Decision,
    /// The capture session. It is opened once and kept.
    source: Option<Source>,
    /// The one that carries out the actions.
    executor: Option<Executor>,
    /// Whether the automation runs.
    running: bool,
    /// Whether the last interruption was already reported.
    interrupted: bool,
    /// The opener of the capture session.
    opener: Box<dyn SourceOpener>,
    /// The recorder of the frames (a debugging aid).
    recorder: Recorder,
    /// When the session began: the green grace period is measured
    /// against it.
    started: Instant,
}

impl Worker {
    fn new(ctx: WorkerContext, cancel: Arc<Cancellation>, opener: Box<dyn SourceOpener>) -> Worker {
        let profile = ctx.profile.clone();
        Worker {
            ctx,
            cancel,
            profile,
            decision: Decision::new(),
            source: None,
            executor: None,
            running: false,
            interrupted: false,
            opener,
            recorder: Recorder::from_env(),
            started: Instant::now(),
        }
    }

    /// Handle one command. Returns true when the worker has to end.
    fn handle_command(&mut self, command: Command) -> bool {
        match command {
            Command::Start => {
                // A second start while the automation runs does nothing:
                // there is only ever one worker.
                if !self.running {
                    self.start();
                }
            }
            Command::Stop => {
                self.cancel.cancel();
                self.stop();
            }
            Command::UpdateProfile(profile) => self.profile = profile,
            Command::Quit => {
                self.cancel.cancel();
                self.stop();
                return true;
            }
        }
        false
    }

    /// Start the automation.
    fn start(&mut self) {
        self.running = true;
        // The stop of the last run must not stop this one.
        self.cancel.reset();
        // A fresh session: the state machine starts from the beginning.
        self.decision = Decision::new();
        self.started = Instant::now();
        // A key of an earlier run may still be down: never inherit it.
        self.ctx.ledger.release_all();
        self.ctx.diag.publish(EngineEvent::status(true));
    }

    /// Stop the automation and let go of every key.
    fn stop(&mut self) {
        if !self.running {
            return;
        }
        self.running = false;
        // The normal stop: the guard would do it as well, but the keys are
        // released right here, without waiting for the guard.
        self.ctx.ledger.release_all();
        self.ctx.diag.publish(EngineEvent::status(false));
    }

    /// One step of the automation: a frame, a decision, the actions.
    fn step(&mut self) {
        // The capture session is opened once and kept, so switching the
        // automation on and off does not rebuild it.
        if self.source.is_none() {
            match self.opener.open() {
                Ok(source) => {
                    // A fresh session is up: a later interruption is
                    // reported again.
                    self.interrupted = false;
                    self.ctx
                        .diag
                        .publish(EngineEvent::log("the capture session was opened"));
                    self.executor = Some(Executor::new(
                        self.ctx.ledger.clone(),
                        self.cancel.clone(),
                        self.ctx.diag.clone(),
                        self.ctx.lang.clone(),
                    ));
                    self.recorder = Recorder::from_env();
                    self.source = Some(source);
                }
                Err(e) => {
                    // The error stop: the capture session could not be opened.
                    on_capture_failure(&self.ctx.ledger, &e);
                    self.report_interrupted(&e);
                    // Wait before the next try — a stop cuts the wait
                    // short, so the tool leaves at once.
                    self.cancel.wait_timeout(Duration::from_millis(RETRY_MS));
                    return;
                }
            }
        }
        // A recording knows its own settings: the frames of a fixture
        // belong to the profile it was made with.
        let profile = self
            .source
            .as_ref()
            .map(|source| source.effective_profile(&self.profile))
            .unwrap_or(*self.profile);
        let needs_frame = self.decision.needs_frame();
        let timeout_ms = self.decision.frame_timeout_ms(&profile);
        let cancel = self.cancel.clone();
        let event = if needs_frame {
            let mut source = self.source.take().expect("the session is there");
            // The frame is analysed right here, so the borrow of the
            // capture session never outlives this block.
            let outcome = with_frame(
                &mut source,
                &profile.regions,
                timeout_ms,
                &cancel,
                |frame| {
                    self.recorder.record(&profile, frame);
                    self.ctx.diag.note_capture_ok();
                    detect(frame, &profile)
                },
            );
            let event = match outcome {
                Ok(Some(observations)) => Event::Frame(observations),
                // Nothing changed on screen: the last frame stands.
                Ok(None) => Event::Timeout,
                Err(e) => {
                    // The duplication session died (display change,
                    // fullscreen switch). Release every held key right now
                    // instead of waiting for the retry delay, so a green
                    // hold cannot get stuck.
                    on_dxgi_interruption(&self.ctx.ledger, &e);
                    self.report_interrupted(&e);
                    // The session is dead: the next step opens a new one.
                    self.cancel.wait_timeout(Duration::from_millis(RETRY_MS));
                    return;
                }
            };
            self.source = Some(source);
            event
        } else {
            Event::Continue
        };
        let actions =
            self.decision
                .step(event, &profile, self.started.elapsed().as_micros() as u64);
        if let Some(executor) = self.executor.as_mut() {
            executor.execute(&actions, profile.collaboration);
        }
    }

    /// Tell the user that the screen capture was interrupted. Reported once
    /// per interruption so a failing session cannot spam the status line.
    fn report_interrupted(&mut self, e: &CaptureError) {
        if self.interrupted {
            return;
        }
        self.interrupted = true;
        self.ctx.diag.note_capture_error(e.to_string());
        self.ctx
            .diag
            .publish(EngineEvent::capture_lost(e.to_string()));
        let error = AppError::Capture(e.clone());
        self.report_error(&error);
    }

    /// Show a failure: the message goes to the status line, the message and
    /// the advice go into the diagnostics.
    fn report_error(&self, error: &AppError) {
        let (message, action) = {
            let lg = self.ctx.lang.get();
            error.texts(&lg)
        };
        self.ctx
            .diag
            .note_error(message.clone(), Some(action.clone()));
        self.ctx
            .diag
            .publish(EngineEvent::error(message, action, error.code()));
    }
}

/// Wait for a frame, but never longer than one piece.
///
/// The capture layer waits for a change on screen, which can take the
/// whole frame timeout (100 ms). The wait is cut into pieces, so a stop
/// is noticed within one piece — even while the capture layer waits.
///
/// The frame is handed to `use_frame` as soon as it arrives: the borrow
/// of the capture session never outlives the call, so the session can be
/// borrowed again in the next round.
fn with_frame<R>(
    source: &mut Source,
    regions: &PixelRegions,
    timeout_ms: u32,
    cancel: &Cancellation,
    use_frame: impl FnOnce(&Frame) -> R,
) -> Result<Option<R>, CaptureError> {
    if timeout_ms == 0 {
        // The rapid sequence polls without waiting.
        return match source.grab(regions, 0)? {
            Some(frame) => Ok(Some(use_frame(frame))),
            None => Ok(None),
        };
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
    loop {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            // Nothing changed on screen within the time the capture layer
            // may wait: the last frame stands.
            return Ok(None);
        }
        let slice = remaining.as_millis().min(CANCEL_SLICE_MS as u128) as u32;
        match source.grab(regions, slice)? {
            Some(frame) => return Ok(Some(use_frame(frame))),
            // Nothing yet: wait for the next piece.
            None => continue,
        }
    }
}

/// The error stop of the worker: the capture session could not be opened.
///
/// The keys are released through the ledger — the one release path.
pub fn on_capture_failure(ledger: &KeyLedger, _error: &CaptureError) -> usize {
    ledger.release_all()
}

/// The DXGI interruption of the worker: the session died while running.
///
/// The keys are released through the ledger — the one release path.
pub fn on_dxgi_interruption(ledger: &KeyLedger, _error: &CaptureError) -> usize {
    ledger.release_all()
}

/// Carries out the actions the decision layer produced.
pub struct Executor {
    /// The only way to the keyboard.
    ledger: Arc<KeyLedger>,
    /// The stop of the worker: a batch is left as soon as it is asked for.
    cancel: Arc<Cancellation>,
    /// The event stream: the only way out.
    diag: Arc<Diagnostics>,
    /// The language pack, for the messages of the failures.
    lang: Arc<LangStore>,
    /// Consecutive key injections Windows refused to send.
    inject_failures: u32,
    /// Set once the user has been warned about blocked input.
    input_blocked: bool,
    /// Whether every injection of the current hit candidate succeeded.
    hit_ok: bool,
    /// The key that was touched last, for the diagnostics.
    last_key: Option<u16>,
}

impl Executor {
    /// An executor for the given ledger.
    pub fn new(
        ledger: Arc<KeyLedger>,
        cancel: Arc<Cancellation>,
        diag: Arc<Diagnostics>,
        lang: Arc<LangStore>,
    ) -> Executor {
        Executor {
            ledger,
            cancel,
            diag,
            lang,
            inject_failures: 0,
            input_blocked: false,
            hit_ok: true,
            last_key: None,
        }
    }

    /// Perform the actions in order.
    ///
    /// `collaboration` is the policy of the current profile: it only
    /// changes how a `Tap` behaves when the player physically holds the
    /// same key. Every other action goes through the ledger unchanged.
    pub fn execute(&mut self, actions: &[Action], collaboration: Collaboration) {
        for action in actions {
            // A stop is noticed between two actions, so a rapid sequence
            // does not run to the end after the user switched the
            // automation off.
            if self.cancel.is_cancelled() {
                // Automation was switched off: let go of every key and
                // skip the rest of this batch.
                self.ledger.release_all();
                return;
            }
            match *action {
                Action::KeyDown(vk) => {
                    self.last_key = Some(vk);
                    let ok = self.ledger.press(vk);
                    self.record(ok);
                }
                Action::KeyUp(vk) => {
                    self.last_key = Some(vk);
                    let ok = self.ledger.release(vk);
                    self.record(ok);
                }
                Action::Tap(vk) => {
                    self.last_key = Some(vk);
                    let ok = self.perform_tap(vk, collaboration);
                    self.record(ok);
                }
                Action::Sleep(ms) => {
                    // The sleep keeps its precision and is cut short by a
                    // stop.
                    self.cancel.sleep(Duration::from_millis(ms));
                }
                Action::CheckRunning => {
                    if self.cancel.is_cancelled() {
                        self.ledger.release_all();
                        return;
                    }
                }
                Action::HitGuard => self.hit_ok = true,
                Action::Hit => {
                    if self.hit_ok {
                        self.count_hit();
                    }
                    self.hit_ok = true;
                }
            }
        }
    }

    /// Perform a blue tap, arbitrating with the player's physical hold.
    ///
    /// When the player is not holding the key (the normal full-auto case),
    /// this is the legacy down+up with an identical event sequence. Only a
    /// tap that collides with a physical hold uses the hand-off policy:
    ///
    /// * `WaitPulse` waits briefly for the physical release, then taps
    ///   cleanly; if the hold outlasts the wait it pulses up/down so the
    ///   game receives a fresh press edge;
    /// * `DownOnly` sends one extra down and withholds the up, never
    ///   cutting the player's hold;
    /// * `Legacy` always sends the ordinary tap.
    fn perform_tap(&mut self, vk: u16, collaboration: Collaboration) -> bool {
        // `player_down` already honours the ledger's runtime switch.
        let colliding = collaboration.enabled && self.ledger.player_down(vk);
        if !colliding {
            // The player is not holding the key (or collaboration is off):
            // the ordinary tap has the exact legacy event sequence.
            return self.ledger.tap(vk);
        }
        self.ledger.note_tap_collision();
        match collaboration.tap_policy {
            TapCollisionPolicy::Legacy => {
                // The pre-collaboration behaviour: the tap owns the key, so
                // its up is forced through even while the player holds it.
                let down = self.ledger.press(vk);
                let up = self.ledger.release_forced(vk);
                down && up
            }
            TapCollisionPolicy::DownOnly => {
                // The release is withheld by the ledger because the player
                // still holds the key: net event is one injected down.
                let down = self.ledger.press(vk);
                let up = self.ledger.release(vk);
                down && up
            }
            TapCollisionPolicy::WaitPulse => {
                let wait_ms = collaboration.handoff_wait_ms;
                let deadline = Instant::now() + Duration::from_millis(wait_ms);
                // Poll in short slices so a stop cuts the wait at once.
                while self.ledger.player_down(vk) && Instant::now() < deadline {
                    if self.cancel.is_cancelled() {
                        // A stop, not a failed injection: report success so
                        // the failure counter / admin prompt are not tripped.
                        return true;
                    }
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    self.cancel.sleep(remaining.min(Duration::from_millis(2)));
                }
                if !self.ledger.player_down(vk) {
                    // Clean hand-off: the player released within the wait,
                    // so an ordinary tap lands on the fresh key state.
                    return self.ledger.tap(vk);
                }
                // The player still holds at the deadline. Force an up edge
                // (the pulse reset), then a down edge the game can hit. The
                // matching release is suppressed by the arbitration, so the
                // net injected sequence is up, down; the player's physical
                // release ends the key afterwards.
                let up = self.ledger.release_forced(vk);
                let down = self.ledger.press(vk);
                let release = self.ledger.release(vk);
                up && down && release
            }
        }
    }

    /// Record the result of one key injection. Repeated failures mean the
    /// input is blocked (an elevated game rejects synthetic input through
    /// UIPI), which is reported to the user once.
    fn record(&mut self, ok: bool) -> bool {
        if ok {
            self.inject_failures = 0;
            self.input_blocked = false;
            return true;
        }
        self.inject_failures += 1;
        self.hit_ok = false;
        self.diag.note_inject_failure();
        if self.inject_failures >= INJECT_FAIL_THRESHOLD && !self.input_blocked {
            self.input_blocked = true;
            let key = self
                .last_key
                .map(|vk| format!("0x{vk:02X}"))
                .unwrap_or_default();
            self.diag.publish(EngineEvent::inject_failed(key));
            // The typed error carries the advice: an elevated game needs
            // the tool to run as administrator. The interface offers the
            // restart with administrator rights (the user has to press
            // the button; the tool never elevates itself).
            self.diag.publish(EngineEvent::needs_admin());
            let error = AppError::Inject(InjectError::Blocked);
            self.report_error(&error);
        }
        false
    }

    /// Count a hit and tell the world about it.
    fn count_hit(&mut self) {
        self.diag.note_hit();
        let detail = self
            .last_key
            .map(|vk| format!("0x{vk:02X}"))
            .unwrap_or_default();
        self.diag.publish(EngineEvent::hit(detail));
    }

    /// Show a failure.
    fn report_error(&self, error: &AppError) {
        let (message, action) = {
            let lg = self.lang.get();
            error.texts(&lg)
        };
        self.diag.note_error(message.clone(), Some(action.clone()));
        self.diag
            .publish(EngineEvent::error(message, action, error.code()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::profile::{CANONICAL_KEYS, VK_LEFT_TAP, VK_RIGHT_TAP};
    use crate::core::types::Frame;
    use crate::engine::Engine;
    use crate::inject::human::HumanKeys;
    use crate::inject::InputInjector;
    use std::sync::mpsc;
    use std::sync::Mutex;

    /// An injector that remembers every event.
    #[derive(Debug, Default)]
    struct Mock {
        events: Mutex<Vec<(u16, bool)>>,
    }

    impl Mock {
        /// How many key downs of that key the mock has seen.
        fn downs_of(&self, vk: u16) -> usize {
            self.events
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|(k, down)| *k == vk && !*down)
                .count()
        }

        /// Every injected event in order: `(vk, is_up)`.
        fn events(&self) -> Vec<(u16, bool)> {
            self.events
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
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

    /// A capture session that shows a static screen.
    struct StaticSource {
        /// How long a grab blocks at the most.
        block_ms: u64,
    }

    impl FrameSource for StaticSource {
        fn grab(
            &mut self,
            _regions: &PixelRegions,
            timeout_ms: u32,
        ) -> Result<Option<&Frame>, CaptureError> {
            // The double respects the timeout it is given, like the real
            // capture layer does.
            std::thread::sleep(Duration::from_millis(
                timeout_ms.min(self.block_ms as u32) as u64
            ));
            Ok(None)
        }
    }

    /// The opener of the static screen.
    struct StaticOpener {
        block_ms: u64,
    }

    impl SourceOpener for StaticOpener {
        fn open(&mut self) -> Result<Source, CaptureError> {
            Ok(Source::Double(Box::new(StaticSource {
                block_ms: self.block_ms,
            })))
        }
    }

    /// Wait for the status of the session.
    ///
    /// The worker answers with a status event; the notes in between (the
    /// capture session was opened) are of no interest here.
    fn wait_for_status(events: &mpsc::Receiver<EngineEvent>, running: bool) -> EngineEvent {
        loop {
            let event = events
                .recv_timeout(Duration::from_secs(5))
                .expect("the worker must answer");
            if let EngineEvent::Status { running: state, .. } = event {
                if state == running {
                    return event;
                }
            }
        }
    }

    /// Wait for a status event, but not longer than `timeout`.
    ///
    /// `None` means no status arrived in time. The notes in between (the
    /// capture session was opened) do not count.
    fn status_within(
        events: &mpsc::Receiver<EngineEvent>,
        timeout: Duration,
    ) -> Option<EngineEvent> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            let Ok(event) = events.recv_timeout(left) else {
                return None;
            };
            if matches!(event, EngineEvent::Status { .. }) {
                return Some(event);
            }
        }
    }

    fn lang_store() -> Arc<LangStore> {
        LangStore::new(
            crate::lang::Lang::load(std::path::Path::new("does-not-exist"), "en-US"),
            std::path::PathBuf::from("does-not-exist"),
        )
    }

    fn context(ledger: Arc<KeyLedger>, diag: Arc<Diagnostics>) -> WorkerContext {
        WorkerContext {
            ledger,
            diag,
            lang: lang_store(),
            profile: Arc::new(RuntimeProfile::default()),
        }
    }

    #[test]
    fn a_second_start_does_not_start_a_second_session() {
        let diag = Arc::new(Diagnostics::new());
        let events = diag.subscribe();
        let ledger = Arc::new(KeyLedger::new(Arc::new(Mock::default()), &CANONICAL_KEYS));
        let engine = Engine::start_with(
            context(ledger, diag.clone()),
            Box::new(StaticOpener { block_ms: 5 }),
        )
        .expect("the worker must start");

        engine.send(Command::Start);
        let first = wait_for_status(&events, true);
        assert!(
            matches!(first, EngineEvent::Status { running: true, .. }),
            "the worker must start: {first:?}"
        );

        // A second start while it runs must not start a second worker.
        engine.send(Command::Start);
        assert!(
            status_within(&events, Duration::from_millis(300)).is_none(),
            "there must be no second session"
        );

        engine.shutdown();
    }

    #[test]
    fn a_stop_ends_the_session_at_once() {
        let diag = Arc::new(Diagnostics::new());
        let events = diag.subscribe();
        let mock = Arc::new(Mock::default());
        let ledger = Arc::new(KeyLedger::new(mock.clone(), &CANONICAL_KEYS));
        let engine = Engine::start_with(
            context(ledger, diag.clone()),
            Box::new(StaticOpener { block_ms: 5 }),
        )
        .expect("the worker must start");

        engine.send(Command::Start);
        let _ = wait_for_status(&events, true);

        let start = Instant::now();
        engine.stop();
        let stopped = wait_for_status(&events, false);
        assert!(
            matches!(stopped, EngineEvent::Status { running: false, .. }),
            "the worker must stop: {stopped:?}"
        );
        assert!(
            start.elapsed() < Duration::from_millis(50),
            "the stop must be at once: {:?}",
            start.elapsed()
        );

        engine.shutdown();
    }

    #[test]
    fn the_worker_ends_when_it_is_told_to_quit() {
        let diag = Arc::new(Diagnostics::new());
        let ledger = Arc::new(KeyLedger::new(Arc::new(Mock::default()), &CANONICAL_KEYS));
        let engine = Engine::start_with(
            context(ledger, diag.clone()),
            Box::new(StaticOpener { block_ms: 5 }),
        )
        .expect("the worker must start");
        engine.send(Command::Start);
        engine.shutdown();
        // The thread is gone: the join inside `shutdown` would have hung.
    }

    #[test]
    fn a_stop_in_the_middle_of_a_rapid_sequence_releases_the_keys() {
        let mock = Arc::new(Mock::default());
        let ledger = Arc::new(KeyLedger::new(mock.clone(), &CANONICAL_KEYS));
        let cancel = Arc::new(Cancellation::new());
        let diag = Arc::new(Diagnostics::new());
        let mut executor = Executor::new(ledger.clone(), cancel.clone(), diag, lang_store());

        // A batch like the rapid sequence: press, wait, press, wait.
        let actions = vec![
            Action::KeyDown(VK_LEFT_TAP),
            Action::Sleep(200),
            Action::KeyDown(VK_RIGHT_TAP),
            Action::Sleep(200),
        ];
        // The stop arrives while the first sleep runs.
        let thread_cancel = cancel.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            thread_cancel.cancel();
        });
        executor.execute(&actions, Collaboration::default());
        handle.join().expect("the stopper must not panic");

        assert!(
            ledger.held().is_empty(),
            "every key must be let go: {:?}",
            ledger.held()
        );
        assert_eq!(
            mock.downs_of(VK_RIGHT_TAP),
            0,
            "the batch must be left at the stop"
        );
    }

    #[test]
    fn the_worker_publishes_the_status_of_the_session() {
        let diag = Arc::new(Diagnostics::new());
        let events = diag.subscribe();
        let ledger = Arc::new(KeyLedger::new(Arc::new(Mock::default()), &CANONICAL_KEYS));
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(Cancellation::new());
        let worker_cancel = cancel.clone();
        let handle = std::thread::spawn(move || {
            run(
                context(ledger, diag),
                rx,
                worker_cancel,
                Box::new(StaticOpener { block_ms: 5 }),
            )
        });
        tx.send(Command::Start).expect("the command must arrive");
        let started = wait_for_status(&events, true);
        assert!(matches!(started, EngineEvent::Status { running: true, .. }));
        tx.send(Command::Quit).expect("the command must arrive");
        handle.join().expect("the worker must end");
    }

    /// Build an executor whose ledger arbitrates against `human`.
    fn tap_harness(human: Arc<HumanKeys>) -> (Executor, Arc<Mock>, Arc<Cancellation>) {
        let mock = Arc::new(Mock::default());
        let ledger = Arc::new(KeyLedger::with_human(
            mock.clone(),
            &CANONICAL_KEYS,
            Some(human),
        ));
        let cancel = Arc::new(Cancellation::new());
        let diag = Arc::new(Diagnostics::new());
        let executor = Executor::new(ledger, cancel.clone(), diag, lang_store());
        (executor, mock, cancel)
    }

    #[test]
    fn tap_without_a_player_hold_is_the_legacy_down_up() {
        let human = Arc::new(HumanKeys::new(true));
        let (mut executor, mock, _cancel) = tap_harness(human);
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], Collaboration::default());
        assert_eq!(
            mock.events(),
            vec![(VK_LEFT_TAP, false), (VK_LEFT_TAP, true)],
            "with no physical hold the sequence must be byte-identical to the legacy tap"
        );
    }

    #[test]
    fn tap_waits_for_the_physical_release_and_taps_cleanly() {
        let human = Arc::new(HumanKeys::new(true));
        human.record(VK_LEFT_TAP, true);
        let (mut executor, mock, _cancel) = tap_harness(human.clone());
        let releaser = human.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            releaser.record(VK_LEFT_TAP, false);
        });
        let mut policy = Collaboration::default();
        policy.handoff_wait_ms = 200;
        let start = Instant::now();
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], policy);
        thread.join().expect("the releaser must not panic");
        assert!(start.elapsed() >= Duration::from_millis(5));
        assert_eq!(
            mock.events(),
            vec![(VK_LEFT_TAP, false), (VK_LEFT_TAP, true)],
            "after the hand-off a clean tap lands"
        );
    }

    #[test]
    fn tap_pulses_a_fresh_edge_when_the_player_keeps_holding() {
        let human = Arc::new(HumanKeys::new(true));
        human.record(VK_LEFT_TAP, true);
        let (mut executor, mock, _cancel) = tap_harness(human);
        let mut policy = Collaboration::default();
        policy.handoff_wait_ms = 6;
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], policy);
        assert_eq!(
            mock.events(),
            vec![(VK_LEFT_TAP, true), (VK_LEFT_TAP, false)],
            "the pulse is forced up then down; the trailing up stays suppressed"
        );
    }

    #[test]
    fn tap_down_only_sends_one_extra_down() {
        let human = Arc::new(HumanKeys::new(true));
        human.record(VK_LEFT_TAP, true);
        let (mut executor, mock, _cancel) = tap_harness(human);
        let policy = Collaboration {
            enabled: true,
            tap_policy: TapCollisionPolicy::DownOnly,
            handoff_wait_ms: 0,
        };
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], policy);
        assert_eq!(mock.events(), vec![(VK_LEFT_TAP, false)]);
    }

    #[test]
    fn tap_legacy_policy_always_sends_down_and_up() {
        let human = Arc::new(HumanKeys::new(true));
        human.record(VK_LEFT_TAP, true);
        let (mut executor, mock, _cancel) = tap_harness(human);
        let policy = Collaboration {
            enabled: true,
            tap_policy: TapCollisionPolicy::Legacy,
            handoff_wait_ms: 0,
        };
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], policy);
        assert_eq!(
            mock.events(),
            vec![(VK_LEFT_TAP, false), (VK_LEFT_TAP, true)]
        );
    }

    #[test]
    fn a_disabled_human_layer_makes_the_tap_legacy_at_once() {
        // The runtime switch is off even though the profile still says on:
        // the ledger flag is the immediate switch.
        let human = Arc::new(HumanKeys::new(false));
        human.record(VK_LEFT_TAP, true);
        let (mut executor, mock, _cancel) = tap_harness(human);
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], Collaboration::default());
        assert_eq!(
            mock.events(),
            vec![(VK_LEFT_TAP, false), (VK_LEFT_TAP, true)]
        );
    }

    #[test]
    fn the_tap_wait_is_cut_short_by_a_stop() {
        let human = Arc::new(HumanKeys::new(true));
        human.record(VK_LEFT_TAP, true);
        let (mut executor, mock, cancel) = tap_harness(human);
        let stopper = cancel.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            stopper.cancel();
        });
        let mut policy = Collaboration::default();
        policy.handoff_wait_ms = 500;
        let start = Instant::now();
        executor.execute(&[Action::Tap(VK_LEFT_TAP)], policy);
        thread.join().expect("the stopper must not panic");
        assert!(start.elapsed() < Duration::from_millis(250));
        assert!(
            mock.events().is_empty(),
            "no tap may be injected after the stop: {:?}",
            mock.events()
        );
    }
}
