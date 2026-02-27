use palette::{FromColor, Hsl, LinSrgb, Oklab, Oklch, Srgb};

use crate::state::{SamplePayload, Vec3f, Vec3u8};

fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x.max(0.0)
    } else {
        0.0
    }
}

pub fn reinhard(x: f32) -> f32 {
    let v = sanitize(x);
    v / (1.0 + v)
}

fn linear_to_srgb_channel(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_to_u8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn in_gamut_srgb(rgb: Srgb<f32>) -> bool {
    (0.0..=1.0).contains(&rgb.red)
        && (0.0..=1.0).contains(&rgb.green)
        && (0.0..=1.0).contains(&rgb.blue)
}

pub fn clip_oklch_to_srgb(linear_rgb: Vec3f) -> (Vec3f, Option<String>) {
    let lin = LinSrgb::new(linear_rgb.r, linear_rgb.g, linear_rgb.b);
    let encoded = Srgb::from_linear(lin);
    if in_gamut_srgb(encoded) {
        return (
            Vec3f {
                r: lin.red,
                g: lin.green,
                b: lin.blue,
            },
            None,
        );
    }

    let oklab = Oklab::from_color(lin);
    let oklch = Oklch::from_color(oklab);

    let mut best = lin;
    let mut low = 0.0;
    let mut high = oklch.chroma;
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        let candidate_oklch = Oklch::new(oklch.l, mid, oklch.hue);
        let candidate_lin: LinSrgb = LinSrgb::from_color(candidate_oklch);
        let candidate_encoded = Srgb::from_linear(candidate_lin);
        if in_gamut_srgb(candidate_encoded) {
            low = mid;
            best = candidate_lin;
        } else {
            high = mid;
        }
    }

    (
        Vec3f {
            r: best.red.clamp(0.0, 1.0),
            g: best.green.clamp(0.0, 1.0),
            b: best.blue.clamp(0.0, 1.0),
        },
        Some("oklch_chroma_clipped".to_string()),
    )
}

pub fn format_hex(rgb: Vec3u8) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

pub fn format_css_rgb(rgb: Vec3u8) -> String {
    format!("rgb({}, {}, {})", rgb.r, rgb.g, rgb.b)
}

pub fn format_css_hsl(rgb: Vec3u8) -> String {
    let srgb = Srgb::new(
        rgb.r as f32 / 255.0,
        rgb.g as f32 / 255.0,
        rgb.b as f32 / 255.0,
    );
    let hsl: Hsl = Hsl::from_color(srgb);
    let h = hsl.hue.into_positive_degrees().round() as i32;
    let s = (hsl.saturation * 100.0).round() as i32;
    let l = (hsl.lightness * 100.0).round() as i32;
    format!("hsl({} {}% {}%)", h, s, l)
}

pub fn build_payload(
    x: i32,
    y: i32,
    hdr: [f32; 4],
    traditional: Option<[u8; 3]>,
    luminance_scale: f32,
    hdr_path: bool,
) -> SamplePayload {
    let source_linear = Vec3f {
        r: sanitize(hdr[0]),
        g: sanitize(hdr[1]),
        b: sanitize(hdr[2]),
    };

    let hdr_linear = Vec3f {
        r: source_linear.r * luminance_scale,
        g: source_linear.g * luminance_scale,
        b: source_linear.b * luminance_scale,
    };

    let tone_mapped_linear = Vec3f {
        r: reinhard(hdr_linear.r),
        g: reinhard(hdr_linear.g),
        b: reinhard(hdr_linear.b),
    };

    let (gamut_mapped_linear, note) = clip_oklch_to_srgb(tone_mapped_linear);

    let srgb_gamma = Vec3f {
        r: linear_to_srgb_channel(gamut_mapped_linear.r),
        g: linear_to_srgb_channel(gamut_mapped_linear.g),
        b: linear_to_srgb_channel(gamut_mapped_linear.b),
    };

    let srgb_8bit = Vec3u8 {
        r: srgb_to_u8(srgb_gamma.r),
        g: srgb_to_u8(srgb_gamma.g),
        b: srgb_to_u8(srgb_gamma.b),
    };

    // "Traditional picker" values: source sample encoded directly to 8-bit sRGB.
    let traditional_srgb_8bit = if let Some(pixel) = traditional {
        Vec3u8 {
            r: pixel[0],
            g: pixel[1],
            b: pixel[2],
        }
    } else {
        Vec3u8 {
            r: srgb_to_u8(linear_to_srgb_channel(source_linear.r)),
            g: srgb_to_u8(linear_to_srgb_channel(source_linear.g)),
            b: srgb_to_u8(linear_to_srgb_channel(source_linear.b)),
        }
    };

    let hex = format_hex(srgb_8bit);
    let css_rgb = format_css_rgb(srgb_8bit);
    let css_hsl = format_css_hsl(srgb_8bit);
    let traditional_hex = format_hex(traditional_srgb_8bit);
    let traditional_css_rgb = format_css_rgb(traditional_srgb_8bit);
    let traditional_css_hsl = format_css_hsl(traditional_srgb_8bit);

    let mut notes = Vec::new();
    if let Some(n) = note {
        notes.push(n);
    }
    if !hdr_path {
        notes.push("sdr_path".to_string());
    }

    SamplePayload {
        position: crate::state::Position { x, y },
        hdr_linear,
        tone_mapped_linear,
        traditional_srgb_8bit,
        traditional_hex,
        traditional_css_rgb,
        traditional_css_hsl,
        srgb_8bit,
        tailwind_text: format!("text-[{}]", hex),
        tailwind_bg: format!("bg-[{}]", hex),
        hex,
        css_rgb,
        css_hsl,
        delta_note: if notes.is_empty() {
            None
        } else {
            Some(notes.join(","))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::reinhard;

    #[test]
    fn reinhard_points() {
        assert!((reinhard(0.0) - 0.0).abs() < 1e-6);
        assert!((reinhard(1.0) - 0.5).abs() < 1e-6);
        assert!(reinhard(100.0) < 1.0);
    }
}
