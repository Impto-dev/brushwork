// No console window next to the editor in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Shown in the status bar. It also proves the window can talk to the Rust side.
#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_version])
        .run(tauri::generate_context!())
        .expect("the editor window could not start");
}
