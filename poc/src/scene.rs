//! Synthetic rhythm-game scene: a fullscreen topmost window on the primary
//! monitor that flashes a target color inside one of the detection regions.
//! Logs the exact QPC timestamp each stimulus is drawn, for latency pairing.

use crate::common::*;
use std::cell::RefCell;
use std::io::Write;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const BG_COLORREF: COLORREF = COLORREF(0x00101010); // dark gray, matches no target color

struct SceneState {
    schedule: Vec<(i64, i64, usize)>, // end_qpc, draw_qpc, stim — sorted by draw
    next_idx: usize,
    active: Option<(usize, i64)>, // stim, end_qpc
    log: Option<std::io::BufWriter<std::fs::File>>,
}

thread_local! {
    static STATE: RefCell<Option<SceneState>> = RefCell::new(None);
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            on_timer(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            // Hide the cursor: GDI capture includes it and a black cursor
            // border would falsely match COLOR_BLACK.
            unsafe {
                SetCursor(HCURSOR::default());
            }
            LRESULT(1)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn on_timer(hwnd: HWND) {
    STATE.with(|s| {
        let mut binding = s.borrow_mut();
        let st = match binding.as_mut() {
            Some(x) => x,
            None => return,
        };
        let now = qpc();
        match st.active {
            Some((_, end)) => {
                if now >= end {
                    st.active = None;
                    st.next_idx += 1;
                    unsafe {
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                    if st.next_idx >= st.schedule.len() {
                        unsafe { PostQuitMessage(0) };
                    }
                }
            }
            None => {
                if st.next_idx < st.schedule.len() {
                    let (_, draw, stim) = st.schedule[st.next_idx];
                    if now >= draw {
                        st.active = Some((stim, st.schedule[st.next_idx].0));
                        if let Some(w) = st.log.as_mut() {
                            let _ = writeln!(w, "draw,{},{}", stim, now);
                            let _ = w.flush();
                        }
                        unsafe {
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                    }
                }
            }
        }
    });
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let rc = RECT { left: 0, top: 0, right: SCREEN_W, bottom: SCREEN_H };
        let bg = CreateSolidBrush(BG_COLORREF);
        FillRect(hdc, &rc, bg);
        DeleteObject(bg);
        STATE.with(|s| {
            if let Some((stim, _)) = s.borrow().as_ref().and_then(|st| st.active) {
                let (x1, y1, x2, y2) = region(stim);
                let (r, g, b) = color(stim);
                let cref = COLORREF(((b as u32) << 16) | ((g as u32) << 8) | r as u32);
                let brush = CreateSolidBrush(cref);
                let rc2 = RECT { left: x1, top: y1, right: x2, bottom: y2 };
                FillRect(hdc, &rc2, brush);
                DeleteObject(brush);
            }
        });
        let _ = EndPaint(hwnd, &ps);
    }
}

pub fn run(args: &[String]) {
    let n: usize = args.get(0).and_then(|s| s.parse().ok()).unwrap_or(40);
    let out = args.get(1).cloned().unwrap_or_else(|| "out/scene.csv".into());

    set_dpi_aware();
    let freq = qpc_freq();

    // Schedule: every 500-800ms after the previous stimulus ends, show one
    // stimulus for 250ms. 2s lead-in so detectors can start up first.
    let mut rng = Rng::new(qpc() as u64 ^ 0x9E37_79B9_7F4A_7C15);
    let mut t = qpc() + 2 * freq;
    let mut schedule = Vec::with_capacity(n);
    let mut last = usize::MAX;
    for _ in 0..n {
        let mut stim = rng.below(7) as usize;
        if stim == last {
            stim = (stim + 1 + rng.below(6) as usize) % 7;
        }
        last = stim;
        let dur = 250 * freq / 1000;
        schedule.push((t + dur, t, stim));
        let gap = (500 + rng.below(300) as i64) * freq / 1000;
        t += dur + gap;
    }

    let log = Some(open_log(&out, &format!("#qpc_freq,{}", freq)));
    STATE.with(|s| {
        *s.borrow_mut() = Some(SceneState { schedule, next_idx: 0, active: None, log });
    });

    unsafe {
        let hmodule = GetModuleHandleW(None).unwrap();
        let hinst = HINSTANCE(hmodule.0);
        let class_name: Vec<u16> = "BD2PocScene\0".encode_utf16().collect();
        let title: Vec<u16> = "BD2 Latency PoC Scene\0".encode_utf16().collect();
        let pc_class = PCWSTR(class_name.as_ptr());
        let pc_title = PCWSTR(title.as_ptr());

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: pc_class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            pc_class,
            pc_title,
            WS_POPUP,
            0,
            0,
            SCREEN_W,
            SCREEN_H,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        )
        .unwrap();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetCursorPos(960, 200); // park cursor away from detection regions
        SetTimer(hwnd, 1, 15, None);
        let _ = InvalidateRect(hwnd, None, false);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    println!("scene done");
}
