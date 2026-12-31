//! Thread that owns the global hotkeys (F1/F3/F4/F12) and the three
//! draggable/resizable red detection overlays. The overlays are per-pixel
//! alpha layered windows whose interior is alpha=1 (hit-testable but
//! visually transparent), so the system itself handles dragging/resizing
//! via WM_NCHITTEST (centre = caption, corners = resize handles). No
//! mouse hook is involved: a WH_MOUSE_LL hook installed from this
//! (admin-elevated) process does not reliably receive events, and
//! consuming the button-down in a broken hook also killed the native
//! corner resizing.
//!
//! Nothing in this file may panic: the window procedures run on the
//! `extern "system"` side, where a panic aborts the process without
//! unwinding — the keys would stay down. So there is no `unwrap` here,
//! every failure is reported to the diagnostics layer, and the window
//! procedures catch a panic as a last resort.
//!
//! The thread owns the hotkey registry and the overlay windows. It talks
//! to the rest of the tool through the actions (the commands) and the
//! event stream (the events); it reads nothing but its own state.

use crate::actions::Actions;
use crate::engine::events::{Event, HotkeyInfo};
use crate::error::{AppError, HotkeyError};
use crate::settings::model::HotkeyAction;
use std::cell::RefCell;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const MSG_TOGGLE_OVERLAYS: u32 = WM_APP + 1;
pub const MSG_SYNC_OVERLAYS: u32 = WM_APP + 2;

const CORNER: i32 = 18; // resize handle size
const LABEL_KEYS: [&str; 3] = ["left_button", "right_button", "rapid_hit"];

/// The platform thread of the tool.
///
/// The handle of the message window lives here, so the interface can ask
/// the platform thread to do something without knowing anything about it.
pub struct Platform {
    /// The message window of the platform thread.
    hwnd: AtomicI64,
}

impl Platform {
    /// The platform of a tool that has not started its thread yet.
    pub fn new() -> Arc<Platform> {
        Arc::new(Platform {
            hwnd: AtomicI64::new(0),
        })
    }

    /// Ask the platform thread to run a message (thread-safe).
    pub fn post(&self, msg: u32) {
        let hwnd = self.hwnd.load(Ordering::Acquire);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd as *mut core::ffi::c_void),
                    msg,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

thread_local! {
    static ACTIONS: RefCell<Option<Arc<Actions>>> = const { RefCell::new(None) };
    static OVERLAYS: RefCell<[Option<HWND>; 3]> = const { RefCell::new([None; 3]) };
    static ULW_UPDATING: RefCell<bool> = const { RefCell::new(false) };
    /// The action of every registered hotkey, by its id.
    static HOTKEY_ACTIONS: RefCell<Vec<HotkeyAction>> = const { RefCell::new(Vec::new()) };
    /// Whether the overlays are on screen.
    static OVERLAY_VISIBLE: RefCell<bool> = const { RefCell::new(false) };
}

/// Run a function with the actions.
///
/// The actions are not there yet while the thread starts up, so the result
/// is optional: nothing may assume it is there.
fn with_actions<R>(f: impl FnOnce(&Arc<Actions>) -> R) -> Option<R> {
    ACTIONS.with(|a| a.borrow().as_ref().map(f))
}

/// The instance handle of this program.
fn module_handle() -> Option<HINSTANCE> {
    unsafe { GetModuleHandleW(None).ok() }.map(|h| HINSTANCE(h.0))
}

/// Start the platform thread.
pub fn start(platform: Arc<Platform>, actions: Arc<Actions>) {
    let reporter = actions.clone();
    let spawned = std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(move || unsafe { thread_main(platform, actions) });
    if let Err(e) = spawned {
        // Without the thread there are no hotkeys and no overlays, but the
        // tool still runs.
        reporter.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
            reason: e.to_string(),
        }));
    }
}

unsafe fn thread_main(platform: Arc<Platform>, actions: Arc<Actions>) {
    ACTIONS.with(|a| *a.borrow_mut() = Some(actions.clone()));
    let Some(hinst) = module_handle() else {
        actions.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
            reason: "the module handle could not be read".into(),
        }));
        return;
    };

    let hotkeys: Vec<u16> = "BD2Hotkeys\0".encode_utf16().collect();
    if RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(hotkey_proc),
        hInstance: hinst,
        lpszClassName: PCWSTR(hotkeys.as_ptr()),
        ..Default::default()
    }) == 0
    {
        actions.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
            reason: "the window class could not be registered".into(),
        }));
        return;
    }
    let overlay: Vec<u16> = "BD2Overlay\0".encode_utf16().collect();
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(overlay_proc),
        hInstance: hinst,
        lpszClassName: PCWSTR(overlay.as_ptr()),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    });

    // Message-only window: receives WM_HOTKEY and our WM_APP messages.
    let hwnd = match CreateWindowExW(
        WINDOW_EX_STYLE(0),
        PCWSTR(hotkeys.as_ptr()),
        w!("BD2"),
        WS_OVERLAPPED,
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        None,
        hinst,
        None,
    ) {
        Ok(hwnd) => hwnd,
        Err(e) => {
            actions.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
                reason: e.to_string(),
            }));
            return;
        }
    };
    platform
        .hwnd
        .store(hwnd.0 as isize as i64, Ordering::Release);

    // The hotkeys come from the settings: every action has a small list
    // of keys to pick from and may be switched off completely.
    let mods = HOT_KEY_MODIFIERS(MOD_NOREPEAT.0);
    let mut infos: Vec<HotkeyInfo> = Vec::new();
    let mut hotkey_actions: Vec<HotkeyAction> = Vec::new();
    for (action, candidate) in actions.settings.hotkey_plan() {
        let id = hotkey_actions.len() as i32 + 1;
        let name = candidate.key.as_str();
        let info = match RegisterHotKey(hwnd, id, mods, candidate.vk) {
            Ok(()) => HotkeyInfo {
                key: candidate.key.clone(),
                ok: true,
                error: None,
                enabled: true,
            },
            Err(e) => {
                let code = e.code().0 as u32;
                let text = format!("0x{code:08X}");
                let message = {
                    let lg = actions.lang.get();
                    lg.format(
                        "tooltip_hotkey_failed",
                        &[("key", name), ("error", text.as_str())],
                    )
                };
                actions
                    .diag
                    .publish(Event::hotkey_failed(name.to_string(), message));
                // The diagnostics know why the key could not be taken: the
                // typed error names the case.
                let error = if code == 0x8007_0581 {
                    AppError::Hotkey(HotkeyError::AlreadyRegistered {
                        key: name.to_string(),
                    })
                } else {
                    AppError::Hotkey(HotkeyError::AccessDenied {
                        key: name.to_string(),
                        code,
                    })
                };
                let (failure, advice) = {
                    let lg = actions.lang.get();
                    error.texts(&lg)
                };
                actions.diag.note_error(failure, Some(advice));
                HotkeyInfo {
                    key: candidate.key.clone(),
                    ok: false,
                    error: Some(text),
                    enabled: true,
                }
            }
        };
        hotkey_actions.push(action);
        infos.push(info);
    }
    // The actions that are switched off are shown as such, so the user
    // sees that the key does nothing on purpose.
    for action in HotkeyAction::ALL {
        if hotkey_actions.contains(&action) {
            continue;
        }
        let key = {
            let settings = actions.settings.current();
            settings
                .hotkey(action)
                .and_then(|b| b.selected_candidate())
                .map(|c| c.key.clone())
                .unwrap_or_default()
        };
        infos.push(HotkeyInfo {
            key,
            ok: false,
            error: None,
            enabled: false,
        });
    }
    HOTKEY_ACTIONS.with(|a| *a.borrow_mut() = hotkey_actions.clone());
    // The result is shown in the UI (and as a toast when a hotkey is
    // missing): a release build has no console, so the event stream is
    // the only way out.
    {
        let failed: Vec<HotkeyInfo> = infos.iter().filter(|i| !i.ok).cloned().collect();
        actions.diag.publish(Event::hotkeys(infos));
        if !failed.is_empty() {
            let msg = {
                let lg = actions.lang.get();
                failed
                    .iter()
                    .map(|i| {
                        lg.format(
                            "tooltip_hotkey_failed",
                            &[
                                ("key", i.key.as_str()),
                                ("error", i.error.as_deref().unwrap_or("")),
                            ],
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            actions.diag.publish(Event::toast(msg));
        }
    }

    // The low-level keyboard hook is the player layer of the human/tool
    // collaboration: it only observes physical key transitions (injected
    // events are filtered inside the callback) and never swallows a key.
    // A failure degrades to the pre-collaboration behaviour.
    let keyboard_hook = install_keyboard_hook(&actions, hinst);
    // Seed only with a live hook: without event updates a seeded key could
    // stay "down" forever and wrongly suppress its releases.
    if keyboard_hook.is_some() {
        seed_physical_keys(&actions);
    }

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if let Some(hook) = keyboard_hook {
        let _ = UnhookWindowsHookEx(hook);
    }
    for id in 1..=hotkey_actions.len() {
        let _ = UnregisterHotKey(hwnd, id as i32);
    }
}

/// Install the observing low-level keyboard hook.
///
/// Returns `None` when Windows refuses the hook; collaboration then falls
/// back to the legacy behaviour (the ledger sees no physical state).
unsafe fn install_keyboard_hook(actions: &Arc<Actions>, hinst: HINSTANCE) -> Option<HHOOK> {
    // Low-level hooks do not inject a DLL, but Windows still wants the
    // module handle that contains the hook procedure (the running exe).
    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hinst, 0) {
        Ok(hook) => Some(hook),
        Err(e) => {
            actions.diag.publish(Event::error(
                format!("the keyboard observer hook could not be installed: {e}"),
                String::new(),
                "keyboard_hook_failed",
            ));
            None
        }
    }
}

/// Seed the physical key state from the asynchronous key state.
///
/// The startup `release_all` has already swept stale injected keys before
/// the platform thread starts, so a key reported down here is a real
/// physical hold. The hook keeps the state current afterwards.
fn seed_physical_keys(actions: &Actions) {
    let Some(human) = actions.ledger.human() else {
        return;
    };
    let tracked: Vec<u16> = human.tracked_keys().to_vec();
    let keys: Vec<u16> = if tracked.is_empty() {
        (0..256u16).collect()
    } else {
        tracked
    };
    for vk in keys {
        let state = unsafe { GetAsyncKeyState(vk as i32) };
        if (state as u16 & 0x8000) != 0 {
            human.seed(vk, true);
        }
    }
}

/// The low-level keyboard hook callback.
///
/// It must stay O(1), never block and always call `CallNextHookEx`: the
/// tool observes the keyboard for the collaboration arbitration but never
/// consumes a key.
unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            observe_keyboard_event(wparam, lparam);
        }));
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}

/// Record one physical key transition into the player layer.
unsafe fn observe_keyboard_event(wparam: WPARAM, lparam: LPARAM) {
    let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    // Events the tool itself injected carry this flag: they must not be
    // mistaken for the player pressing a key.
    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        return;
    }
    let is_down = match wparam.0 as u32 {
        WM_KEYDOWN | WM_SYSKEYDOWN => true,
        WM_KEYUP | WM_SYSKEYUP => false,
        _ => return,
    };
    let vk = kb.vkCode as u16;
    let _ = with_actions(|a| {
        let Some(human) = a.ledger.human() else {
            return;
        };
        human.record(vk, is_down);
        if !is_down {
            // The physical up already moved the merged key state; drop a
            // stale tool claim for the same key so the diagnostics and the
            // next arbitration start from the truth.
            a.ledger.note_physical_up(vk);
        }
    });
}

/// The window procedure of the message window.
///
/// The body runs inside `catch_unwind`: a panic that crosses the
/// `extern "system"` boundary ends the process without unwinding, so the
/// keys would stay down. The panic hook releases them; here the failure is
/// recorded and the message is passed on.
unsafe extern "system" fn hotkey_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        hotkey_proc_inner(hwnd, msg, wp, lp)
    }));
    match result {
        Ok(value) => value,
        Err(_) => {
            record_window_failure("the hotkey window procedure failed");
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
    }
}

/// The body of the message window procedure.
unsafe fn hotkey_proc_inner(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            let _ = with_actions(|a| {
                let action =
                    HOTKEY_ACTIONS.with(|a| a.borrow().get(wp.0.saturating_sub(1)).copied());
                match action {
                    Some(HotkeyAction::RestoreDefaults) => a.restore_defaults(),
                    Some(HotkeyAction::ToggleOverlay) => toggle_overlays(a),
                    Some(HotkeyAction::ToggleAutomation) => a.toggle_automation(),
                    Some(HotkeyAction::Exit) => a.safe_exit(),
                    None => {}
                }
            });
            LRESULT(0)
        }
        MSG_TOGGLE_OVERLAYS => {
            let _ = with_actions(toggle_overlays);
            LRESULT(0)
        }
        MSG_SYNC_OVERLAYS => {
            sync_overlays();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// The window procedure of the overlay windows.
unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        overlay_proc_inner(hwnd, msg, wp, lp)
    }));
    match result {
        Ok(value) => value,
        Err(_) => {
            record_window_failure("the overlay window procedure failed");
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
    }
}

/// The body of the overlay window procedure.
unsafe fn overlay_proc_inner(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wp.0 != 0 {
                // No non-client area: make the client rect the whole window.
                // Returning 0 without doing this leaves a thick-frame area
                // that ghosts at old positions when the window is resized.
                let params = lp.0 as *mut NCCALCSIZE_PARAMS;
                (*params).rgrc[0] = (*params).rgrc[1];
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            let x = (lp.0 & 0xFFFF) as u16 as i16 as i32 - rc.left;
            let y = ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as i32 - rc.top;
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            let corner = |cx: bool, cy: bool| cx && cy;
            let hit = if corner(x < CORNER, y < CORNER) {
                HTTOPLEFT
            } else if corner(x >= w - CORNER, y < CORNER) {
                HTTOPRIGHT
            } else if corner(x < CORNER, y >= h - CORNER) {
                HTBOTTOMLEFT
            } else if corner(x >= w - CORNER, y >= h - CORNER) {
                HTBOTTOMRIGHT
            } else {
                // centre area shrinks for tiny regions (the rapid strip is ~14px tall)
                let mx = 15.min(((w - 20) / 2).max(0));
                let my = 15.min(((h - 20) / 2).max(0));
                if x >= mx && y >= my && x < w - mx && y < h - my {
                    HTCAPTION
                } else if x < CORNER {
                    HTLEFT
                } else if x >= w - CORNER {
                    HTRIGHT
                } else if y < CORNER {
                    HTTOP
                } else if y >= h - CORNER {
                    HTBOTTOM
                } else {
                    HTBORDER
                }
            };
            LRESULT(hit as isize)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            update_layered_overlay(hwnd);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let info = lp.0 as *mut MINMAXINFO;
            // Low floor: the rapid strip is only ~14px tall by default, and this
            // also clamps programmatic SetWindowPos, so it must not exceed that.
            (*info).ptMinTrackSize = POINT { x: 10, y: 10 };
            LRESULT(0)
        }
        WM_WINDOWPOSCHANGED => {
            // live: the detector reads the settings every frame, so the box follows the drag
            commit_rect(hwnd, false);
            // Layered content is bound to the pixel size: repaint the whole
            // bitmap on every move/resize step (this also prevents stale
            // border ghosts inside an enlarged window).
            update_layered_overlay(hwnd);
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            commit_rect(hwnd, true);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Record a failure of the window layer in the diagnostics.
fn record_window_failure(detail: &str) {
    if let Some(actions) = with_actions(|a| a.clone()) {
        actions.diag.publish(Event::error(
            detail.to_string(),
            String::new(),
            "window_failure",
        ));
    }
}

/// Show or hide the overlays.
fn toggle_overlays(actions: &Arc<Actions>) {
    let show = !OVERLAY_VISIBLE.with(|v| *v.borrow());
    OVERLAY_VISIBLE.with(|v| *v.borrow_mut() = show);
    if !show {
        OVERLAYS.with(|o| {
            for slot in o.borrow_mut().iter_mut() {
                if let Some(h) = slot.take() {
                    unsafe {
                        let _ = DestroyWindow(h);
                    }
                }
            }
        });
        if !actions.settings.save() {
            actions.toast("tooltip_settings_save_fail");
        }
    } else {
        sync_overlays();
    }
    let key = if show {
        "tooltip_overlay_show"
    } else {
        "tooltip_overlay_hide"
    };
    let text = actions.lang.get().get(key).to_string();
    actions.diag.publish(Event::toast(text));
}

/// Create missing overlays and move all three to the current settings rects.
fn sync_overlays() {
    let Some(actions) = with_actions(|a| a.clone()) else {
        return;
    };
    if !OVERLAY_VISIBLE.with(|v| *v.borrow()) {
        return;
    }
    // The regions of the settings, resolved for the screen in front of
    // the user: the overlay shows the very same pixels the detector reads.
    let rects = {
        let regions = actions.settings.regions();
        [regions.left, regions.right, regions.rapid]
    };
    OVERLAYS.with(|o| {
        for (i, slot) in o.borrow_mut().iter_mut().enumerate() {
            if slot.is_none() {
                *slot = unsafe { create_overlay(i) };
                if slot.is_none() {
                    actions.diag.publish(Event::error(
                        "the detection overlay could not be created".to_string(),
                        String::new(),
                        "overlay_failed",
                    ));
                }
            }
            let Some(h) = *slot else {
                continue;
            };
            let r = rects[i];
            unsafe {
                let _ = SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    r.x1,
                    r.y1,
                    r.width(),
                    r.height(),
                    SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                let _ = InvalidateRect(h, None, false);
            }
        }
    });
}

/// Create one overlay window.
unsafe fn create_overlay(which: usize) -> Option<HWND> {
    let hinst = module_handle()?;
    let class: Vec<u16> = "BD2Overlay\0".encode_utf16().collect();
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        PCWSTR(class.as_ptr()),
        w!("BD2 overlay"),
        WS_POPUP | WS_THICKFRAME,
        0,
        0,
        100,
        100,
        None,
        None,
        hinst,
        None,
    )
    .ok()?;
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, which as isize);
    // Per-pixel alpha comes from UpdateLayeredWindow (see
    // update_layered_overlay); no colour key is set, so the interior
    // (alpha=1) stays hit-testable for WM_NCHITTEST dragging.
    Some(hwnd)
}

/// Store the overlay's on-screen rect into settings; save when the drag ends.
fn commit_rect(hwnd: HWND, save: bool) {
    let which = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as usize;
    let mut rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rc);
    }
    let rect = crate::core::geometry::Rect::new(rc.left, rc.top, rc.right, rc.bottom);
    let Some(actions) = with_actions(|a| a.clone()) else {
        return;
    };
    {
        // The pixels of the window become fractions of the screen, so the
        // region keeps its place when the resolution changes.
        let display = actions.settings.display();
        let norm =
            crate::settings::model::NormRect::from_pixels(rect, display.width, display.height);
        actions.update_settings(|settings| {
            if let Some(profile) = settings.active_mut() {
                match which {
                    0 => profile.regions.left = norm,
                    1 => profile.regions.right = norm,
                    _ => profile.regions.rapid = norm,
                }
            }
        });
    }
    if save {
        actions.save_settings();
        let msg = {
            let lg = actions.lang.get();
            let key = if which == 2 {
                "rapid_hit"
            } else if which == 0 {
                "left_button"
            } else {
                "right_button"
            };
            lg.get("tooltip_position_updated")
                .replace("{desc}", lg.get(key))
        };
        actions.diag.publish(Event::toast(msg));
    }
}

/// Repaint the overlay via UpdateLayeredWindow with per-pixel alpha:
/// interior alpha=1 (visually transparent, but alpha>0 keeps the pixel
/// hit-testable so WM_NCHITTEST centre/corner dragging works natively),
/// border and corners alpha=255, and the label rendered from a
/// white-on-black mask so antialiased edges become correct
/// premultiplied alpha.
unsafe fn update_layered_overlay(hwnd: HWND) {
    let busy = ULW_UPDATING.with(|u| {
        let mut b = u.borrow_mut();
        if *b {
            true
        } else {
            *b = true;
            false
        }
    });
    if busy {
        return;
    }
    update_layered_overlay_inner(hwnd);
    ULW_UPDATING.with(|u| *u.borrow_mut() = false);
}

/// A DIB section the overlay can paint into.
unsafe fn dib_section(dc: HDC, w: i32, h: i32) -> Option<(HBITMAP, *mut u8)> {
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h; // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0).ok()?;
    if bits.is_null() {
        let _ = DeleteObject(bmp);
        return None;
    }
    Some((bmp, bits as *mut u8))
}

unsafe fn update_layered_overlay_inner(hwnd: HWND) {
    // Size the bitmap from the *window* rect (client == window here thanks
    // to WM_NCCALCSIZE, but UpdateLayeredWindow would otherwise resize the
    // window to the client size on every call and fight SetWindowPos).
    let mut wrc = RECT::default();
    let _ = GetWindowRect(hwnd, &mut wrc);
    let (w, h) = (wrc.right - wrc.left, wrc.bottom - wrc.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let n = (w * h) as usize;

    let screen_dc = GetDC(HWND::default());
    let mem_dc = CreateCompatibleDC(screen_dc);
    let Some((dib, bits)) = dib_section(mem_dc, w, h) else {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(HWND::default(), screen_dc);
        record_window_failure("the overlay bitmap could not be created");
        return;
    };
    let old_dib = SelectObject(mem_dc, dib);
    let pixels = std::slice::from_raw_parts_mut(bits, n * 4);
    for px in pixels.as_chunks_mut::<4>().0.iter_mut() {
        px.copy_from_slice(&[0, 0, 0, 1]); // interior: alpha 1, invisible but hittable
    }

    // border + corners via GDI, then force those regions to alpha 255
    let fill_region =
        |dc: HDC, x0: i32, y0: i32, x1: i32, y1: i32, brush: HBRUSH, px: &mut [u8]| {
            let _ = FillRect(
                dc,
                &RECT {
                    left: x0,
                    top: y0,
                    right: x1,
                    bottom: y1,
                },
                brush,
            );
            for y in y0.max(0)..y1.min(h) {
                for x in x0.max(0)..x1.min(h) {
                    px[((y * w + x) as usize) * 4 + 3] = 255;
                }
            }
        };
    let red = CreateSolidBrush(COLORREF(0x0000FF));
    for r in [
        (0, 0, w, 3),
        (0, h - 3, w, h),
        (0, 0, 3, h),
        (w - 3, 0, w, h),
    ] {
        fill_region(mem_dc, r.0, r.1, r.2, r.3, red, pixels);
    }
    let _ = DeleteObject(red);
    let yellow = CreateSolidBrush(COLORREF(0x00FFFF));
    for r in [
        (0, 0, 15, 15),
        (w - 15, 0, w, 15),
        (0, h - 15, 15, h),
        (w - 15, h - 15, w, h),
    ] {
        fill_region(mem_dc, r.0, r.1, r.2, r.3, yellow, pixels);
    }
    let _ = DeleteObject(yellow);

    // centred label (lime) drawn into a mask, then composited premultiplied
    let which = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize;
    let label_key = LABEL_KEYS.get(which).copied().unwrap_or("");
    let label = with_actions(|a| a.lang.get().get(label_key).to_string());
    if let Some(text) = label {
        if !text.is_empty() {
            let mask_dc = CreateCompatibleDC(screen_dc);
            let Some((mask_dib, mask_bits)) = dib_section(mask_dc, w, h) else {
                let _ = DeleteDC(mask_dc);
                let _ = DeleteDC(mem_dc);
                let _ = DeleteObject(dib);
                let _ = ReleaseDC(HWND::default(), screen_dc);
                return;
            };
            let old_mask = SelectObject(mask_dc, mask_dib);
            let black = CreateSolidBrush(COLORREF(0x000000));
            let _ = FillRect(
                mask_dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
                black,
            );
            let _ = DeleteObject(black);
            SetBkMode(mask_dc, TRANSPARENT);
            SetTextColor(mask_dc, COLORREF(0xFFFFFF));
            let old_font = SelectObject(mask_dc, GetStockObject(DEFAULT_GUI_FONT));
            let mut wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let mut trc = RECT {
                left: 0,
                top: h / 2 - 9,
                right: w,
                bottom: h / 2 + 9,
            };
            let _ = DrawTextW(
                mask_dc,
                &mut wide,
                &mut trc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(mask_dc, old_font);
            let mask = std::slice::from_raw_parts(mask_bits, n * 4);
            for i in 0..n {
                let cov = mask[i * 4 + 2]; // R channel of white-on-black == coverage
                if cov > 0 {
                    let p = &mut pixels[i * 4..i * 4 + 4];
                    p[0] = 0;
                    p[1] = cov;
                    p[2] = 0;
                    p[3] = cov;
                }
            }
            SelectObject(mask_dc, old_mask);
            let _ = DeleteObject(mask_dib);
            let _ = DeleteDC(mask_dc);
        }
    }

    let pos = POINT {
        x: wrc.left,
        y: wrc.top,
    };
    let size = SIZE { cx: w, cy: h };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let src_pt = POINT { x: 0, y: 0 };
    let _ = UpdateLayeredWindow(
        hwnd,
        screen_dc,
        Some(&pos),
        Some(&size),
        mem_dc,
        Some(&src_pt),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    SelectObject(mem_dc, old_dib);
    let _ = DeleteObject(dib);
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(HWND::default(), screen_dc);
}
