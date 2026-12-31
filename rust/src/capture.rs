//! Detection core: DXGI Desktop Duplication. One composed desktop frame is
//! acquired, the union bounding box of the three detection regions is copied
//! to a staging texture and scanned in memory, then a key is injected.
//!
//! Priority order and key sequences mirror the AHK `StartMainLoop`:
//!   1. black  in rapid  -> rapid hit   (alternate Z and / every 10 ms, max 80)
//!   2. pink   in L/R    -> long press  (Z + X, or / + ., 25 ms apart)
//!   3. blue   in L/R    -> single tap  (Z, or /)
//!   4. green  in L/R    -> hold         (Z, or / held while green visible)

use crate::input::{self, VK_LEFT_ALT, VK_LEFT_KEY, VK_RIGHT_ALT, VK_RIGHT_KEY};
use crate::settings::{Rect, Settings};
use crate::state::Shared;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
};

const BLUE: (u8, u8, u8) = (0x11, 0x6A, 0xF6);
const PINK: (u8, u8, u8) = (0xE5, 0x31, 0x72);
const GREEN: (u8, u8, u8) = (0x5A, 0xC6, 0x94);
const BLACK: (u8, u8, u8) = (0x00, 0x00, 0x07);
/// How long green may be missing from a frame before the held key is
/// released. Absorbs single-frame detection flicker (hit flashes, fade
/// transitions) so a hold is not released and re-struck spuriously.
const GREEN_RELEASE_GRACE: Duration = Duration::from_millis(50);
const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
/// How many consecutive rejected key injections are needed before the user
/// is warned. UIPI blocks every event of an elevated game, so a couple of
/// failures is enough to be sure the input is not reaching the game.
const INJECT_FAIL_THRESHOLD: u32 = 3;

/// Entry point of the detector thread. Re-creates the duplication session
/// if the desktop is lost (display mode change, fullscreen switch) while running.
pub fn run(shared: Arc<Shared>) {
    let mut interrupted = false;
    while shared.running.load(Ordering::Acquire) {
        let mut detector = match Detector::start(&shared) {
            Ok(d) => {
                // A fresh session is up: a later interruption is reported again.
                interrupted = false;
                d
            }
            Err(e) => {
                input::release_all();
                report_interrupted(&shared, e, &mut interrupted);
                sleep_ms(300);
                continue;
            }
        };
        if let Err(e) = detector.run() {
            // The duplication session died (display change, fullscreen
            // switch). Release every held key right now instead of waiting
            // for the retry delay, so a green hold cannot get stuck.
            input::release_all();
            report_interrupted(&shared, e, &mut interrupted);
            sleep_ms(300);
        }
    }
    input::release_all();
}

/// Tell the user that the screen capture was interrupted. Reported once per
/// interruption so a failing session cannot spam the status line.
fn report_interrupted(shared: &Arc<Shared>, e: windows::core::Error, interrupted: &mut bool) {
    eprintln!("capture session ended: {e}; retrying");
    if *interrupted {
        return;
    }
    *interrupted = true;
    let msg = {
        let lg = shared.lang.lock().unwrap();
        lg.get("tooltip_capture_interrupted").to_string()
    };
    shared.toast(msg);
}

struct Frame {
    // BGRA rows of the captured bounding box, origin at (ox, oy) on screen
    buf: Vec<u8>,
    stride: usize,
    w: i32,
    h: i32,
    ox: i32,
    oy: i32,
}

impl Frame {
    fn empty() -> Self {
        Frame {
            buf: Vec::new(),
            stride: 0,
            w: 0,
            h: 0,
            ox: 0,
            oy: 0,
        }
    }

    /// True if any pixel inside `r` is within `var` of `c` per channel
    /// (AHK PixelSearch semantics).
    fn has(&self, r: Rect, c: (u8, u8, u8), var: i32) -> bool {
        if self.w == 0 {
            return false;
        }
        let (cr, cg, cb) = (c.0 as i32, c.1 as i32, c.2 as i32);
        let y0 = (r.y1 - self.oy).max(0);
        let y1 = (r.y2 - self.oy).min(self.h);
        let x0 = (r.x1 - self.ox).max(0);
        let x1 = (r.x2 - self.ox).min(self.w);
        for y in y0..y1 {
            let row = &self.buf[y as usize * self.stride..];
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
}

struct Detector {
    shared: Arc<Shared>,
    context: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    output_size: (i32, i32),
    staging: Option<ID3D11Texture2D>,
    staging_size: (i32, i32),
    frame: Frame,
    /// Key currently held for a green (hold) note.
    held: Option<u16>,
    /// When green was first seen absent while a key is held (grace timer).
    green_absent_since: Option<Instant>,
    /// Consecutive key injections Windows refused to send.
    inject_failures: u32,
    /// Set once the user has been warned about blocked input.
    input_blocked: bool,
}

impl Detector {
    fn start(shared: &Arc<Shared>) -> windows::core::Result<Self> {
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.unwrap();
            let context = context.unwrap();

            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            let adapter = factory.EnumAdapters1(0)?;
            // Use the output whose desktop contains the primary monitor's origin.
            let mut output: Option<(IDXGIOutput, (i32, i32))> = None;
            for i in 0.. {
                let o = match adapter.EnumOutputs(i) {
                    Ok(o) => o,
                    Err(_) => break,
                };
                if let Ok(desc) = o.GetDesc() {
                    let dc = desc.DesktopCoordinates;
                    if dc.left <= 0 && dc.top <= 0 && dc.right > 0 && dc.bottom > 0 {
                        output = Some((o, (dc.right - dc.left, dc.bottom - dc.top)));
                        break;
                    }
                }
            }
            let (output, output_size) = output.ok_or_else(|| {
                windows::core::Error::from(windows::core::HRESULT(0x887A0002u32 as i32))
            })?; // DXGI_ERROR_NOT_FOUND
            let output1: IDXGIOutput1 = output.cast()?;
            let dup = output1.DuplicateOutput(&device)?;

            let detector = Detector {
                shared: shared.clone(),
                context,
                dup,
                output_size,
                staging: None,
                staging_size: (0, 0),
                frame: Frame::empty(),
                held: None,
                green_absent_since: None,
                inject_failures: 0,
                input_blocked: false,
            };
            // A previous session may have left a key physically down when
            // its duplication session died; never inherit that state.
            input::release_all();
            Ok(detector)
        }
    }

    /// Copy the latest composed frame into `self.frame`. Returns false on
    /// timeout (nothing on screen changed since the last acquired frame).
    fn refresh(&mut self, timeout_ms: u32) -> windows::core::Result<bool> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        match unsafe {
            self.dup
                .AcquireNextFrame(timeout_ms, &mut info, &mut resource)
        } {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
            Err(e) => return Err(e),
        }
        let result = self.ingest(resource);
        unsafe {
            let _ = self.dup.ReleaseFrame();
        }
        result.map(|_| true)
    }

    fn ingest(&mut self, resource: Option<IDXGIResource>) -> windows::core::Result<()> {
        let tex: ID3D11Texture2D = resource.unwrap().cast()?;
        let st = self.shared.settings.lock().unwrap().clone();
        let regions = [st.left, st.right, st.rapid];
        let bx = regions.iter().map(|r| r.x1).min().unwrap().max(0);
        let by = regions.iter().map(|r| r.y1).min().unwrap().max(0);
        let br = regions
            .iter()
            .map(|r| r.x2)
            .max()
            .unwrap()
            .min(self.output_size.0);
        let bb = regions
            .iter()
            .map(|r| r.y2)
            .max()
            .unwrap()
            .min(self.output_size.1);
        let (bw, bh) = ((br - bx).max(0), (bb - by).max(0));
        if bw == 0 || bh == 0 {
            return Ok(());
        }
        unsafe {
            if self.staging_size != (bw, bh) {
                self.staging = Some(self.make_staging(bw, bh)?);
                self.staging_size = (bw, bh);
            }
            let staging = self.staging.as_ref().unwrap();
            let sbox = D3D11_BOX {
                left: bx as u32,
                top: by as u32,
                front: 0,
                right: br as u32,
                bottom: bb as u32,
                back: 1,
            };
            self.context
                .CopySubresourceRegion(staging, 0, 0, 0, 0, &tex, 0, Some(&sbox));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let stride = mapped.RowPitch as usize;
            let row_bytes = (bw * 4) as usize;
            self.frame.buf.resize(row_bytes * bh as usize, 0);
            // copy row by row so the scan can assume a tight stride
            let src = mapped.pData as *const u8;
            let dst = self.frame.buf.as_mut_ptr();
            for y in 0..bh as usize {
                std::ptr::copy_nonoverlapping(
                    src.add(y * stride),
                    dst.add(y * row_bytes),
                    row_bytes,
                );
            }
            self.context.Unmap(staging, 0);
            self.frame.stride = row_bytes;
            self.frame.w = bw;
            self.frame.h = bh;
            self.frame.ox = bx;
            self.frame.oy = by;
        }
        Ok(())
    }

    fn make_staging(&self, w: i32, h: i32) -> windows::core::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w as u32,
            Height: h as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        unsafe {
            self.device()?
                .CreateTexture2D(&desc, None, Some(&mut tex))?;
        }
        Ok(tex.unwrap())
    }

    fn device(&self) -> windows::core::Result<ID3D11Device> {
        unsafe { self.context.GetDevice() }
    }

    fn run(&mut self) -> windows::core::Result<()> {
        loop {
            if !self.shared.running.load(Ordering::Acquire) {
                return Ok(());
            }
            if !self.refresh(100)? {
                // No new frame: the last frame stands, but a green-absent
                // grace period may expire during a static screen.
                self.maybe_release_after_grace(false);
                continue;
            }
            let st = self.shared.settings.lock().unwrap().clone();
            let var = st.variation;
            let f = &self.frame;

            if f.has(st.rapid, BLACK, var) {
                self.release_held();
                if self.rapid(&st, var)? {
                    self.count_hit();
                }
            } else if st.enable_pink && f.has(st.left, PINK, var) {
                self.release_held_if(VK_LEFT_KEY);
                if self.long_press(VK_LEFT_KEY, VK_LEFT_ALT)? {
                    self.count_hit();
                }
            } else if st.enable_pink && f.has(st.right, PINK, var) {
                self.release_held_if(VK_RIGHT_KEY);
                if self.long_press(VK_RIGHT_KEY, VK_RIGHT_ALT)? {
                    self.count_hit();
                }
            } else if st.enable_blue && f.has(st.left, BLUE, var) {
                self.release_held_if(VK_LEFT_KEY);
                if self.inject(input::tap(VK_LEFT_KEY)) {
                    self.count_hit();
                }
                sleep_ms(5);
            } else if st.enable_blue && f.has(st.right, BLUE, var) {
                self.release_held_if(VK_RIGHT_KEY);
                if self.inject(input::tap(VK_RIGHT_KEY)) {
                    self.count_hit();
                }
                sleep_ms(5);
            } else {
                if !st.enable_green {
                    // Disabled mid-hold: drop the held key on this frame
                    // instead of waiting out the absence grace period.
                    self.release_held();
                    continue;
                }
                let left_green = f.has(st.left, GREEN, var);
                let right_green = f.has(st.right, GREEN, var);
                if left_green || right_green {
                    self.green_absent_since = None;
                    let want = if left_green {
                        VK_LEFT_KEY
                    } else {
                        VK_RIGHT_KEY
                    };
                    if self.held != Some(want) {
                        self.inject(input::key_up(VK_LEFT_KEY));
                        self.inject(input::key_up(VK_RIGHT_KEY));
                        let pressed = self.inject(input::key_down(want));
                        self.held = Some(want);
                        if pressed {
                            self.count_hit();
                        }
                    }
                } else {
                    self.maybe_release_after_grace(true);
                }
            }
        }
    }

    fn release_held(&mut self) {
        self.green_absent_since = None;
        if self.held.take().is_some() {
            self.inject(input::key_up(VK_LEFT_KEY));
            self.inject(input::key_up(VK_RIGHT_KEY));
        }
    }

    /// Record the result of one key injection. Returns true when Windows
    /// accepted the event. Repeated failures mean the input is blocked
    /// (an elevated game rejects synthetic input through UIPI), which is
    /// reported to the user once.
    fn inject(&mut self, ok: bool) -> bool {
        if ok {
            self.inject_failures = 0;
            self.input_blocked = false;
            return true;
        }
        self.inject_failures += 1;
        if self.inject_failures >= INJECT_FAIL_THRESHOLD && !self.input_blocked {
            self.input_blocked = true;
            let msg = {
                let lg = self.shared.lang.lock().unwrap();
                lg.get("tooltip_input_blocked").to_string()
            };
            self.shared.toast(msg);
        }
        false
    }

    /// Release the held key only if it is this side's key. A higher-priority
    /// note on the opposite side must not break a green hold in progress.
    fn release_held_if(&mut self, vk: u16) {
        if self.held == Some(vk) {
            self.release_held();
        }
    }

    /// Release the held key once green has been absent for the grace period.
    /// `frame_seen` must be true only for a freshly acquired frame that was
    /// actually evaluated and showed no green: a DXGI timeout means the
    /// screen did not change (the last frame stands), so it may expire an
    /// already-running grace timer but must never start one.
    fn maybe_release_after_grace(&mut self, frame_seen: bool) {
        if self.held.is_none() {
            self.green_absent_since = None;
            return;
        }
        match self.green_absent_since {
            None => {
                if frame_seen {
                    self.green_absent_since = Some(Instant::now());
                }
            }
            Some(since) => {
                if since.elapsed() >= GREEN_RELEASE_GRACE {
                    self.release_held();
                }
            }
        }
    }

    fn count_hit(&self) {
        self.shared.hits.fetch_add(1, Ordering::Relaxed);
        self.shared.refresh();
    }

    /// Z + X (left) or / + . (right), 25 ms apart, then release both.
    /// Returns false when Windows refused one of the events.
    fn long_press(&mut self, key: u16, alt: u16) -> windows::core::Result<bool> {
        // Release only this sequence's keys: the other side may be holding a
        // green note that must stay down.
        let mut ok = true;
        ok &= self.inject(input::key_up(key));
        ok &= self.inject(input::key_up(alt));
        ok &= self.inject(input::key_down(key));
        sleep_ms(25);
        if self.check_running()? {
            ok &= self.inject(input::key_down(alt));
            sleep_ms(25);
            let _ = self.check_running();
        }
        ok &= self.inject(input::key_up(key));
        ok &= self.inject(input::key_up(alt));
        Ok(ok)
    }

    /// False (after releasing keys) once automation has been switched off.
    fn check_running(&mut self) -> windows::core::Result<bool> {
        if self.shared.running.load(Ordering::Acquire) {
            return Ok(true);
        }
        input::release_all();
        Ok(false)
    }

    /// Alternate Z and / every 10 ms while the black rapid marker is visible.
    /// Returns false when Windows refused one of the events.
    fn rapid(&mut self, st: &Settings, var: i32) -> windows::core::Result<bool> {
        let mut down = false;
        let mut ok = true;
        for _ in 0..80 {
            if !self.check_running()? {
                break;
            }
            // Only a new composed frame can change the answer; on timeout the
            // last frame (which still showed black) is re-used.
            self.refresh(0)?;
            if !self.frame.has(st.rapid, BLACK, var) {
                break;
            }
            if down {
                ok &= self.inject(input::key_up(VK_LEFT_KEY));
            } else {
                ok &= self.inject(input::key_down(VK_LEFT_KEY));
            }
            sleep_ms(10);
            if down {
                ok &= self.inject(input::key_up(VK_RIGHT_KEY));
            } else {
                ok &= self.inject(input::key_down(VK_RIGHT_KEY));
            }
            sleep_ms(10);
            down = !down;
        }
        ok &= self.inject(input::key_up(VK_LEFT_KEY));
        ok &= self.inject(input::key_up(VK_RIGHT_KEY));
        Ok(ok)
    }
}

/// Sleep for `ms` with ~0.5 ms accuracy using a high-resolution waitable
/// timer (plain `Sleep` is quantised to the 15.6 ms system tick).
fn sleep_ms(ms: u32) {
    thread_local! {
        static TIMER: RefCell<Option<windows::Win32::Foundation::HANDLE>> = const { RefCell::new(None) };
    }
    TIMER.with(|t| {
        let mut slot = t.borrow_mut();
        if slot.is_none() {
            *slot = unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                )
                .ok()
            };
        }
        if let Some(handle) = slot.as_ref() {
            unsafe {
                let due = -(ms as i64) * 10_000; // 100 ns units, negative = relative
                if SetWaitableTimer(*handle, &due, 0, None, None, false).is_ok() {
                    windows::Win32::System::Threading::WaitForSingleObject(*handle, u32::MAX);
                    return;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(ms as u64));
    });
}
