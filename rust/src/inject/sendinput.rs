//! Key injection via SendInput — the same API the AHK version uses, so
//! the game sees identical input. Both the virtual key and the scan code
//! are sent.
//!
//! Every call reports whether Windows accepted the event: when the game
//! runs with a higher integrity level than this process, UIPI makes
//! SendInput fail silently, which the caller has to surface to the user.

use crate::inject::InputInjector;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    MAPVK_VK_TO_VSC, VIRTUAL_KEY,
};

/// The SendInput based injector.
#[derive(Debug, Default)]
pub struct SendInputInjector;

impl SendInputInjector {
    /// A new injector.
    pub fn new() -> Self {
        SendInputInjector
    }
}

impl InputInjector for SendInputInjector {
    fn key_down(&mut self, vk: u16) -> bool {
        send(vk, false)
    }

    fn key_up(&mut self, vk: u16) -> bool {
        send(vk, true)
    }
}

/// Send one key event. Returns true when Windows accepted it; false means
/// the event was blocked (UIPI) or the input queue was full.
fn send(vk: u16, up: bool) -> bool {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 },
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    sent == 1
}

/// Release every key this tool may hold (mirrors `ReleaseAllKeys`).
///
/// The UI thread needs this when the user stops the automation or closes
/// the window while the worker is busy.
pub fn release_all() {
    let mut injector = SendInputInjector::new();
    injector.release_all();
}

#[cfg(test)]
mod tests {
    use crate::core::profile::{VK_LEFT_ALT, VK_LEFT_TAP, VK_RIGHT_ALT, VK_RIGHT_TAP};
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_OEM_2, VK_OEM_PERIOD, VK_X, VK_Z};

    /// The core carries the virtual-key codes as plain numbers so that it
    /// stays free of the `windows` crate. This test makes sure the numbers
    /// are the ones Windows uses.
    #[test]
    fn profile_virtual_keys_match_windows() {
        assert_eq!(VK_LEFT_TAP, VK_Z.0, "Z");
        assert_eq!(VK_LEFT_ALT, VK_X.0, "X");
        assert_eq!(VK_RIGHT_TAP, VK_OEM_2.0, "/");
        assert_eq!(VK_RIGHT_ALT, VK_OEM_PERIOD.0, ".");
    }
}
