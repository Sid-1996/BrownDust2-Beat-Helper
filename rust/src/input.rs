//! Key injection via SendInput — the same API the AHK version uses, so the
//! game sees identical input. Both the virtual key and scan code are sent.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    MAPVK_VK_TO_VSC, VK_OEM_2, VK_OEM_PERIOD, VK_X, VK_Z, VIRTUAL_KEY,
};

pub const VK_LEFT_KEY: u16 = VK_Z.0; // left button: Z
pub const VK_LEFT_ALT: u16 = VK_X.0; // left long-press pair: Z + X
pub const VK_RIGHT_KEY: u16 = VK_OEM_2.0; // right button: /
pub const VK_RIGHT_ALT: u16 = VK_OEM_PERIOD.0; // right long-press pair: / + .

fn send(vk: u16, up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 },
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn key_down(vk: u16) {
    send(vk, false);
}
pub fn key_up(vk: u16) {
    send(vk, true);
}
pub fn tap(vk: u16) {
    key_down(vk);
    key_up(vk);
}

/// Release every key this tool may hold (mirrors `ReleaseAllKeys`).
pub fn release_all() {
    for vk in [VK_LEFT_KEY, VK_RIGHT_KEY, VK_LEFT_ALT, VK_RIGHT_ALT] {
        key_up(vk);
    }
}
