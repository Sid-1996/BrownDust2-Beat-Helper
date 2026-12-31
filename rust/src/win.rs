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

use crate::actions;
use crate::engine::events::{Event, EventKind};
use crate::error::{AppError, HotkeyError};
use crate::settings::model::HotkeyAction;
use crate::state::{lock, HotkeyInfo, Shared};
use std::cell::RefCell;
use std::sync::Arc;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const MSG_TOGGLE_OVERLAYS: u32 = WM_APP + 1;
pub const MSG_SYNC_OVERLAYS: u32 = WM_APP + 2;

const CORNER: i32 = 18; // resize handle size
const LABEL_KEYS: [&str; 3] = ["left_button", "right_button", "rapid_hit"];

thread_local! {
    static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
    static OVERLAYS: RefCell<[Option<HWND>; 3]> = const { RefCell::new([None; 3]) };
    static ULW_UPDATING: RefCell<bool> = const { RefCell::new(false) };
    /// The action of every registered hotkey, by its id.
    static HOTKEY_ACTIONS: RefCell<Vec<HotkeyAction>> = const { RefCell::new(Vec::new()) };
}

/// Ask the overlay thread to run a message (thread-safe).
pub fn post(s: &Shared, msg: u32) {
    let hwnd = s.win_hwnd.load(std::sync::atomic::Ordering::Acquire);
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

/// Run a function with the shared state.
///
/// The state is not there yet while the thread starts up, so the result is
/// optional: nothing may assume it is there.
fn with_shared<R>(f: impl FnOnce(&Arc<Shared>) -> R) -> Option<R> {
    SHARED.with(|s| s.borrow().as_ref().map(f))
}

/// The instance handle of this program.
fn module_handle() -> Option<HINSTANCE> {
    unsafe { GetModuleHandleW(None).ok() }.map(|h| HINSTANCE(h.0))
}

pub fn start(shared: Arc<Shared>) {
    let reporter = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(move || unsafe { thread_main(shared) });
    if let Err(e) = spawned {
        // Without the thread there are no hotkeys and no overlays, but the
        // tool still runs.
        reporter.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
            reason: e.to_string(),
        }));
    }
}

unsafe fn thread_main(shared: Arc<Shared>) {
    SHARED.with(|s| *s.borrow_mut() = Some(shared.clone()));
    let Some(hinst) = module_handle() else {
        shared.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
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
        shared.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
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
            shared.report_error(&AppError::Hotkey(HotkeyError::Unavailable {
                reason: e.to_string(),
            }));
            return;
        }
    };
    shared
        .win_hwnd
        .store(hwnd.0 as isize as i64, std::sync::atomic::Ordering::Release);

    // The hotkeys come from the settings: every action has a small list
    // of keys to pick from and may be switched off completely.
    let mods = HOT_KEY_MODIFIERS(MOD_NOREPEAT.0);
    let mut infos: Vec<HotkeyInfo> = Vec::new();
    let mut actions: Vec<HotkeyAction> = Vec::new();
    for (action, candidate) in shared.hotkey_plan() {
        let id = actions.len() as i32 + 1;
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
                    let lg = lock(&shared.lang);
                    lg.format(
                        "tooltip_hotkey_failed",
                        &[("key", name), ("error", text.as_str())],
                    )
                };
                shared.publish(Event::new(EventKind::HotkeyChanged, message));
                HotkeyInfo {
                    key: candidate.key.clone(),
                    ok: false,
                    error: Some(text),
                    enabled: true,
                }
            }
        };
        actions.push(action);
        infos.push(info);
    }
    // The actions that are switched off are shown as such, so the user
    // sees that the key does nothing on purpose.
    for action in HotkeyAction::ALL {
        if actions.contains(&action) {
            continue;
        }
        let key = {
            let settings = lock(&shared.settings);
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
    HOTKEY_ACTIONS.with(|a| *a.borrow_mut() = actions.clone());
    // The result is shown in the UI (and as a toast when a hotkey is
    // missing): a release build has no console, so the event stream is
    // the only way out.
    {
        let failed: Vec<HotkeyInfo> = infos.iter().filter(|i| !i.ok).cloned().collect();
        *lock(&shared.hotkeys) = infos;
        shared.refresh();
        if !failed.is_empty() {
            let msg = {
                let lg = lock(&shared.lang);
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
            shared.toast(msg);
        }
    }

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    for id in 1..=actions.len() {
        let _ = UnregisterHotKey(hwnd, id as i32);
    }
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
            let _ = with_shared(|s| {
                let action =
                    HOTKEY_ACTIONS.with(|a| a.borrow().get(wp.0.saturating_sub(1)).copied());
                match action {
                    Some(HotkeyAction::RestoreDefaults) => actions::restore_defaults(s),
                    Some(HotkeyAction::ToggleOverlay) => toggle_overlays(s),
                    Some(HotkeyAction::ToggleAutomation) => actions::toggle_automation(s),
                    Some(HotkeyAction::Exit) => actions::safe_exit(s),
                    None => {}
                }
            });
            LRESULT(0)
        }
        MSG_TOGGLE_OVERLAYS => {
            let _ = with_shared(toggle_overlays);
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
            // live: the detector reads settings every frame, so the box follows the drag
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
    if let Some(shared) = with_shared(|s| s.clone()) {
        shared.publish(Event::new(EventKind::Error, detail.to_string()));
    }
}

fn toggle_overlays(s: &Arc<Shared>) {
    use std::sync::atomic::Ordering;
    let show = !s.overlay_visible.load(Ordering::Acquire);
    s.overlay_visible.store(show, Ordering::Release);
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
        if !s.save() {
            s.toast(lock(&s.lang).get("tooltip_settings_save_fail").to_string());
        }
    } else {
        sync_overlays();
    }
    let key = if show {
        "tooltip_overlay_show"
    } else {
        "tooltip_overlay_hide"
    };
    let text = lock(&s.lang).get(key).to_string();
    s.toast(text);
}

/// Create missing overlays and move all three to the current settings rects.
fn sync_overlays() {
    let Some(s) = with_shared(|s| s.clone()) else {
        return;
    };
    if !s.overlay_visible.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    // The regions of the settings, resolved for the screen in front of
    // the user: the overlay shows the very same pixels the detector reads.
    let rects = {
        let regions = s.regions();
        [regions.left, regions.right, regions.rapid]
    };
    OVERLAYS.with(|o| {
        for (i, slot) in o.borrow_mut().iter_mut().enumerate() {
            if slot.is_none() {
                *slot = unsafe { create_overlay(i) };
                if slot.is_none() {
                    s.publish(Event::new(
                        EventKind::Error,
                        "the detection overlay could not be created".to_string(),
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
    let Some(s) = with_shared(|s| s.clone()) else {
        return;
    };
    {
        // The pixels of the window become fractions of the screen, so the
        // region keeps its place when the resolution changes.
        let display = s.display;
        let norm =
            crate::settings::model::NormRect::from_pixels(rect, display.width, display.height);
        let mut settings = lock(&s.settings).clone();
        if let Some(profile) = settings.active_mut() {
            match which {
                0 => profile.regions.left = norm,
                1 => profile.regions.right = norm,
                _ => profile.regions.rapid = norm,
            }
        }
        s.apply_settings(settings);
    }
    if save {
        s.mark_legacy_dirty();
        if !s.save() {
            s.toast(lock(&s.lang).get("tooltip_settings_save_fail").to_string());
        }
    }
    if save {
        let msg = {
            let lg = lock(&s.lang);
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
        s.toast(msg);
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
                for x in x0.max(0)..x1.min(w) {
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
    let label = with_shared(|s| lock(&s.lang).get(label_key).to_string());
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
