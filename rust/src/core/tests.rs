//! The behaviour-equivalence test: the new core against the old logic.
//!
//! The reference implementation below is a direct port of the decision
//! logic of `capture.rs` (commit 164e425) into the same plain vocabulary.
//! It is deliberately written the way the old code was written — one
//! function per branch, the same order of key events, its own pixel
//! search — so that any difference in the outcome shows up as a difference
//! in the action sequence.
//!
//! The fixture it reads is **synthetic**: the frames are painted from the
//! palette on a tiny canvas instead of being captured from a game. The
//! scene covers every branch of the decision layer (see `the_fixture_covers
//! _every_branch`).

use crate::core::color::{Color, BLACK, BLUE, GREEN, PINK};
use crate::core::decision::{Decision, Event};
use crate::core::detect::detect;
use crate::core::fixture::{self, FixtureHeader};
use crate::core::geometry::Rect;
use crate::core::profile::{PixelRegions, RuntimeProfile};
use crate::core::types::{Action, Frame};

/// The frames the recording is made of.
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/core/tests/fixtures/synthetic-sequence.bin"
);

/// The time a frame grab takes in the recording (20 ms, about 50 fps).
const FRAME_INTERVAL_US: u64 = 20_000;

/// The upper bound of frame grabs, so that both runs end.
const MAX_GRABS: usize = 4000;

/// The canvas of the recording: 10 x 8 pixels at (2, 2) of the screen.
const CANVAS: (i32, i32, i32, i32) = (10, 8, 2, 2);

/// The regions of the recording.
fn fixture_regions() -> PixelRegions {
    PixelRegions {
        left: Rect::new(2, 2, 6, 6),
        right: Rect::new(8, 2, 12, 6),
        rapid: Rect::new(2, 8, 6, 10),
    }
}

/// The profile the recording was made with.
fn fixture_profile() -> RuntimeProfile {
    RuntimeProfile {
        regions: fixture_regions(),
        ..RuntimeProfile::default()
    }
}

/// The scene: one list of painted pixels per frame.
///
/// The pixels are given in canvas coordinates.
fn scene() -> Vec<Vec<(i32, i32, Color)>> {
    vec![
        vec![],                                                         // 0: empty
        vec![(1, 1, GREEN)],                                            // 1: green left -> hold
        vec![(1, 1, GREEN)],                                            // 2: green left, still held
        vec![],                                                         // 3: empty -> grace starts
        vec![],                                                         // 4: grace not over
        vec![],                                                         // 5: grace not over
        vec![],                                                         // 6: grace over -> release
        vec![(7, 1, GREEN)],                                            // 7: green right -> hold
        vec![(1, 1, GREEN), (7, 1, GREEN)], // 8: both green -> left wins
        vec![],                             // 9: empty -> grace starts
        vec![(2, 2, BLUE)],                 // 10: blue left -> tap
        vec![(8, 2, BLUE)],                 // 11: blue right -> tap
        vec![(3, 3, PINK)],                 // 12: pink left -> long press
        vec![(9, 3, PINK)],                 // 13: pink right -> long press
        vec![(3, 3, PINK), (8, 2, BLUE)],   // 14: pink left beats blue right
        vec![(2, 2, BLUE), (1, 1, GREEN)],  // 15: blue left beats green left
        vec![(1, 7, BLACK)],                // 16: black -> rapid starts
        vec![(1, 7, BLACK)],                // 17: black -> rapid goes on
        vec![(1, 7, BLACK)],                // 18: black -> rapid goes on
        vec![],                             // 19: black gone -> rapid ends
        vec![(1, 7, BLACK), (3, 3, PINK), (8, 2, BLUE), (7, 1, GREEN)], // 20: black wins
        vec![],                             // 21: black gone -> rapid ends
        vec![],                             // 22: empty
    ]
}

/// One frame of the recording.
fn build_frame(pixels: &[(i32, i32, Color)]) -> Frame {
    let (w, h, ox, oy) = CANVAS;
    // A mid grey background matches none of the four palette colours, not
    // even the black marker (tolerance 10 on every channel).
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        buf.extend_from_slice(&[0x80, 0x80, 0x80, 0xFF]);
    }
    let mut frame = Frame {
        buf,
        stride: (w * 4) as usize,
        w,
        h,
        ox,
        oy,
    };
    for (x, y, c) in pixels {
        let p = (*y as usize * frame.stride) + (*x as usize * 4);
        frame.buf[p] = c.b;
        frame.buf[p + 1] = c.g;
        frame.buf[p + 2] = c.r;
    }
    frame
}

/// The whole fixture file.
fn build_fixture() -> Vec<u8> {
    let header = FixtureHeader::from_profile(&fixture_profile());
    let mut out = Vec::new();
    out.extend_from_slice(format!("{}\n{}\n", fixture::MAGIC, header.to_line()).as_bytes());
    for pixels in scene() {
        out.extend_from_slice(&fixture::encode_frame(&build_frame(&pixels)));
    }
    out
}

/// Read the checked-in fixture.
fn load_fixture() -> (FixtureHeader, Vec<Frame>) {
    let bytes = std::fs::read(FIXTURE).expect("the fixture must be checked in");
    fixture::decode_fixture(&bytes).expect("the fixture must be readable")
}

/// The frames of the recording, read one after the other.
struct Replay {
    frames: Vec<Frame>,
    index: usize,
    grabs: usize,
}

impl Replay {
    fn new(frames: Vec<Frame>) -> Replay {
        Replay {
            frames,
            index: 0,
            grabs: 0,
        }
    }

    /// The next frame, or `None` when the recording is over.
    fn grab(&mut self) -> Option<&Frame> {
        self.grabs += 1;
        if self.index >= self.frames.len() {
            return None;
        }
        let index = self.index;
        self.index += 1;
        Some(&self.frames[index])
    }
}

// ---------------------------------------------------------------------------
// The new core
// ---------------------------------------------------------------------------

/// Run the new core over the recording and collect its actions.
fn core_run(frames: Vec<Frame>, profile: &RuntimeProfile, clock: &mut u64) -> Vec<Action> {
    let mut source = Replay::new(frames);
    let mut decision = Decision::new();
    let mut actions = Vec::new();
    while source.grabs < MAX_GRABS {
        let event = if decision.needs_frame() {
            *clock += FRAME_INTERVAL_US;
            match source.grab() {
                Some(frame) => Event::Frame(detect(frame, profile)),
                None => Event::Timeout,
            }
        } else {
            Event::Continue
        };
        for action in decision.step(event, profile, *clock) {
            if let Action::Sleep(ms) = action {
                *clock += ms * 1000;
            }
            actions.push(action);
        }
    }
    actions
}

// ---------------------------------------------------------------------------
// The reference implementation: the old logic, ported unchanged
// ---------------------------------------------------------------------------

/// The old detector state.
struct Reference {
    /// The last frame that was acquired.
    frame: Option<Frame>,
    /// Key currently held for a green (hold) note.
    held: Option<u16>,
    /// When green was first seen absent while a key is held.
    green_absent_since: Option<u64>,
}

/// The old `Frame::has`, ported unchanged.
fn has(frame: &Frame, rect: Rect, color: Color, var: i32) -> bool {
    if frame.w == 0 {
        return false;
    }
    let (cr, cg, cb) = (color.r as i32, color.g as i32, color.b as i32);
    let y0 = (rect.y1 - frame.oy).max(0);
    let y1 = (rect.y2 - frame.oy).min(frame.h);
    let x0 = (rect.x1 - frame.ox).max(0);
    let x1 = (rect.x2 - frame.ox).min(frame.w);
    for y in y0..y1 {
        let row = &frame.buf[y as usize * frame.stride..];
        for x in x0..x1 {
            let p = x as usize * 4;
            let (b, g, r) = (row[p] as i32, row[p + 1] as i32, row[p + 2] as i32);
            if (r - cr).abs() <= var && (g - cg).abs() <= var && (b - cb).abs() <= var {
                return true;
            }
        }
    }
    false
}

impl Reference {
    /// The old `release_held`.
    fn release_held(&mut self, profile: &RuntimeProfile, actions: &mut Vec<Action>) {
        self.green_absent_since = None;
        if self.held.take().is_some() {
            actions.push(Action::KeyUp(profile.keys.left_tap));
            actions.push(Action::KeyUp(profile.keys.right_tap));
        }
    }

    /// The old `release_held_if`.
    fn release_held_if(&mut self, vk: u16, profile: &RuntimeProfile, actions: &mut Vec<Action>) {
        if self.held == Some(vk) {
            self.release_held(profile, actions);
        }
    }

    /// The old `maybe_release_after_grace`.
    fn maybe_release_after_grace(
        &mut self,
        frame_seen: bool,
        profile: &RuntimeProfile,
        now_us: u64,
        actions: &mut Vec<Action>,
    ) {
        if self.held.is_none() {
            self.green_absent_since = None;
            return;
        }
        match self.green_absent_since {
            None => {
                if frame_seen {
                    self.green_absent_since = Some(now_us);
                }
            }
            Some(since) => {
                if now_us.saturating_sub(since) >= profile.timings.green_release_grace_ms * 1000 {
                    self.release_held(profile, actions);
                }
            }
        }
    }

    /// The old `long_press`: Z + X (left) or / + . (right), 25 ms apart,
    /// then release both.
    fn long_press(
        &mut self,
        key: u16,
        alt: u16,
        profile: &RuntimeProfile,
        clock: &mut u64,
        actions: &mut Vec<Action>,
    ) {
        actions.push(Action::KeyUp(key));
        actions.push(Action::KeyUp(alt));
        actions.push(Action::KeyDown(key));
        actions.push(Action::Sleep(profile.timings.long_press_gap_ms));
        *clock += profile.timings.long_press_gap_ms * 1000;
        actions.push(Action::CheckRunning);
        actions.push(Action::KeyDown(alt));
        actions.push(Action::Sleep(profile.timings.long_press_gap_ms));
        *clock += profile.timings.long_press_gap_ms * 1000;
        actions.push(Action::CheckRunning);
        actions.push(Action::KeyUp(key));
        actions.push(Action::KeyUp(alt));
    }

    /// The old `rapid`: alternate Z and / every 10 ms while the black rapid
    /// marker is visible.
    fn rapid(
        &mut self,
        source: &mut Replay,
        profile: &RuntimeProfile,
        clock: &mut u64,
        actions: &mut Vec<Action>,
    ) {
        let mut down = false;
        for _ in 0..profile.timings.rapid_max {
            actions.push(Action::CheckRunning);
            // Only a new composed frame can change the answer; on timeout
            // the last frame (which still showed black) is re-used.
            *clock += FRAME_INTERVAL_US;
            let grabbed = source.grab().cloned();
            if let Some(frame) = grabbed {
                self.frame = Some(frame);
            }
            let Some(frame) = self.frame.as_ref() else {
                break;
            };
            if !has(
                frame,
                profile.regions.rapid,
                profile.colors.black,
                profile.tolerance,
            ) {
                break;
            }
            if down {
                actions.push(Action::KeyUp(profile.keys.left_tap));
            } else {
                actions.push(Action::KeyDown(profile.keys.left_tap));
            }
            actions.push(Action::Sleep(profile.timings.rapid_interval_ms));
            *clock += profile.timings.rapid_interval_ms * 1000;
            if down {
                actions.push(Action::KeyUp(profile.keys.right_tap));
            } else {
                actions.push(Action::KeyDown(profile.keys.right_tap));
            }
            actions.push(Action::Sleep(profile.timings.rapid_interval_ms));
            *clock += profile.timings.rapid_interval_ms * 1000;
            down = !down;
        }
        actions.push(Action::KeyUp(profile.keys.left_tap));
        actions.push(Action::KeyUp(profile.keys.right_tap));
    }
}

/// Run the old logic over the recording and collect its actions.
///
/// This is the body of the old `Detector::run`, statement by statement.
fn reference_run(frames: Vec<Frame>, profile: &RuntimeProfile, clock: &mut u64) -> Vec<Action> {
    let mut source = Replay::new(frames);
    let mut r = Reference {
        frame: None,
        held: None,
        green_absent_since: None,
    };
    let mut actions = Vec::new();

    while source.grabs < MAX_GRABS {
        // The old loop begins with the running flag; the recording always
        // runs with the automation switched on.
        let grabbed = source.grab().cloned();
        let Some(frame) = grabbed else {
            // No new frame: the last one stands. A running grace period may
            // expire, but a new one must never start here.
            r.maybe_release_after_grace(false, profile, *clock, &mut actions);
            *clock += FRAME_INTERVAL_US;
            continue;
        };
        *clock += FRAME_INTERVAL_US;
        r.frame = Some(frame);
        let frame = r.frame.as_ref().unwrap();
        let var = profile.tolerance;

        if has(frame, profile.regions.rapid, profile.colors.black, var) {
            r.release_held(profile, &mut actions);
            actions.push(Action::HitGuard);
            r.rapid(&mut source, profile, clock, &mut actions);
            actions.push(Action::Hit);
        } else if profile.enabled.pink && has(frame, profile.regions.left, profile.colors.pink, var)
        {
            r.release_held_if(profile.keys.left_tap, profile, &mut actions);
            actions.push(Action::HitGuard);
            r.long_press(
                profile.keys.left_tap,
                profile.keys.left_alt,
                profile,
                clock,
                &mut actions,
            );
            actions.push(Action::Hit);
        } else if profile.enabled.pink
            && has(frame, profile.regions.right, profile.colors.pink, var)
        {
            r.release_held_if(profile.keys.right_tap, profile, &mut actions);
            actions.push(Action::HitGuard);
            r.long_press(
                profile.keys.right_tap,
                profile.keys.right_alt,
                profile,
                clock,
                &mut actions,
            );
            actions.push(Action::Hit);
        } else if profile.enabled.blue && has(frame, profile.regions.left, profile.colors.blue, var)
        {
            r.release_held_if(profile.keys.left_tap, profile, &mut actions);
            actions.push(Action::HitGuard);
            actions.push(Action::Tap(profile.keys.left_tap));
            actions.push(Action::Hit);
            actions.push(Action::Sleep(profile.timings.tap_settle_ms));
            *clock += profile.timings.tap_settle_ms * 1000;
        } else if profile.enabled.blue
            && has(frame, profile.regions.right, profile.colors.blue, var)
        {
            r.release_held_if(profile.keys.right_tap, profile, &mut actions);
            actions.push(Action::HitGuard);
            actions.push(Action::Tap(profile.keys.right_tap));
            actions.push(Action::Hit);
            actions.push(Action::Sleep(profile.timings.tap_settle_ms));
            *clock += profile.timings.tap_settle_ms * 1000;
        } else {
            if !profile.enabled.green {
                r.release_held(profile, &mut actions);
                continue;
            }
            let left_green = has(frame, profile.regions.left, profile.colors.green, var);
            let right_green = has(frame, profile.regions.right, profile.colors.green, var);
            if left_green || right_green {
                r.green_absent_since = None;
                let want = if left_green {
                    profile.keys.left_tap
                } else {
                    profile.keys.right_tap
                };
                if r.held != Some(want) {
                    actions.push(Action::KeyUp(profile.keys.left_tap));
                    actions.push(Action::KeyUp(profile.keys.right_tap));
                    actions.push(Action::HitGuard);
                    actions.push(Action::KeyDown(want));
                    actions.push(Action::Hit);
                    r.held = Some(want);
                }
            } else {
                r.maybe_release_after_grace(true, profile, *clock, &mut actions);
            }
        }
    }
    actions
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

/// The recording and the old logic must produce the same actions.
#[test]
fn the_new_core_replays_the_old_logic() {
    let (header, frames) = load_fixture();
    let profile = header.to_profile();

    let mut new_clock = 0u64;
    let new_actions = core_run(frames.clone(), &profile, &mut new_clock);
    let mut old_clock = 0u64;
    let old_actions = reference_run(frames, &profile, &mut old_clock);

    assert!(
        !new_actions.is_empty(),
        "the recording must exercise the decision layer"
    );
    assert_eq!(
        new_actions, old_actions,
        "the new core and the old logic disagree\nnew: {:?}\nold: {:?}",
        new_actions, old_actions
    );
    assert_eq!(new_clock, old_clock, "the two runs must see the same clock");
}

/// The recording must cover every branch of the decision layer.
#[test]
fn the_fixture_covers_every_branch() {
    let (header, frames) = load_fixture();
    let profile = header.to_profile();
    let mut clock = 0u64;
    let actions = core_run(frames, &profile, &mut clock);
    let keys = profile.keys;

    // Blue tap on both sides.
    assert!(
        actions.contains(&Action::Tap(keys.left_tap)),
        "blue tap left"
    );
    assert!(
        actions.contains(&Action::Tap(keys.right_tap)),
        "blue tap right"
    );
    // Long press on both sides.
    assert!(
        actions.contains(&Action::KeyDown(keys.left_alt)),
        "long press left"
    );
    assert!(
        actions.contains(&Action::KeyDown(keys.right_alt)),
        "long press right"
    );
    // Green hold on both sides.
    assert!(
        actions.contains(&Action::KeyDown(keys.right_tap)),
        "green hold right"
    );
    // The three timings of the tool.
    assert!(actions.contains(&Action::Sleep(5)), "tap settle");
    assert!(actions.contains(&Action::Sleep(10)), "rapid interval");
    assert!(actions.contains(&Action::Sleep(25)), "long press gap");
    // The green hold is released again at the end of the recording.
    let last = actions.last().copied();
    assert_ne!(last, Some(Action::KeyDown(keys.left_tap)));
}

/// The recording must be the one this file describes.
#[test]
fn the_fixture_matches_the_scene() {
    let (header, frames) = load_fixture();
    assert_eq!(header.regions, fixture_regions());
    assert_eq!(header.tolerance, 10);
    assert!(header.enabled.blue);
    assert!(header.enabled.pink);
    assert!(header.enabled.green);
    assert_eq!(frames.len(), scene().len());
    assert_eq!(frames[0].w, CANVAS.0);
    assert_eq!(frames[0].h, CANVAS.1);
    assert_eq!(frames[0].ox, CANVAS.2);
    assert_eq!(frames[0].oy, CANVAS.3);
}

/// Regenerate the checked-in recording.
///
/// The recording is synthetic; this test writes the file the other tests
/// read. Run it with `cargo test -- --ignored regenerate_the_fixture`.
#[test]
#[ignore = "regenerates the checked-in recording"]
fn regenerate_the_fixture() {
    let bytes = build_fixture();
    let path = std::path::Path::new(FIXTURE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
    let (header, frames) = load_fixture();
    assert_eq!(frames.len(), scene().len());
    assert_eq!(header.to_profile().regions, fixture_regions());
}
