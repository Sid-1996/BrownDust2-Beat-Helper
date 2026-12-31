//! The worker thread: capture -> detect -> decide -> inject.
//!
//! This is the only place where the three layers meet. The decision itself
//! lives in `core` and knows nothing about threads, DXGI or Windows.

use crate::capture::dxgi::DxgiSource;
use crate::capture::error::CaptureError;
use crate::capture::fixture::{FixtureSource, Recorder};
use crate::capture::FrameSource;
use crate::core::decision::{Decision, Event};
use crate::core::detect::detect;
use crate::core::profile::{GameProfile, Regions};
use crate::core::types::{Action, Frame};
use crate::inject::ledger::KeyLedger;
use crate::inject::sendinput::SendInputInjector;
use crate::inject::InputInjector;
use crate::state::Shared;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
};

const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
/// How many consecutive rejected key injections are needed before the user
/// is warned. UIPI blocks every event of an elevated game, so a couple of
/// failures is enough to be sure the input is not reaching the game.
const INJECT_FAIL_THRESHOLD: u32 = 3;

/// The environment variable that makes the worker replay a recorded
/// fixture instead of capturing the desktop.
const REPLAY_ENV: &str = "BD2_REPLAY_FIXTURE";

/// Where the frames come from.
enum Source {
    /// The live desktop.
    Live(DxgiSource),
    /// A recorded fixture: a debugging aid that needs neither a game nor
    /// DXGI.
    Replay(FixtureSource),
}

impl Source {
    /// The settings the frames belong to. A recording knows its own
    /// settings; the live desktop uses the ones of the user.
    fn effective_profile(&self, live: GameProfile) -> GameProfile {
        match self {
            Source::Live(_) => live,
            Source::Replay(s) => *s.profile(),
        }
    }

    /// Open the frame source: the recorded fixture when the environment
    /// names one, the desktop otherwise.
    fn start() -> Result<Source, CaptureError> {
        if let Some(path) = std::env::var_os(REPLAY_ENV) {
            return Ok(Source::Replay(FixtureSource::open(std::path::Path::new(
                &path,
            ))?));
        }
        DxgiSource::start().map(Source::Live)
    }
}

impl FrameSource for Source {
    fn grab(&mut self, regions: &Regions, timeout_ms: u32) -> Result<Option<&Frame>, CaptureError> {
        match self {
            Source::Live(s) => s.grab(regions, timeout_ms),
            Source::Replay(s) => s.grab(regions, timeout_ms),
        }
    }
}

/// Entry point of the detector thread. Re-creates the duplication session
/// if the desktop is lost (display mode change, fullscreen switch) while running.
pub fn run(shared: Arc<Shared>) {
    let mut injector = SendInputInjector::new();
    let mut ledger = KeyLedger::new(GameProfile::default().canonical_keys());
    let mut interrupted = false;
    while shared.running.load(Ordering::Acquire) {
        let mut source = match Source::start() {
            Ok(s) => {
                // A fresh session is up: a later interruption is reported again.
                interrupted = false;
                s
            }
            Err(e) => {
                ledger.release_all(&mut injector);
                report_interrupted(&shared, &e, &mut interrupted);
                sleep_ms(300);
                continue;
            }
        };
        // A previous session may have left a key physically down when
        // its duplication session died; never inherit that state.
        ledger.release_all(&mut injector);
        if let Err(e) = pump(&mut source, &shared, &mut injector, &mut ledger) {
            // The duplication session died (display change, fullscreen
            // switch). Release every held key right now instead of waiting
            // for the retry delay, so a green hold cannot get stuck.
            ledger.release_all(&mut injector);
            report_interrupted(&shared, &e, &mut interrupted);
            sleep_ms(300);
        }
    }
    ledger.release_all(&mut injector);
}

/// Tell the user that the screen capture was interrupted. Reported once per
/// interruption so a failing session cannot spam the status line.
fn report_interrupted(shared: &Arc<Shared>, e: &CaptureError, interrupted: &mut bool) {
    eprintln!("capture session ended: {e}; retrying");
    if *interrupted {
        return;
    }
    *interrupted = true;
    let msg = {
        let lg = shared.lang.lock().unwrap();
        lg.get("tooltip_capture_interrupted").to_string()
    };
    shared.toast(msg);
}

/// The main loop: grab a frame, decide what to do, do it.
fn pump(
    source: &mut Source,
    shared: &Arc<Shared>,
    injector: &mut dyn InputInjector,
    ledger: &mut KeyLedger,
) -> Result<(), CaptureError> {
    let mut decision = Decision::new();
    let start = Instant::now();
    let mut recorder = Recorder::from_env();
    let mut executor = Executor {
        injector,
        ledger,
        shared,
        inject_failures: 0,
        input_blocked: false,
        hit_ok: true,
    };
    loop {
        if !shared.running.load(Ordering::Acquire) {
            return Ok(());
        }
        let profile = source.effective_profile(shared.profile());
        let event = if decision.needs_frame() {
            match source.grab(&profile.regions, decision.frame_timeout_ms(&profile))? {
                Some(frame) => {
                    recorder.record(&profile, frame);
                    Event::Frame(detect(frame, &profile))
                }
                // Nothing changed on screen: the last frame stands.
                None => Event::Timeout,
            }
        } else {
            Event::Continue
        };
        let actions = decision.step(event, &profile, start.elapsed().as_micros() as u64);
        executor.execute(&actions);
    }
}

/// Carries out the actions the decision layer produced.
struct Executor<'a> {
    injector: &'a mut dyn InputInjector,
    ledger: &'a mut KeyLedger,
    shared: &'a Arc<Shared>,
    /// Consecutive key injections Windows refused to send.
    inject_failures: u32,
    /// Set once the user has been warned about blocked input.
    input_blocked: bool,
    /// Whether every injection of the current hit candidate succeeded.
    hit_ok: bool,
}

impl Executor<'_> {
    /// Perform the actions in order.
    fn execute(&mut self, actions: &[Action]) {
        for action in actions {
            match *action {
                Action::KeyDown(vk) => {
                    let ok = self.injector.key_down(vk);
                    self.ledger.press(vk);
                    self.record(ok);
                }
                Action::KeyUp(vk) => {
                    let ok = self.injector.key_up(vk);
                    self.ledger.release(vk);
                    self.record(ok);
                }
                Action::Tap(vk) => {
                    let ok = self.injector.tap(vk);
                    self.record(ok);
                }
                Action::Sleep(ms) => sleep_ms(ms as u32),
                Action::CheckRunning => {
                    if !self.shared.running.load(Ordering::Acquire) {
                        // Automation was switched off: let go of every key
                        // and skip the rest of this batch.
                        self.ledger.release_all(self.injector);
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
        if self.inject_failures >= INJECT_FAIL_THRESHOLD && !self.input_blocked {
            self.input_blocked = true;
            let msg = {
                let lg = self.shared.lang.lock().unwrap();
                lg.get("tooltip_input_blocked").to_string()
            };
            self.shared.toast(msg);
        }
        false
    }

    fn count_hit(&self) {
        self.shared.hits.fetch_add(1, Ordering::Relaxed);
        self.shared.refresh();
    }
}

/// Sleep for `ms` with ~0.5 ms accuracy using a high-resolution waitable
/// timer (plain `Sleep` is quantised to the 15.6 ms system tick).
fn sleep_ms(ms: u32) {
    thread_local! {
        static TIMER: RefCell<Option<HANDLE>> = const { RefCell::new(None) };
    }
    TIMER.with(|t| {
        let mut slot = t.borrow_mut();
        if slot.is_none() {
            *slot = unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                )
                .ok()
            };
        }
        if let Some(handle) = slot.as_ref() {
            unsafe {
                let due = -(ms as i64) * 10_000; // 100 ns units, negative = relative
                if SetWaitableTimer(*handle, &due, 0, None, None, false).is_ok() {
                    WaitForSingleObject(*handle, u32::MAX);
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(ms as u64));
    });
}
