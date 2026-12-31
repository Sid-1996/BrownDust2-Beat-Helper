//! DXGI Desktop Duplication: the only Windows-specific part of the capture.
//!
//! One composed desktop frame is acquired, the union bounding box of the
//! three detection regions is copied to a staging texture and scanned in
//! memory.

use crate::capture::error::CaptureError;
use crate::capture::frame::{bounding_box, copy_rows};
use crate::capture::FrameSource;
use crate::core::profile::PixelRegions;
use crate::core::types::Frame;
use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

/// Captures the desktop with DXGI Desktop Duplication.
pub struct DxgiSource {
    context: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    output_size: (i32, i32),
    staging: Option<ID3D11Texture2D>,
    staging_size: (i32, i32),
    /// The last frame that was captured.
    frame: Frame,
}

impl DxgiSource {
    /// Create a duplication session for the output that holds the primary
    /// monitor's origin.
    pub fn start() -> Result<Self, CaptureError> {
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
            let (output, output_size) = output.ok_or(CaptureError::NoOutput)?;
            let output1: IDXGIOutput1 = output.cast()?;
            let dup = output1.DuplicateOutput(&device)?;

            Ok(DxgiSource {
                context,
                dup,
                output_size,
                staging: None,
                staging_size: (0, 0),
                frame: Frame::default(),
            })
        }
    }

    /// Copy the acquired texture into `self.frame`.
    fn ingest(
        &mut self,
        resource: Option<IDXGIResource>,
        regions: &PixelRegions,
    ) -> Result<(), CaptureError> {
        let tex: ID3D11Texture2D = resource.unwrap().cast()?;
        let (bx, by, br, bb) = bounding_box(regions, self.output_size);
        let (bw, bh) = ((br - bx).max(0), (bb - by).max(0));
        if bw == 0 || bh == 0 {
            // Nothing to look at: the previous frame stays in place, exactly
            // like the old code did.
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
            copy_rows(
                &mut self.frame,
                mapped.pData as *const u8,
                stride,
                bw,
                bh,
                bx,
                by,
            );
            self.context.Unmap(staging, 0);
        }
        Ok(())
    }

    fn make_staging(&self, w: i32, h: i32) -> Result<ID3D11Texture2D, CaptureError> {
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

    fn device(&self) -> Result<ID3D11Device, CaptureError> {
        unsafe { self.context.GetDevice() }.map_err(CaptureError::Windows)
    }
}

impl FrameSource for DxgiSource {
    fn grab(
        &mut self,
        regions: &PixelRegions,
        timeout_ms: u32,
    ) -> Result<Option<&Frame>, CaptureError> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        match unsafe {
            self.dup
                .AcquireNextFrame(timeout_ms, &mut info, &mut resource)
        } {
            Ok(()) => {}
            // Nothing changed on screen: the last frame stands.
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
            // The session died (display change, fullscreen switch).
            Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => return Err(CaptureError::AccessLost),
            Err(e) => return Err(CaptureError::Windows(e)),
        }
        let result = self.ingest(resource, regions);
        unsafe {
            let _ = self.dup.ReleaseFrame();
        }
        result?;
        Ok(Some(&self.frame))
    }
}
