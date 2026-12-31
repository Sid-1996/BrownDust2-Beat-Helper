//! Starting the tool again with administrator rights.
//!
//! Windows refuses synthetic input to a program that runs with a lower
//! integrity than the game (UIPI). Only the user may decide to give the
//! tool more rights, so this is a button and never an automatic step:
//! the program does not elevate itself at startup.

use std::os::windows::ffi::OsStrExt;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Start the tool again as administrator.
///
/// The user gets the usual question of Windows; nothing happens without
/// their answer.
pub fn restart_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let result = unsafe {
        ShellExecuteW(
            HWND::default(),
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "the elevated instance could not be started ({})",
            result.0 as isize
        ))
    }
}
