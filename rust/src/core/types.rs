//! Plain data types of the detection and decision layers.

/// Which of the three detection regions an observation belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RegionId {
    /// The left lane (`[LeftButton]` in the settings file).
    Left,
    /// The right lane (`[RightButton]`).
    Right,
    /// The rapid-hit marker row (`[RapidHit]`).
    Rapid,
}

/// The four colours the detector looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorKind {
    Blue,
    Pink,
    Green,
    Black,
}

/// What a colour means for the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// A blue note: one short tap.
    Tap,
    /// A pink note: a long press (two keys, held 25 ms apart).
    LongPress,
    /// A green note: hold the key while the colour is visible.
    Hold,
    /// The black marker: the rapid-hit sequence.
    Rapid,
}

impl ColorKind {
    /// The note a colour produces.
    pub fn note_kind(self) -> NoteKind {
        match self {
            ColorKind::Blue => NoteKind::Tap,
            ColorKind::Pink => NoteKind::LongPress,
            ColorKind::Green => NoteKind::Hold,
            ColorKind::Black => NoteKind::Rapid,
        }
    }
}

/// One colour probe: "was `<color>` visible inside `<region>`?"
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    pub region: RegionId,
    pub color: ColorKind,
    /// What the colour means for the game (a colour maps to one note kind).
    pub note: NoteKind,
    pub present: bool,
}

/// Every probe of a single frame, in the order `detect` produces them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observations {
    /// Black marker in the rapid row.
    pub rapid_black: bool,
    pub left_pink: bool,
    pub right_pink: bool,
    pub left_blue: bool,
    pub right_blue: bool,
    pub left_green: bool,
    pub right_green: bool,
}

impl Observations {
    /// Collapse the observation list of a frame into the compact form the
    /// decision state machine works with.
    ///
    /// Colours that are not part of the list are treated as "not seen",
    /// which is what an empty frame means.
    pub fn from_list(list: &[Observation]) -> Observations {
        let mut out = Observations::default();
        for o in list {
            if !o.present {
                continue;
            }
            match (o.region, o.color) {
                (RegionId::Rapid, ColorKind::Black) => out.rapid_black = true,
                (RegionId::Left, ColorKind::Pink) => out.left_pink = true,
                (RegionId::Right, ColorKind::Pink) => out.right_pink = true,
                (RegionId::Left, ColorKind::Blue) => out.left_blue = true,
                (RegionId::Right, ColorKind::Blue) => out.right_blue = true,
                (RegionId::Left, ColorKind::Green) => out.left_green = true,
                (RegionId::Right, ColorKind::Green) => out.right_green = true,
                _ => {}
            }
        }
        out
    }
}

/// A captured picture of the watched regions.
///
/// The pixels are the BGRA rows DXGI hands out (`stride` bytes per row).
/// `ox`/`oy` are the screen coordinates of the top-left pixel, so a
/// detection rectangle in screen pixels can be mapped onto the picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// BGRA rows, `stride` bytes per row.
    pub buf: Vec<u8>,
    /// Bytes per row of `buf`.
    pub stride: usize,
    /// Width of the picture in pixels.
    pub w: i32,
    /// Height of the picture in pixels.
    pub h: i32,
    /// Screen coordinate of the left picture column.
    pub ox: i32,
    /// Screen coordinate of the top picture row.
    pub oy: i32,
}

/// One thing the decision layer asks the engine to do.
///
/// The engine (not the core) turns these into Windows calls, which keeps
/// the core free of platform types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Press a virtual key.
    KeyDown(u16),
    /// Release a virtual key.
    KeyUp(u16),
    /// Press and release a virtual key as a single injection (AHK's tap).
    Tap(u16),
    /// Wait for the given number of milliseconds.
    Sleep(u64),
    /// Ask whether automation is still switched on.
    ///
    /// When it is off, every key is released and the remaining actions of
    /// the same batch are skipped.
    CheckRunning,
    /// Start a new hit candidate: the injections that follow decide whether
    /// the next `Hit` is counted.
    HitGuard,
    /// Count one hit for the UI counter.
    ///
    /// The hit is only counted when every injection since the last
    /// `HitGuard` was accepted by Windows.
    Hit,
}
