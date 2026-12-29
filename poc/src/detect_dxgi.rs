//! DXGI Desktop Duplication detector: waits for each composed desktop frame,
//! copies only the union bounding box of all detection regions to a staging
//! texture, scans in memory, and injects a key on match. This is the
//! architecture proposed for the Rust rewrite. Log: stim,qpc_found,qpc_key

use crate::common::*;
use std::io::Write;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Foundation::HMODULE;

pub fn run(args: &[String]) {
    let seconds: i64 = args.get(0).and_then(|s| s.parse().ok()).unwrap_or(45);
    let out = args.get(1).cloned().unwrap_or_else(|| "out/dxgi.csv".into());

    set_dpi_aware();
    let freq = qpc_freq();
    let mut log = open_log(&out, &format!("#qpc_freq,{}", freq));
    let deadline = qpc() + seconds * freq;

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
        )
        .expect("D3D11CreateDevice failed");
        let device = device.unwrap();
        let context = context.unwrap();

        let factory: IDXGIFactory1 = CreateDXGIFactory1().expect("CreateDXGIFactory1 failed");
        let adapter = factory.EnumAdapters1(0).expect("EnumAdapters1 failed");

        // Pick the output containing the center of the primary monitor.
        let (cx, cy) = (SCREEN_W / 2, SCREEN_H / 2);
        let mut output = None;
        let mut i = 0u32;
        loop {
            match adapter.EnumOutputs(i) {
                Ok(o) => {
                    if let Ok(desc) = o.GetDesc() {
                        let dc = &desc.DesktopCoordinates;
                        if cx >= dc.left && cx < dc.right && cy >= dc.top && cy < dc.bottom {
                            output = Some(o);
                            break;
                        }
                    }
                    i += 1;
                }
                Err(_) => break,
            }
        }
        let output = output.or_else(|| adapter.EnumOutputs(0).ok()).expect("no DXGI output");
        let output1: IDXGIOutput1 = output.cast().expect("cast to IDXGIOutput1 failed");
        let dup = output1.DuplicateOutput(&device).expect("DuplicateOutput failed");

        // Staging texture = union bbox of all detection regions.
        let bx = LEFT.0.min(RAPID.0);
        let by = LEFT.1.min(RIGHT.1).min(RAPID.1);
        let br = RIGHT.2.max(LEFT.2).max(RAPID.2);
        let bb = RAPID.3.max(LEFT.3).max(RIGHT.3);
        let (bw, bh) = (br - bx, bb - by);
        let tex_desc = D3D11_TEXTURE2D_DESC {
            Width: bw as u32,
            Height: bh as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        device
            .CreateTexture2D(&tex_desc, None, Some(&mut staging))
            .expect("CreateTexture2D failed");
        let staging = staging.unwrap();

        let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        while qpc() < deadline {
            if dup.AcquireNextFrame(100, &mut frame_info, &mut resource).is_err() {
                continue; // timeout: no new composed frame yet
            }
            let frame: ID3D11Texture2D = match resource.take().unwrap().cast() {
                Ok(t) => t,
                Err(_) => {
                    let _ = dup.ReleaseFrame();
                    continue;
                }
            };
            let sbox = D3D11_BOX {
                left: bx as u32,
                top: by as u32,
                front: 0,
                right: br as u32,
                bottom: bb as u32,
                back: 1,
            };
            context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &frame, 0, Some(&sbox));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_ok() {
                let stride = mapped.RowPitch as usize;
                let buf = std::slice::from_raw_parts(mapped.pData as *const u8, stride * bh as usize);
                let mut hit = None;
                for &stim in SCAN_ORDER.iter() {
                    let (x1, y1, x2, y2) = region(stim);
                    if pixel_matches(buf, stride, bw, bh, x1, y1, x2, y2, bx, by, color(stim), VARIATION) {
                        hit = Some(stim);
                        break;
                    }
                }
                if let Some(stim) = hit {
                    let qf = qpc();
                    send_key(key_vk(stim));
                    let qs = qpc();
                    let _ = writeln!(log, "{},{},{}", stim, qf, qs);
                    let _ = log.flush();
                }
                let _ = context.Unmap(&staging, 0);
            }
            drop(frame);
            let _ = dup.ReleaseFrame();
        }
    }
    println!("dxgi detector done");
}
