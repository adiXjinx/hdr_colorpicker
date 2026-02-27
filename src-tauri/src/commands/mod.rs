use tauri::Emitter;
use tauri::Manager;
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::capture::WindowsGraphicsCapture;
use crate::color;
use crate::picker;
use crate::state::{AppState, CalibrationSettings, CopyFormat, SamplePayload};

fn copy_text(payload: &SamplePayload, format: CopyFormat) -> String {
    match format {
        CopyFormat::Hex => payload.hex.clone(),
        CopyFormat::CssRgb => payload.css_rgb.clone(),
        CopyFormat::CssHsl => payload.css_hsl.clone(),
        CopyFormat::TailwindText => payload.tailwind_text.clone(),
        CopyFormat::TailwindBg => payload.tailwind_bg.clone(),
        CopyFormat::All => format!(
            "{}\n{}\n{}\n{}\n{}",
            payload.hex, payload.css_rgb, payload.css_hsl, payload.tailwind_text, payload.tailwind_bg
        ),
    }
}

pub fn sync_window_to_primary_monitor(app: &tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let monitor = app
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "primary monitor not found".to_string())?;

    let position = monitor.position();
    let size = monitor.size();

    window
        .set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
            position.x, position.y,
        )))
        .map_err(|e| e.to_string())?;
    window
        .set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
            size.width,
            size.height,
        )))
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn start_picker(app: tauri::AppHandle, state: tauri::State<AppState>) -> Result<(), String> {
    let frame = WindowsGraphicsCapture::capture_primary_monitor_freeze().map_err(|e| e.to_string())?;
    {
        let mut frozen = state.frozen_frame.write();
        *frozen = Some(frame);
    }

    app.emit("picker://activated", serde_json::json!({}))
        .map_err(|e| e.to_string())?;

    let ready = *state.frontend_ready.read();
    if !ready {
        return Err("frontend is not ready to present picker yet".to_string());
    }

    sync_window_to_primary_monitor(&app)?;

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_ignore_cursor_events(false);
        let _ = window.show();
        let _ = window.set_focus();
    }

    Ok(())
}

#[tauri::command]
pub fn cancel_picker(app: tauri::AppHandle, state: tauri::State<AppState>) -> Result<(), String> {
    {
        let mut frozen = state.frozen_frame.write();
        *frozen = None;
    }

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_ignore_cursor_events(true);
        let _ = window.hide();
    }

    app.emit("picker://deactivated", serde_json::json!({}))
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn get_current_sample(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    x: i32,
    y: i32,
) -> Result<SamplePayload, String> {
    let frame_guard = state.frozen_frame.read();
    let frame = frame_guard
        .as_ref()
        .ok_or_else(|| "picker is not active".to_string())?;

    let hdr = picker::sample_pixel(frame, x, y).map_err(|e| e.to_string())?;
    let traditional = picker::sample_traditional_pixel(frame, x, y);
    let calibration = *state.calibration.read();

    let payload = color::build_payload(
        x,
        y,
        hdr,
        traditional,
        calibration.luminance_scale,
        frame.is_hdr_path,
    );
    {
        let mut last = state.last_sample.write();
        *last = Some(payload.clone());
    }

    app.emit("picker://sample-updated", &payload)
        .map_err(|e| e.to_string())?;

    Ok(payload)
}

#[tauri::command]
pub fn copy_sample(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    format: CopyFormat,
) -> Result<(), String> {
    let last = state
        .last_sample
        .read()
        .clone()
        .ok_or_else(|| "no sampled color available yet".to_string())?;

    let text = copy_text(&last, format);
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_calibration(
    state: tauri::State<AppState>,
    calibration: CalibrationSettings,
) -> Result<CalibrationSettings, String> {
    let sanitized = calibration.sanitized();
    {
        let mut current = state.calibration.write();
        *current = sanitized;
    }
    Ok(sanitized)
}

#[tauri::command]
pub fn get_calibration(state: tauri::State<AppState>) -> Result<CalibrationSettings, String> {
    Ok(*state.calibration.read())
}

#[tauri::command]
#[allow(dead_code)]
pub fn mark_frontend_ready(state: tauri::State<AppState>) -> Result<(), String> {
    let mut ready = state.frontend_ready.write();
    *ready = true;
    Ok(())
}
