//! The decision state machine: frames in, actions out.
//!
//! This is the pure heart of the tool. It knows the priority order of the
//! notes, the grace period of a green hold and the rhythm of the rapid
//! sequence, and it knows nothing about DXGI, Windows or threads.
//!
//! The order of the branches is the one the AHK `StartMainLoop` had:
//!   1. black in the rapid row -> rapid hit (alternate Z and / every 10 ms)
//!   2. pink in L/R           -> long press (Z + X, or / + ., 25 ms apart)
//!   3. blue in L/R           -> single tap (Z, or /)
//!   4. green in L/R          -> hold (Z, or / held while green is visible)

use crate::core::profile::RuntimeProfile;
use crate::core::types::{Action, Observation, Observations};

/// What the capture layer reports to the decision layer.
#[derive(Clone, Debug)]
pub enum Event {
    /// A new frame was captured and analysed.
    Frame(Vec<Observation>),
    /// The capture layer timed out: nothing changed on screen, so the
    /// previous frame still stands.
    Timeout,
    /// The state machine may continue without new input.
    Continue,
}

/// Where the state machine currently is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Looking at the desktop frame by frame.
    Sensing,
    /// Inside the rapid sequence: check that automation is still on.
    RapidCheck { down: bool, iteration: u32 },
    /// Inside the rapid sequence: wait for a fresh frame.
    RapidWait { down: bool, iteration: u32 },
    /// Inside the rapid sequence: the black marker is visible, press.
    RapidPress { down: bool, iteration: u32 },
}

/// The decision state machine.
#[derive(Debug)]
pub struct Decision {
    phase: Phase,
    /// Key currently held for a green (hold) note.
    held: Option<u16>,
    /// When green was first seen absent while a key is held (grace timer).
    green_absent_since: Option<u64>,
    /// The last frame that was analysed.
    last: Observations,
}

impl Default for Decision {
    fn default() -> Self {
        Decision::new()
    }
}

impl Decision {
    /// A fresh state machine: nothing held, waiting for the first frame.
    pub fn new() -> Self {
        Decision {
            phase: Phase::Sensing,
            held: None,
            green_absent_since: None,
            last: Observations::default(),
        }
    }

    /// True when the state machine needs a new frame before it can go on.
    pub fn needs_frame(&self) -> bool {
        matches!(self.phase, Phase::Sensing | Phase::RapidWait { .. })
    }

    /// How long the capture layer may wait for the next frame.
    ///
    /// While sensing the tool waits for a real change on screen; during the
    /// rapid sequence it polls without waiting, exactly like the old
    /// `refresh(0)` inside the rapid loop.
    pub fn frame_timeout_ms(&self, profile: &RuntimeProfile) -> u32 {
        match self.phase {
            Phase::Sensing => profile.timings.frame_timeout_ms,
            Phase::RapidWait { .. } => profile.timings.rapid_frame_timeout_ms,
            _ => 0,
        }
    }

    /// The key currently held down for a green note.
    ///
    /// The diagnostics panel reads this in Phase 2.
    #[allow(dead_code)]
    pub fn held_key(&self) -> Option<u16> {
        self.held
    }

    /// Advance the state machine by one step and return what to do.
    ///
    /// `now_us` is a monotonic timestamp in microseconds; the green grace
    /// period is measured against it.
    pub fn step(&mut self, event: Event, profile: &RuntimeProfile, now_us: u64) -> Vec<Action> {
        match self.phase {
            Phase::Sensing => self.step_sensing(event, profile, now_us),
            Phase::RapidCheck { down, iteration } => {
                self.phase = Phase::RapidWait { down, iteration };
                vec![Action::CheckRunning]
            }
            Phase::RapidWait { down, iteration } => {
                if let Event::Frame(list) = event {
                    self.last = Observations::from_list(&list);
                }
                self.phase = Phase::RapidPress { down, iteration };
                Vec::new()
            }
            Phase::RapidPress { down, iteration } => self.step_rapid(down, iteration, profile),
        }
    }

    /// One frame of the normal sensing loop.
    fn step_sensing(&mut self, event: Event, profile: &RuntimeProfile, now_us: u64) -> Vec<Action> {
        let observations = match event {
            Event::Timeout => {
                // No new frame: the last one stands. A running grace period
                // may expire, but a new one must never start here.
                return self.maybe_release_after_grace(false, profile, now_us);
            }
            Event::Continue => return Vec::new(),
            Event::Frame(list) => {
                let o = Observations::from_list(&list);
                self.last = o;
                o
            }
        };

        let keys = profile.keys;

        // 1. black in the rapid row wins over everything else.
        if observations.rapid_black {
            let mut out = self.release_held(profile);
            out.push(Action::HitGuard);
            self.phase = Phase::RapidCheck {
                down: false,
                iteration: 0,
            };
            return out;
        }

        // 2. pink -> long press.
        if profile.enabled.pink && observations.left_pink {
            let mut out = self.release_held_if(keys.left_tap, profile);
            out.push(Action::HitGuard);
            out.extend(long_press(keys.left_tap, keys.left_alt, profile));
            out.push(Action::Hit);
            return out;
        }
        if profile.enabled.pink && observations.right_pink {
            let mut out = self.release_held_if(keys.right_tap, profile);
            out.push(Action::HitGuard);
            out.extend(long_press(keys.right_tap, keys.right_alt, profile));
            out.push(Action::Hit);
            return out;
        }

        // 3. blue -> single tap.
        if profile.enabled.blue && observations.left_blue {
            let mut out = self.release_held_if(keys.left_tap, profile);
            out.push(Action::HitGuard);
            out.push(Action::Tap(keys.left_tap));
            out.push(Action::Hit);
            out.push(Action::Sleep(profile.timings.tap_settle_ms));
            return out;
        }
        if profile.enabled.blue && observations.right_blue {
            let mut out = self.release_held_if(keys.right_tap, profile);
            out.push(Action::HitGuard);
            out.push(Action::Tap(keys.right_tap));
            out.push(Action::Hit);
            out.push(Action::Sleep(profile.timings.tap_settle_ms));
            return out;
        }

        // 4. green -> hold, or nothing at all.
        if !profile.enabled.green {
            // Disabled mid-hold: drop the held key on this frame instead of
            // waiting out the absence grace period.
            return self.release_held(profile);
        }
        if observations.left_green || observations.right_green {
            self.green_absent_since = None;
            // Both lanes green at once: only the left one is played.
            let want = if observations.left_green {
                keys.left_tap
            } else {
                keys.right_tap
            };
            if self.held == Some(want) {
                return Vec::new();
            }
            let out = vec![
                Action::KeyUp(keys.left_tap),
                Action::KeyUp(keys.right_tap),
                Action::HitGuard,
                Action::KeyDown(want),
                Action::Hit,
            ];
            self.held = Some(want);
            return out;
        }
        self.maybe_release_after_grace(true, profile, now_us)
    }

    /// One round of the rapid sequence.
    fn step_rapid(&mut self, down: bool, iteration: u32, profile: &RuntimeProfile) -> Vec<Action> {
        let keys = profile.keys;
        let mut out = Vec::new();
        if !self.last.rapid_black || iteration >= profile.timings.rapid_max {
            // The marker is gone (or the sequence is over): release both keys.
            out.push(Action::KeyUp(keys.left_tap));
            out.push(Action::KeyUp(keys.right_tap));
            out.push(Action::Hit);
            self.phase = Phase::Sensing;
            return out;
        }
        if down {
            out.push(Action::KeyUp(keys.left_tap));
        } else {
            out.push(Action::KeyDown(keys.left_tap));
        }
        out.push(Action::Sleep(profile.timings.rapid_interval_ms));
        if down {
            out.push(Action::KeyUp(keys.right_tap));
        } else {
            out.push(Action::KeyDown(keys.right_tap));
        }
        out.push(Action::Sleep(profile.timings.rapid_interval_ms));

        let next = iteration + 1;
        if next >= profile.timings.rapid_max {
            out.push(Action::KeyUp(keys.left_tap));
            out.push(Action::KeyUp(keys.right_tap));
            out.push(Action::Hit);
            self.phase = Phase::Sensing;
        } else {
            self.phase = Phase::RapidCheck {
                down: !down,
                iteration: next,
            };
        }
        out
    }

    /// Release the held key, if any.
    fn release_held(&mut self, profile: &RuntimeProfile) -> Vec<Action> {
        self.green_absent_since = None;
        match self.held.take() {
            Some(_) => vec![
                Action::KeyUp(profile.keys.left_tap),
                Action::KeyUp(profile.keys.right_tap),
            ],
            None => Vec::new(),
        }
    }

    /// Release the held key only if it is this side's key. A higher-priority
    /// note on the opposite side must not break a green hold in progress.
    fn release_held_if(&mut self, vk: u16, profile: &RuntimeProfile) -> Vec<Action> {
        if self.held == Some(vk) {
            self.release_held(profile)
        } else {
            Vec::new()
        }
    }

    /// Release the held key once green has been absent for the grace period.
    ///
    /// `frame_seen` must be true only for a freshly acquired frame that was
    /// actually evaluated and showed no green: a capture timeout means the
    /// screen did not change (the last frame stands), so it may expire an
    /// already-running grace timer but must never start one.
    fn maybe_release_after_grace(
        &mut self,
        frame_seen: bool,
        profile: &RuntimeProfile,
        now_us: u64,
    ) -> Vec<Action> {
        if self.held.is_none() {
            self.green_absent_since = None;
            return Vec::new();
        }
        match self.green_absent_since {
            None => {
                if frame_seen {
                    self.green_absent_since = Some(now_us);
                }
                Vec::new()
            }
            Some(since) => {
                if now_us.saturating_sub(since) >= profile.timings.green_release_grace_ms * 1000 {
                    self.release_held(profile)
                } else {
                    Vec::new()
                }
            }
        }
    }
}

/// Z + X (left) or / + . (right), 25 ms apart, then release both.
///
/// `CheckRunning` marks the place where the old code asked whether
/// automation is still switched on; when it is not, the engine releases
/// every key and skips the rest of the batch.
fn long_press(key: u16, alt: u16, profile: &RuntimeProfile) -> Vec<Action> {
    vec![
        Action::KeyUp(key),
        Action::KeyUp(alt),
        Action::KeyDown(key),
        Action::Sleep(profile.timings.long_press_gap_ms),
        Action::CheckRunning,
        Action::KeyDown(alt),
        Action::Sleep(profile.timings.long_press_gap_ms),
        Action::CheckRunning,
        Action::KeyUp(key),
        Action::KeyUp(alt),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::{ColorKind, RegionId};

    fn profile() -> RuntimeProfile {
        RuntimeProfile::default()
    }

    fn obs(
        rapid_black: bool,
        left_pink: bool,
        right_pink: bool,
        left_blue: bool,
        right_blue: bool,
        left_green: bool,
        right_green: bool,
    ) -> Vec<Observation> {
        vec![
            observation(RegionId::Rapid, ColorKind::Black, rapid_black),
            observation(RegionId::Left, ColorKind::Pink, left_pink),
            observation(RegionId::Right, ColorKind::Pink, right_pink),
            observation(RegionId::Left, ColorKind::Blue, left_blue),
            observation(RegionId::Right, ColorKind::Blue, right_blue),
            observation(RegionId::Left, ColorKind::Green, left_green),
            observation(RegionId::Right, ColorKind::Green, right_green),
        ]
    }

    fn observation(region: RegionId, color: ColorKind, present: bool) -> Observation {
        Observation {
            region,
            color,
            note: color.note_kind(),
            present,
        }
    }

    /// Feed one frame and return the actions.
    fn frame_step(
        d: &mut Decision,
        p: &RuntimeProfile,
        o: Vec<Observation>,
        now: u64,
    ) -> Vec<Action> {
        d.step(Event::Frame(o), p, now)
    }

    #[test]
    fn empty_frame_does_nothing() {
        let mut d = Decision::new();
        let p = profile();
        assert!(frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, false),
            0
        )
        .is_empty());
    }

    #[test]
    fn black_wins_over_every_other_colour() {
        let mut d = Decision::new();
        let p = profile();
        let actions = frame_step(&mut d, &p, obs(true, true, true, true, true, true, true), 0);
        assert_eq!(actions.first(), Some(&Action::HitGuard));
        assert_eq!(d.held_key(), None);
    }

    #[test]
    fn pink_wins_over_blue_and_green() {
        let mut d = Decision::new();
        let p = profile();
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, true, false, true, true, true, true),
            0,
        );
        assert_eq!(actions.first(), Some(&Action::HitGuard));
        assert!(actions.contains(&Action::KeyDown(p.keys.left_tap)));
        assert!(actions.contains(&Action::KeyDown(p.keys.left_alt)));
        assert!(!actions.contains(&Action::Tap(p.keys.left_tap)));
    }

    #[test]
    fn blue_wins_over_green() {
        let mut d = Decision::new();
        let p = profile();
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, true, false, true, false),
            0,
        );
        assert_eq!(
            actions,
            vec![
                Action::HitGuard,
                Action::Tap(p.keys.left_tap),
                Action::Hit,
                Action::Sleep(5)
            ]
        );
    }

    #[test]
    fn green_holds_the_key_and_repeats_nothing() {
        let mut d = Decision::new();
        let p = profile();
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap),
                Action::HitGuard,
                Action::KeyDown(p.keys.left_tap),
                Action::Hit,
            ]
        );
        assert_eq!(d.held_key(), Some(p.keys.left_tap));
        let again = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            1000,
        );
        assert!(again.is_empty(), "holding must not repeat: {again:?}");
    }

    #[test]
    fn both_green_plays_only_the_left_side() {
        let mut d = Decision::new();
        let p = profile();
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, true),
            0,
        );
        assert!(actions.contains(&Action::KeyDown(p.keys.left_tap)));
        assert!(!actions.contains(&Action::KeyDown(p.keys.right_tap)));
        assert_eq!(d.held_key(), Some(p.keys.left_tap));
    }

    #[test]
    fn green_grace_period_holds_the_key_for_a_while() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        // The green note is gone: the grace timer starts.
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, false),
            10_000,
        );
        assert!(actions.is_empty(), "the key must stay down: {actions:?}");
        // Still inside the grace period.
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, false),
            40_000,
        );
        assert!(actions.is_empty(), "the key must stay down: {actions:?}");
        // The grace period is over.
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, false),
            60_000,
        );
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap)
            ]
        );
        assert_eq!(d.held_key(), None);
    }

    #[test]
    fn a_capture_timeout_never_starts_the_grace_timer() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        // Timeout: the grace timer must not start.
        let actions = d.step(Event::Timeout, &p, 10_000);
        assert!(actions.is_empty());
        // Even much later the key stays down, because the timer never ran.
        let actions = d.step(Event::Timeout, &p, 10_000_000);
        assert!(actions.is_empty());
        assert_eq!(d.held_key(), Some(p.keys.left_tap));
    }

    #[test]
    fn a_timeout_may_expire_a_running_grace_timer() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, false),
            10_000,
        );
        let actions = d.step(Event::Timeout, &p, 70_000);
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap)
            ]
        );
    }

    #[test]
    fn switching_lanes_releases_the_old_key_first() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, true),
            10_000,
        );
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap),
                Action::HitGuard,
                Action::KeyDown(p.keys.right_tap),
                Action::Hit,
            ]
        );
        assert_eq!(d.held_key(), Some(p.keys.right_tap));
    }

    #[test]
    fn a_blue_note_breaks_a_green_hold_on_the_same_side() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, true, false, true, false),
            10_000,
        );
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap),
                Action::HitGuard,
                Action::Tap(p.keys.left_tap),
                Action::Hit,
                Action::Sleep(5),
            ]
        );
        assert_eq!(d.held_key(), None);
    }

    #[test]
    fn a_note_on_the_other_side_keeps_the_hold_running() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, true, true, false),
            10_000,
        );
        assert_eq!(
            actions,
            vec![
                Action::HitGuard,
                Action::Tap(p.keys.right_tap),
                Action::Hit,
                Action::Sleep(5)
            ]
        );
        assert_eq!(d.held_key(), Some(p.keys.left_tap));
    }

    #[test]
    fn disabling_green_drops_the_held_key_at_once() {
        let mut d = Decision::new();
        let mut p = profile();
        frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, true, false),
            0,
        );
        p.enabled.green = false;
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, false, false, false, false, false, false),
            10_000,
        );
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap)
            ]
        );
        assert_eq!(d.held_key(), None);
    }

    #[test]
    fn disabling_pink_falls_through_to_blue() {
        let mut d = Decision::new();
        let mut p = profile();
        p.enabled.pink = false;
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, true, false, true, false, false, false),
            0,
        );
        assert_eq!(
            actions,
            vec![
                Action::HitGuard,
                Action::Tap(p.keys.left_tap),
                Action::Hit,
                Action::Sleep(5)
            ]
        );
    }

    #[test]
    fn the_rapid_sequence_alternates_and_ends_with_a_release() {
        let mut d = Decision::new();
        let p = profile();
        // The black marker starts the rapid sequence.
        let actions = frame_step(
            &mut d,
            &p,
            obs(true, false, false, false, false, false, false),
            0,
        );
        assert_eq!(actions, vec![Action::HitGuard]);
        // The engine asks whether automation is still on.
        let actions = d.step(Event::Continue, &p, 0);
        assert_eq!(actions, vec![Action::CheckRunning]);
        // Then it waits for a frame; the marker is still there.
        let actions = d.step(
            Event::Frame(obs(true, false, false, false, false, false, false)),
            &p,
            0,
        );
        assert!(actions.is_empty());
        // ... and presses both keys.
        let actions = d.step(Event::Continue, &p, 0);
        assert_eq!(
            actions,
            vec![
                Action::KeyDown(p.keys.left_tap),
                Action::Sleep(10),
                Action::KeyDown(p.keys.right_tap),
                Action::Sleep(10),
            ]
        );
        // The next round releases them again.
        d.step(Event::Continue, &p, 0);
        d.step(
            Event::Frame(obs(true, false, false, false, false, false, false)),
            &p,
            0,
        );
        let actions = d.step(Event::Continue, &p, 0);
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::Sleep(10),
                Action::KeyUp(p.keys.right_tap),
                Action::Sleep(10),
            ]
        );
        // When the marker disappears the sequence ends with a release.
        d.step(Event::Continue, &p, 0);
        d.step(
            Event::Frame(obs(false, false, false, false, false, false, false)),
            &p,
            0,
        );
        let actions = d.step(Event::Continue, &p, 0);
        assert_eq!(
            actions,
            vec![
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.right_tap),
                Action::Hit,
            ]
        );
    }

    #[test]
    fn the_rapid_sequence_stops_after_the_maximum_number_of_rounds() {
        let mut d = Decision::new();
        let p = profile();
        frame_step(
            &mut d,
            &p,
            obs(true, false, false, false, false, false, false),
            0,
        );
        let mut rounds: u32 = 0;
        loop {
            // Check that automation is still on, then wait for a frame.
            assert_eq!(d.step(Event::Continue, &p, 0), vec![Action::CheckRunning]);
            assert!(d
                .step(
                    Event::Frame(obs(true, false, false, false, false, false, false)),
                    &p,
                    0
                )
                .is_empty());
            let actions = d.step(Event::Continue, &p, 0);
            if actions.contains(&Action::Sleep(10)) {
                rounds += 1;
            }
            if actions.contains(&Action::Hit) {
                break;
            }
            assert!(rounds <= p.timings.rapid_max, "too many rounds: {rounds}");
        }
        assert_eq!(rounds, p.timings.rapid_max);
    }

    #[test]
    fn the_long_press_sequence_keeps_its_timing_and_order() {
        let mut d = Decision::new();
        let p = profile();
        let actions = frame_step(
            &mut d,
            &p,
            obs(false, true, false, false, false, false, false),
            0,
        );
        assert_eq!(
            actions,
            vec![
                Action::HitGuard,
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.left_alt),
                Action::KeyDown(p.keys.left_tap),
                Action::Sleep(25),
                Action::CheckRunning,
                Action::KeyDown(p.keys.left_alt),
                Action::Sleep(25),
                Action::CheckRunning,
                Action::KeyUp(p.keys.left_tap),
                Action::KeyUp(p.keys.left_alt),
                Action::Hit,
            ]
        );
    }

    #[test]
    fn the_frame_timeout_follows_the_phase() {
        let mut d = Decision::new();
        let p = profile();
        assert!(d.needs_frame());
        assert_eq!(d.frame_timeout_ms(&p), 100);
        frame_step(
            &mut d,
            &p,
            obs(true, false, false, false, false, false, false),
            0,
        );
        d.step(Event::Continue, &p, 0);
        assert!(d.needs_frame());
        assert_eq!(d.frame_timeout_ms(&p), 0);
    }
}
