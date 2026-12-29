//! GDI detector: mirrors the AHK PixelSearch pipeline exactly (fresh BitBlt
//! capture per region per iteration), but runs as compiled Rust — isolates
//! "AHK runtime overhead" from "GDI capture path cost". Log: stim,qpc_found,qpc_key

use crate::common::*;
use std::io::Write;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::Sleep;

struct RegionBuf {
    mem_dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    buf: Vec<u8>,
    bi: BITMAPINFO,
}

unsafe fn make_region(screendc: HDC, x1: i32, y1: i32, x2: i32, y2: i32) -> RegionBuf {
    let w = x2 - x1;
    let h = y2 - y1;
    let mem_dc = CreateCompatibleDC(screendc);
    let bmp = CreateCompatibleBitmap(screendc, w, h);
    let old = SelectObject(mem_dc, bmp);
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    RegionBuf { mem_dc, bmp, old, buf: vec![0u8; (w * h * 4) as usize], bi }
}

/// Capture the region fresh (same as AHK PixelSearch does internally), scan it.
unsafe fn scan(r: &mut RegionBuf, screendc: HDC, rect: (i32, i32, i32, i32), stim: usize) -> bool {
    let (x1, y1, x2, y2) = rect;
    let (w, h) = (x2 - x1, y2 - y1);
    BitBlt(r.mem_dc, 0, 0, w, h, screendc, x1, y1, SRCCOPY);
    GetDIBits(
        r.mem_dc,
        r.bmp,
        0,
        h as u32,
        Some(r.buf.as_mut_ptr().cast()),
        &mut r.bi,
        DIB_RGB_COLORS,
    );
    pixel_matches(
        &r.buf,
        (w * 4) as usize,
        w,
        h,
        x1,
        y1,
        x2,
        y2,
        x1,
        y1,
        color(stim),
        VARIATION,
    )
}

pub fn run(args: &[String]) {
    let seconds: i64 = args.get(0).and_then(|s| s.parse().ok()).unwrap_or(45);
    let out = args.get(1).cloned().unwrap_or_else(|| "out/gdi.csv".into());

    set_dpi_aware();
    let freq = qpc_freq();
    let mut log = open_log(&out, &format!("#qpc_freq,{}", freq));
    let deadline = qpc() + seconds * freq;

    unsafe {
        let sdc = GetDC(None);
        let mut regions = vec![
            make_region(sdc, LEFT.0, LEFT.1, LEFT.2, LEFT.3),
            make_region(sdc, RIGHT.0, RIGHT.1, RIGHT.2, RIGHT.3),
            make_region(sdc, RAPID.0, RAPID.1, RAPID.2, RAPID.3),
        ];
        loop {
            if qpc() >= deadline {
                break;
            }
            let mut hit = false;
            for &stim in SCAN_ORDER.iter() {
                let rect = region(stim);
                let rid = region_id(stim);
                if scan(&mut regions[rid], sdc, rect, stim) {
                    let qf = qpc();
                    send_key(key_vk(stim));
                    let qs = qpc();
                    let _ = writeln!(log, "{},{},{}", stim, qf, qs);
                    let _ = log.flush();
                    // Mirror the real tool's post-action pacing
                    match stim {
                        T_LEFT_BLUE | T_RIGHT_BLUE => Sleep(8),
                        T_LEFT_PINK | T_RIGHT_PINK => Sleep(10),
                        _ => {}
                    }
                    hit = true;
                    break;
                }
            }
            if !hit {
                Sleep(6); // same inter-iteration sleep as StartMainLoop
            }
        }
        for r in &regions {
            SelectObject(r.mem_dc, r.old);
            DeleteObject(r.bmp);
            DeleteDC(r.mem_dc);
        }
        ReleaseDC(None, sdc);
    }
    println!("gdi detector done");
}
