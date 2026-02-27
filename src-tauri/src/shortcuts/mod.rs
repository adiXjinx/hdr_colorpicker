use tauri::Emitter;
use tauri_plugin_global_shortcut::{Builder, Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub fn build_global_shortcut_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state == ShortcutState::Pressed
                && *shortcut == Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyP)
            {
                let _ = app.emit("picker://hotkey", serde_json::json!({ "shortcut": "Alt+Shift+P" }));
            }
        })
        .build()
}

pub fn register_default_shortcut(
    app: &tauri::AppHandle,
) -> Result<(), tauri_plugin_global_shortcut::Error> {
    let shortcut = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyP);
    app.global_shortcut().register(shortcut)
}
