//! The cancellation of the worker.
//!
//! The worker is stopped with a condition variable, not with a flag that
//! is polled in a loop: a stop wakes the worker up at once, even in the
//! middle of a wait for a frame or in the middle of a rapid sequence.
//!
//! The truth is the flag, never the wake-up. A wake-up without a stop
//! (a spurious wake-up) is not a stop, and a stop that arrives before the
//! wait is not lost: both are handled by the same rule — the flag is
//! checked under the lock before and after every wait.
//!
//! The flag has a Windows twin: an event that the worker waits on
//! together with the high resolution timer of the sleeps. The event only
//! carries the flag to the timer wait — a sleep keeps its precision
//! (0.5 ms) and is cut short by a stop all the same.

use std::cell::RefCell;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, ResetEvent, SetEvent, SetWaitableTimer,
    WaitForMultipleObjects, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
};

/// The access the waitable timer is opened with.
const TIMER_ALL_ACCESS: u32 = 0x001F_0003;

/// The state of the cancellation.
#[derive(Debug, Default)]
struct State {
    /// Whether a stop was asked for.
    cancelled: bool,
}

/// A stop that can be waited for.
#[derive(Debug, Default)]
pub struct Cancellation {
    state: Mutex<State>,
    signal: Condvar,
    /// The Windows twin of the flag (the raw value of the handle).
    event: Option<usize>,
}

impl Cancellation {
    /// A cancellation that was never asked for.
    pub fn new() -> Cancellation {
        // The event is the messenger of the flag. Without it the
        // cancellation still works, only the sleeps are not cut short.
        let event = unsafe { CreateEventW(None, true, false, None) }
            .ok()
            .map(|handle| handle.0 as usize);
        Cancellation {
            state: Mutex::new(State { cancelled: false }),
            signal: Condvar::new(),
            event,
        }
    }

    /// Ask the worker to stop. A worker that waits is woken up at once.
    pub fn cancel(&self) {
        {
            let mut state = lock(&self.state);
            state.cancelled = true;
            // Every waiter has to look at the flag again, so all of them
            // are woken up.
            self.signal.notify_all();
        }
        if let Some(event) = self.event {
            unsafe {
                let _ = SetEvent(HANDLE(event as *mut core::ffi::c_void));
            }
        }
    }

    /// Take the stop back, so the next run starts clean.
    pub fn reset(&self) {
        {
            let mut state = lock(&self.state);
            state.cancelled = false;
        }
        if let Some(event) = self.event {
            unsafe {
                let _ = ResetEvent(HANDLE(event as *mut core::ffi::c_void));
            }
        }
    }

    /// Whether a stop was asked for.
    pub fn is_cancelled(&self) -> bool {
        lock(&self.state).cancelled
    }

    /// Wait at most `timeout`; returns true when a stop was asked for.
    ///
    /// A wake-up without a stop (a spurious wake-up) and a timeout both
    /// return false: the caller waits again. The wait ends early only
    /// when the flag says so.
    pub fn wait_timeout(&self, timeout: Duration) -> bool {
        let state = lock(&self.state);
        if state.cancelled {
            return true;
        }
        let (state, _timeout) = self
            .signal
            .wait_timeout(state, timeout)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.cancelled
    }

    /// A sleep that a stop cuts short.
    ///
    /// The sleep keeps the precision of the high resolution timer
    /// (0.5 ms), so the rhythm of the tool does not change. Returns true
    /// when the sleep was cut short by a stop.
    pub fn sleep(&self, duration: Duration) -> bool {
        let deadline = Instant::now() + duration;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return self.is_cancelled();
            }
            if self.wait_for_event(remaining) && self.is_cancelled() {
                return true;
            }
            // A stale signal (the flag was cleared again in the meantime)
            // is not a stop: the sleep goes on.
        }
    }

    /// Wait until the timer fires or the event is signalled.
    ///
    /// Returns true when the event was signalled.
    fn wait_for_event(&self, duration: Duration) -> bool {
        let (Some(event), Some(timer)) = (self.event, high_res_timer()) else {
            // Without the event or the timer the plain sleep is used: a
            // stop is noticed at the end of it.
            std::thread::sleep(duration);
            return false;
        };
        let due = -(duration.as_millis() as i64) * 10_000; // 100 ns units, negative = relative
        unsafe {
            if SetWaitableTimer(timer, &due, 0, None, None, false).is_err() {
                std::thread::sleep(duration);
                return false;
            }
            let handles = [timer, HANDLE(event as *mut core::ffi::c_void)];
            // The timer is the first handle, the event the second one.
            WaitForMultipleObjects(&handles, false, u32::MAX).0 == WAIT_OBJECT_0.0 + 1
        }
    }

    /// Wake the waiter without asking for a stop.
    ///
    /// Only the tests need this: a spurious wake-up must not be mistaken
    /// for a stop.
    #[cfg(test)]
    pub fn wake_without_cancelling(&self) {
        self.signal.notify_all();
    }

    /// Signal the event without asking for a stop.
    ///
    /// Only the tests need this: a stale signal must not be mistaken for
    /// a stop either.
    #[cfg(test)]
    pub fn signal_without_cancelling(&self) {
        if let Some(event) = self.event {
            unsafe {
                let _ = SetEvent(HANDLE(event as *mut core::ffi::c_void));
            }
        }
    }
}

impl Drop for Cancellation {
    fn drop(&mut self) {
        if let Some(event) = self.event {
            unsafe {
                let _ = CloseHandle(HANDLE(event as *mut core::ffi::c_void));
            }
        }
    }
}

/// The high resolution timer of the thread, closed when the thread ends.
struct TimerHandle(usize);

impl Drop for TimerHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as *mut core::ffi::c_void));
        }
    }
}

thread_local! {
    static TIMER: RefCell<Option<TimerHandle>> = const { RefCell::new(None) };
}

/// The high resolution timer of this thread.
///
/// Plain `Sleep` is quantised to the 15.6 ms system tick; the timer is
/// accurate to about 0.5 ms.
fn high_res_timer() -> Option<HANDLE> {
    TIMER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                )
                .ok()
                .map(|handle| TimerHandle(handle.0 as usize))
            };
        }
        slot.as_ref()
            .map(|handle| HANDLE(handle.0 as *mut core::ffi::c_void))
    })
}

/// Lock a mutex, taking the data of a poisoned one instead of panicking.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn a_stop_wakes_the_waiter() {
        let cancel = Arc::new(Cancellation::new());
        let woke = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel.clone();
        let thread_woke = woke.clone();
        let handle = std::thread::spawn(move || {
            assert!(thread_cancel.wait_timeout(Duration::from_secs(5)));
            thread_woke.store(true, Ordering::Release);
        });
        // Give the waiter time to sleep on the condition variable.
        std::thread::sleep(Duration::from_millis(20));
        cancel.cancel();
        handle.join().expect("the waiter must not panic");
        assert!(woke.load(Ordering::Acquire), "the waiter must be woken up");
    }

    #[test]
    fn a_wakeup_without_a_stop_is_not_a_stop() {
        let cancel = Cancellation::new();
        // A spurious wake-up: the waiter is woken, but no stop was asked for.
        cancel.wake_without_cancelling();
        assert!(
            !cancel.wait_timeout(Duration::from_millis(10)),
            "a wake-up without a stop must not stop the worker"
        );
        assert!(!cancel.is_cancelled());
    }

    #[test]
    fn a_stale_signal_is_not_a_stop() {
        let cancel = Cancellation::new();
        // The event is signalled, but the flag says nothing.
        cancel.signal_without_cancelling();
        let start = Instant::now();
        assert!(
            !cancel.sleep(Duration::from_millis(40)),
            "a stale signal must not stop the worker"
        );
        assert!(
            start.elapsed() >= Duration::from_millis(30),
            "the sleep must really have slept"
        );
    }

    #[test]
    fn the_wait_gives_up_when_the_time_is_up() {
        let cancel = Cancellation::new();
        let start = Instant::now();
        let stopped = cancel.wait_timeout(Duration::from_millis(30));
        assert!(!stopped, "the wait must end without a stop");
        assert!(
            start.elapsed() >= Duration::from_millis(25),
            "the wait must really have waited"
        );
    }

    #[test]
    fn a_stop_before_the_wait_is_not_lost() {
        let cancel = Cancellation::new();
        // The stop arrives before anybody waits for it.
        cancel.cancel();
        let start = Instant::now();
        assert!(
            cancel.wait_timeout(Duration::from_secs(5)),
            "the stop must be seen at once"
        );
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_sleep_is_cut_short_by_a_stop() {
        let cancel = Arc::new(Cancellation::new());
        let thread_cancel = cancel.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            thread_cancel.cancel();
        });
        let start = Instant::now();
        let cut_short = cancel.sleep(Duration::from_secs(5));
        handle.join().expect("the stopper must not panic");
        assert!(cut_short, "the sleep must be cut short");
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_sleep_keeps_its_precision() {
        let cancel = Cancellation::new();
        let start = Instant::now();
        assert!(!cancel.sleep(Duration::from_millis(20)));
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(18),
            "the sleep must not be shorter: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(60),
            "the sleep must not be longer: {elapsed:?}"
        );
    }

    #[test]
    fn a_new_run_starts_clean() {
        let cancel = Cancellation::new();
        cancel.cancel();
        assert!(cancel.is_cancelled());
        cancel.reset();
        assert!(!cancel.is_cancelled(), "the next run must start clean");
    }
}
