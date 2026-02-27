use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vec3f {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vec3u8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplePayload {
    pub position: Position,
    pub hdr_linear: Vec3f,
    pub tone_mapped_linear: Vec3f,
    pub traditional_srgb_8bit: Vec3u8,
    pub traditional_hex: String,
    pub traditional_css_rgb: String,
    pub traditional_css_hsl: String,
    pub srgb_8bit: Vec3u8,
    pub hex: String,
    pub css_rgb: String,
    pub css_hsl: String,
    pub tailwind_text: String,
    pub tailwind_bg: String,
    pub delta_note: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationSettings {
    pub luminance_scale: f32,
    pub step: f32,
}

impl Default for CalibrationSettings {
    fn default() -> Self {
        Self {
            luminance_scale: 1.0,
            step: 0.05,
        }
    }
}

impl CalibrationSettings {
    pub fn sanitized(self) -> Self {
        Self {
            luminance_scale: self.luminance_scale.clamp(0.5, 2.0),
            step: self.step.clamp(0.01, 0.25),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CopyFormat {
    Hex,
    CssRgb,
    CssHsl,
    TailwindText,
    TailwindBg,
    All,
}
