//! Shared layout constants, timing and key-injection helpers.
//! Layout values mirror the real tool (Brown_Dust2_Settings.ini @ 1920x1080).

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_KEYBOARD, INPUT_0, KEYBDINPUT, KEYEVENTF_KEYUP, VK_OEM_2, VK_Z,
    VIRTUAL_KEY,
};

pub const VARIATION: i32 = 5;

pub const SCREEN_W: i32 = 1920;
pub const SCREEN_H: i32 = 1080;

// Detection regions (x1, y1, x2, y2) — from Brown_Dust2_Settings.ini
pub const LEFT: (i32, i32, i32, i32) = (271, 579, 509, 748);
pub const RIGHT: (i32, i32, i32, i32) = (1420, 622, 1685, 792);
pub const RAPID: (i32, i32, i32, i32) = (1374, 1057, 1566, 1071);

// Target colors (R, G, B)
pub const COLOR_BLUE: (u8, u8, u8) = (0x11, 0x6A, 0xF6);
pub const COLOR_PINK: (u8, u8, u8) = (0xE5, 0x31, 0x72);
pub const COLOR_GREEN: (u8, u8, u8) = (0x5A, 0xC6, 0x94);
pub const COLOR_BLACK: (u8, u8, u8) = (0x00, 0x00, 0x07);

pub const T_LEFT_BLUE: usize = 0;
pub const T_RIGHT_BLUE: usize = 1;
pub const T_LEFT_PINK: usize = 2;
pub const T_RIGHT_PINK: usize = 3;
pub const T_LEFT_GREEN: usize = 4;
pub const T_RIGHT_GREEN: usize = 5;
pub const T_RAPID_BLACK: usize = 6;

// Scan priority mirrors StartMainLoop: rapid -> pink L/R -> blue L/R -> green L/R
pub const SCAN_ORDER: [usize; 7] = [
    T_RAPID_BLACK, T_LEFT_PINK, T_RIGHT_PINK, T_LEFT_BLUE, T_RIGHT_BLUE, T_LEFT_GREEN, T_RIGHT_GREEN,
];

pub fn region(stim: usize) -> (i32, i32, i32, i32) {
    match stim {
        T_LEFT_BLUE | T_LEFT_PINK | T_LEFT_GREEN => LEFT,
        T_RIGHT_BLUE | T_RIGHT_PINK | T_RIGHT_GREEN => RIGHT,
        _ => RAPID,
    }
}

pub fn region_id(stim: usize) -> usize {
    match stim {
        T_LEFT_BLUE | T_LEFT_PINK | T_LEFT_GREEN => 0,
        T_RIGHT_BLUE | T_RIGHT_PINK | T_RIGHT_GREEN => 1,
        _ => 2,
    }
}

pub fn color(stim: usize) -> (u8, u8, u8) {
    match stim {
        T_LEFT_BLUE | T_RIGHT_BLUE => COLOR_BLUE,
        T_LEFT_PINK | T_RIGHT_PINK => COLOR_PINK,
        T_LEFT_GREEN | T_RIGHT_GREEN => COLOR_GREEN,
        _ => COLOR_BLACK,
    }
}

pub fn key_vk(stim: usize) -> u16 {
    match stim {
        T_RIGHT_BLUE | T_RIGHT_PINK | T_RIGHT_GREEN => VK_OEM_2.0,
        _ => VK_Z.0,
    }
}

// --- timing ---

pub fn qpc() -> i64 {
    let mut c = 0i64;
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
    }
    c
}

pub fn set_dpi_aware() {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetProcessDPIAware();
    }
}

pub fn qpc_freq() -> i64 {
    let mut f = 0i64;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut f);
    }
    f
}

// --- input ---

/// Sends key down + up atomically (equivalent to AHK SendInput "z").
pub fn send_key(vk: u16) {
    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: Default::default(),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let mut up = down;
    up.Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;
    unsafe {
        SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
    }
}

// --- pixel match (mirrors AHK PixelSearch per-channel variation) ---

#[allow(clippy::too_many_arguments)]
pub fn pixel_matches(
    buf: &[u8],
    stride: usize,
    w: i32,
    h: i32,
    rx1: i32,
    ry1: i32,
    rx2: i32,
    ry2: i32,
    ox: i32,
    oy: i32,
    c: (u8, u8, u8),
    var: i32,
) -> bool {
    let (cr, cg, cb) = (c.0 as i32, c.1 as i32, c.2 as i32);
    for y in (ry1 - oy)..(ry2 - oy) {
        if y < 0 || y >= h {
            continue;
        }
        let row = &buf[(y as usize) * stride..];
        for x in (rx1 - ox)..(rx2 - ox) {
            if x < 0 || x >= w {
                continue;
            }
            let p = (x as usize) * 4;
            let (b, g, r) = (row[p] as i32, row[p + 1] as i32, row[p + 2] as i32);
            if (r - cr).abs() <= var && (g - cg).abs() <= var && (b - cb).abs() <= var {
                return true;
            }
        }
    }
    false
}

// --- misc ---

/// Tiny xorshift RNG (no external deps).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

pub fn open_log(path: &str, header: &str) -> std::io::BufWriter<std::fs::File> {
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let f = std::fs::File::create(path).expect("cannot open log file");
    let mut w = std::io::BufWriter::new(f);
    use std::io::Write;
    writeln!(w, "{header}").unwrap();
    w
}
