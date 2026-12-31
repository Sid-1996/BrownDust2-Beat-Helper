//! The format of the recordings of the capture layer.
//!
//! The format is pure data in, pure data out: reading and writing the
//! file itself belongs to the capture layer, so that `core` stays free of
//! I/O.

use crate::core::geometry::Rect;
use crate::core::profile::{EnabledColors, PixelRegions, RuntimeProfile};
use crate::core::types::Frame;

/// The first line of every fixture.
pub const MAGIC: &str = "BD2FIX1";

/// The settings a fixture was recorded with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixtureHeader {
    pub regions: PixelRegions,
    pub tolerance: i32,
    pub enabled: EnabledColors,
}

impl FixtureHeader {
    /// The header of a profile.
    pub fn from_profile(profile: &RuntimeProfile) -> FixtureHeader {
        FixtureHeader {
            regions: profile.regions,
            tolerance: profile.tolerance,
            enabled: profile.enabled,
        }
    }

    /// The profile the header describes.
    pub fn to_profile(self) -> RuntimeProfile {
        RuntimeProfile {
            regions: self.regions,
            tolerance: self.tolerance,
            enabled: self.enabled,
            ..RuntimeProfile::default()
        }
    }

    /// The header as the text line of a fixture.
    pub fn to_line(self) -> String {
        let r = &self.regions;
        format!(
            "profile {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            r.left.x1,
            r.left.y1,
            r.left.x2,
            r.left.y2,
            r.right.x1,
            r.right.y1,
            r.right.x2,
            r.right.y2,
            r.rapid.x1,
            r.rapid.y1,
            r.rapid.x2,
            r.rapid.y2,
            self.tolerance,
            u8::from(self.enabled.blue),
            u8::from(self.enabled.pink),
            u8::from(self.enabled.green),
        )
    }

    /// Parse the text line of a fixture.
    pub fn from_line(line: &str) -> Option<FixtureHeader> {
        let mut it = line.split_whitespace();
        if it.next()? != "profile" {
            return None;
        }
        let mut v = Vec::new();
        for _ in 0..16 {
            v.push(it.next()?.parse::<i32>().ok()?);
        }
        Some(FixtureHeader {
            regions: PixelRegions {
                left: Rect::new(v[0], v[1], v[2], v[3]),
                right: Rect::new(v[4], v[5], v[6], v[7]),
                rapid: Rect::new(v[8], v[9], v[10], v[11]),
            },
            tolerance: v[12],
            enabled: EnabledColors {
                blue: v[13] != 0,
                pink: v[14] != 0,
                green: v[15] != 0,
            },
        })
    }
}

/// The bytes of one frame.
pub fn encode_frame(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + frame.buf.len());
    out.extend_from_slice(&(frame.ox as u32).to_le_bytes());
    out.extend_from_slice(&(frame.oy as u32).to_le_bytes());
    out.extend_from_slice(&(frame.w as u32).to_le_bytes());
    out.extend_from_slice(&(frame.h as u32).to_le_bytes());
    out.extend_from_slice(&(frame.stride as u32).to_le_bytes());
    out.extend_from_slice(&(frame.buf.len() as u32).to_le_bytes());
    out.extend_from_slice(&frame.buf);
    out
}

/// One frame from its bytes, plus the number of bytes it used.
pub fn decode_frame(bytes: &[u8]) -> Result<(Frame, usize), String> {
    if bytes.len() < 24 {
        return Err("truncated frame header".into());
    }
    let num = |i: usize| i32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let len = num(20) as usize;
    if bytes.len() < 24 + len {
        return Err("truncated frame data".into());
    }
    Ok((
        Frame {
            buf: bytes[24..24 + len].to_vec(),
            stride: num(16) as usize,
            w: num(8),
            h: num(12),
            ox: num(0),
            oy: num(4),
        },
        24 + len,
    ))
}

/// A whole fixture: its header and its frames.
pub fn decode_fixture(bytes: &[u8]) -> Result<(FixtureHeader, Vec<Frame>), String> {
    let first = line_end(bytes, 0).ok_or("truncated fixture header")?;
    let magic = std::str::from_utf8(&bytes[..first]).map_err(|_| "bad fixture header")?;
    if magic != MAGIC {
        return Err(format!("not a fixture: {magic:?}"));
    }
    let second = line_end(bytes, first + 1).ok_or("truncated fixture header")?;
    let line = std::str::from_utf8(&bytes[first + 1..second]).map_err(|_| "bad fixture header")?;
    let header = FixtureHeader::from_line(line).ok_or("bad fixture header")?;
    let mut frames = Vec::new();
    let mut pos = second + 1;
    while pos < bytes.len() {
        let (frame, used) = decode_frame(&bytes[pos..])?;
        frames.push(frame);
        pos += used;
    }
    Ok((header, frames))
}

fn line_end(bytes: &[u8], from: usize) -> Option<usize> {
    bytes[from..]
        .iter()
        .position(|b| *b == b'\n')
        .map(|p| from + p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_survives_a_round_trip() {
        let frame = Frame {
            buf: vec![1, 2, 3, 4, 5, 6, 7, 8],
            stride: 8,
            w: 2,
            h: 1,
            ox: 10,
            oy: 20,
        };
        let bytes = encode_frame(&frame);
        let (read_back, used) = decode_frame(&bytes).unwrap();
        assert_eq!(used, bytes.len());
        assert_eq!(read_back, frame);
    }

    #[test]
    fn the_header_survives_a_round_trip() {
        let mut enabled = RuntimeProfile::default().enabled;
        enabled.pink = false;
        let profile = RuntimeProfile {
            tolerance: 17,
            enabled,
            ..RuntimeProfile::default()
        };
        let header = FixtureHeader::from_profile(&profile);
        let parsed = FixtureHeader::from_line(&header.to_line()).unwrap();
        assert_eq!(parsed, header);
        assert_eq!(parsed.to_profile().tolerance, 17);
        assert!(!parsed.to_profile().enabled.pink);
    }

    #[test]
    fn a_fixture_survives_a_round_trip() {
        let header = FixtureHeader::from_profile(&RuntimeProfile::default());
        let mut bytes = format!("{}\n{}\n", MAGIC, header.to_line()).into_bytes();
        bytes.extend_from_slice(&encode_frame(&Frame {
            buf: vec![9; 12],
            stride: 12,
            w: 3,
            h: 1,
            ox: 1,
            oy: 2,
        }));
        let (read_header, frames) = decode_fixture(&bytes).unwrap();
        assert_eq!(read_header, header);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].buf, vec![9; 12]);
    }
}
