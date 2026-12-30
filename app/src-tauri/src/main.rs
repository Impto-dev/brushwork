// No console window next to the editor in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod map_file;
mod reply;

use content::{model::Model, Content};
use map_file::MapFile;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, RwLock};
use std::{fs, thread};
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State, WebviewWindow};

#[derive(Default)]
struct Editor {
    map: Mutex<Option<MapFile>>,
    content: RwLock<Content>,
    status: Mutex<GameStatus>,
}

#[derive(Default, Clone, Serialize)]
struct GameStatus {
    /// Where Garry's Mod is, if it was found.
    gmod: Option<PathBuf>,
    /// Workshop addons are still being listed.
    workshop_loading: bool,
    addons: usize,
}

/// A panic in one command must not lock the others out.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shown in the status bar. It also proves the window can talk to the Rust side.
#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// A map given when the editor was started, such as by dropping it on the program.
#[tauri::command]
fn start_file() -> Option<PathBuf> {
    std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

fn map_dialog(window: &WebviewWindow) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new()
        .set_parent(window)
        .add_filter("Valve map", &["vmf", "vmx"])
}

#[tauri::command]
async fn ask_open(window: WebviewWindow) -> Option<PathBuf> {
    let picked = map_dialog(&window)
        .set_title("Open a map")
        .pick_file()
        .await;
    picked.map(|f| f.path().into())
}

#[tauri::command(async)]
fn open_map(path: PathBuf, editor: State<Editor>) -> Result<Response, String> {
    let map = MapFile::open(&path)?;
    let reply = reply::scene(&path.to_string_lossy(), &scene::build(&map.doc));
    *lock(&editor.map) = Some(map);
    Ok(Response::new(reply))
}

#[tauri::command(async)]
fn save_map(editor: State<Editor>) -> Result<(), String> {
    lock(&editor.map).as_mut().ok_or("No map is open.")?.save()
}

/// Returns the new path, or nothing when the user changed their mind.
#[tauri::command]
async fn save_map_as(
    window: WebviewWindow,
    editor: State<'_, Editor>,
) -> Result<Option<PathBuf>, String> {
    let old = lock(&editor.map)
        .as_ref()
        .ok_or("No map is open.")?
        .path
        .clone();
    let mut dialog = map_dialog(&window).set_title("Save the map as");
    dialog = dialog.set_file_name(old.file_name().unwrap_or_default().to_string_lossy());
    if let Some(folder) = old.parent() {
        dialog = dialog.set_directory(folder);
    }
    let Some(file) = dialog.save_file().await else {
        return Ok(None);
    };
    lock(&editor.map)
        .as_mut()
        .ok_or("No map is open.")?
        .save_as(file.path())?;
    Ok(Some(file.path().into()))
}

#[tauri::command]
fn game_status(editor: State<Editor>) -> GameStatus {
    lock(&editor.status).clone()
}

#[tauri::command(async)]
fn load_material(name: String, editor: State<Editor>) -> Response {
    let content = editor.content.read().unwrap_or_else(|e| e.into_inner());
    Response::new(reply::material(&content, &name))
}

#[tauri::command(async)]
fn load_model(path: String, skin: usize, editor: State<Editor>) -> Response {
    let content = editor.content.read().unwrap_or_else(|e| e.into_inner());
    Response::new(reply::model(Model::load(&content, &path, skin).as_ref()))
}

/// For when Garry's Mod is somewhere we did not look.
#[tauri::command]
async fn choose_gmod(window: WebviewWindow, app: AppHandle) -> Result<bool, String> {
    let dialog = rfd::AsyncFileDialog::new().set_parent(&window);
    let Some(folder) = dialog
        .set_title("Choose the GarrysMod folder")
        .pick_folder()
        .await
    else {
        return Ok(false);
    };
    let picked = folder.path();
    // People often pick the folder inside.
    let found = [Some(picked), picked.parent()]
        .into_iter()
        .flatten()
        .find(|f| content::is_gmod(f));
    let gmod = found.ok_or("Garry's Mod is not in that folder. Pick the one named GarrysMod.")?;
    if let Some(file) = gmod_setting(&app) {
        let _ = fs::create_dir_all(file.parent().unwrap_or(Path::new("")));
        let _ = fs::write(file, gmod.to_string_lossy().as_bytes());
    }
    load_game(&app, Some(gmod.into()));
    Ok(true)
}

fn gmod_setting(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("gmod-folder.txt"))
}

/// The game's own files are ready when this returns. Workshop addons follow in the background.
fn load_game(app: &AppHandle, gmod: Option<PathBuf>) {
    let editor = app.state::<Editor>();
    let game = gmod.as_deref().map(Content::game).unwrap_or_default();
    *editor.content.write().unwrap_or_else(|e| e.into_inner()) = game;
    let status = GameStatus {
        workshop_loading: gmod.is_some(),
        gmod: gmod.clone(),
        addons: 0,
    };
    *lock(&editor.status) = status.clone();
    let _ = app.emit("game", status);
    let Some(gmod) = gmod else {
        return;
    };
    let app = app.clone();
    thread::spawn(move || {
        let cache = app
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| std::env::temp_dir());
        let packs = content::workshop(&gmod, &cache.join("workshop"));
        let editor = app.state::<Editor>();
        let mut status = lock(&editor.status);
        // Another folder was chosen in the meantime.
        if status.gmod.as_ref() != Some(&gmod) {
            return;
        }
        status.addons = packs.len();
        status.workshop_loading = false;
        let mut content = editor.content.write().unwrap_or_else(|e| e.into_inner());
        packs.into_iter().for_each(|p| content.add_pack(p));
        drop(content);
        let _ = app.emit("game", status.clone());
    });
}

fn main() {
    tauri::Builder::default()
        .manage(Editor::default())
        .setup(|app| {
            let app = app.handle();
            let chosen = gmod_setting(app).and_then(|f| fs::read_to_string(f).ok());
            let chosen = chosen.map(PathBuf::from).filter(|f| content::is_gmod(f));
            load_game(app, chosen.or_else(content::find_gmod));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_version,
            start_file,
            ask_open,
            open_map,
            save_map,
            save_map_as,
            game_status,
            load_material,
            load_model,
            choose_gmod
        ])
        .run(tauri::generate_context!())
        .expect("the editor window could not start");
}
