mod capture;
mod color;
mod commands;
mod picker;
mod shortcuts;
mod state;

use tauri::Manager;

use crate::state::AppState;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(shortcuts::build_global_shortcut_plugin())
        .manage(AppState::default())
        .setup(|app| {
            let window = app.get_webview_window("main").expect("main window must exist");
            let _ = window.hide();
            if let Err(err) = commands::sync_window_to_primary_monitor(&app.handle()) {
                eprintln!("failed to sync main window to primary monitor: {err}");
            }
            let _ = window.set_decorations(false);
            #[cfg(target_os = "windows")]
            let _ = window.set_shadow(false);
            let _ = window.set_always_on_top(true);
            let _ = window.set_ignore_cursor_events(true);
            if let Err(err) = shortcuts::register_default_shortcut(&app.handle()) {
                eprintln!("failed to register default shortcut Alt+Shift+P: {err}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::start_picker,
            commands::cancel_picker,
            commands::get_current_sample,
            commands::copy_sample,
            commands::set_calibration,
            commands::get_calibration,
            commands::mark_frontend_ready,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
