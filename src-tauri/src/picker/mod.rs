use anyhow::{anyhow, Result};

use crate::capture::FrozenFrame;

pub fn sample_pixel(frame: &FrozenFrame, x: i32, y: i32) -> Result<[f32; 4]> {
    frame
        .sample(x, y)
        .ok_or_else(|| anyhow!("cursor outside frame bounds"))
}

pub fn sample_traditional_pixel(frame: &FrozenFrame, x: i32, y: i32) -> Option<[u8; 3]> {
    let pixels = frame.traditional_srgb.as_ref()?;
    if frame.width == 0 || frame.height == 0 {
        return None;
    }

    let cx = x.clamp(0, frame.width.saturating_sub(1) as i32) as u32;
    let cy = y.clamp(0, frame.height.saturating_sub(1) as i32) as u32;
    let idx = (cy * frame.width + cx) as usize;
    pixels.get(idx).copied()
}
