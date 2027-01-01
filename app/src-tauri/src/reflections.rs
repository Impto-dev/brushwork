//! Reflections: the pictures the game takes, and where they are kept.

use crate::{content_of, found_gmod, lock, Editor, NO_MAP};
use build::reflect::{self, State as Reflections};
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};
use vmf::Document;

/// The map that was put in the game last.
pub struct Played {
    pub name: String,
    pub map: Document,
    pub path: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Found {
    #[serde(flatten)]
    state: Reflections,
    /// The game has the map as it is now.
    built: bool,
}

/// Where the pictures of a map are kept. A map without a file has a place until it gets one.
pub fn folder(app: &AppHandle, path: Option<&Path>) -> Option<PathBuf> {
    let data = app.path().app_data_dir().ok()?.join("reflections");
    Some(match path {
        Some(p) => reflect::folder(&data, p),
        None => data.join(format!("unsaved-{}", std::process::id())),
    })
}

/// Throws away the pictures of a map that was never saved.
pub fn clean(app: &AppHandle) {
    if let Some(f) = folder(app, None) {
        let _ = fs::remove_dir_all(f);
    }
}

/// The map got another file. Its pictures go along.
pub fn moved(app: &AppHandle, old: Option<&Path>, new: &Path) {
    let (Some(from), Some(to)) = (folder(app, old), folder(app, Some(new))) else {
        return;
    };
    if from == to {
        return;
    }
    // There may be pictures of another map that had this file before.
    let _ = fs::remove_dir_all(&to);
    let all = fs::read_dir(&from).into_iter().flatten().flatten();
    for f in all {
        let _ = fs::create_dir_all(&to);
        let _ = fs::copy(f.path(), to.join(f.file_name()));
    }
    if old.is_none() {
        clean(app);
    }
}

/// How it is with the reflections. Nothing when a newer look was asked for.
#[tauri::command(async)]
pub fn reflections(app: AppHandle, editor: State<Editor>) -> Result<Option<Found>, String> {
    let ticket = editor.reflecting.fetch_add(1, Ordering::Relaxed) + 1;
    let (map, path) = {
        let map = lock(&editor.desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.map().clone(), s.path.clone())
    };
    let content = content_of(&editor);
    let is_old = || editor.reflecting.load(Ordering::Relaxed) != ticket;
    let clear = |m: &str| build::leak::is_clear(&content, m);
    let kept = folder(&app, path.as_deref());
    let state = reflect::state(&map, &content, kept.as_deref(), &clear, &is_old);
    let maps = found_gmod(&editor).ok().map(|g| g.join("garrysmod/maps"));
    let there = |name: &str| {
        let maps = maps.as_ref();
        maps.is_some_and(|m| m.join(format!("{name}.bsp")).is_file())
    };
    let played = lock(&editor.played);
    let built = played
        .as_ref()
        .is_some_and(|p| p.path == path && there(&p.name) && p.map.to_bytes() == map.to_bytes());
    Ok((!is_old()).then_some(Found { state, built }))
}

/// Lets the game take the pictures for the map that was built last. Says whether the game is
/// still open.
#[tauri::command(async)]
pub fn make_reflections(
    hdr: bool,
    plain: bool,
    close: bool,
    app: AppHandle,
    editor: State<Editor>,
) -> Result<bool, String> {
    let _one = editor
        .desk
        .building
        .try_lock()
        .map_err(|_| "A map is being built already.")?;
    editor.stop_building.store(false, Ordering::Relaxed);
    let (name, map, path) = {
        let played = lock(&editor.played);
        let p = played.as_ref().ok_or("Build the map first.")?;
        (p.name.clone(), p.map.clone(), p.path.clone())
    };
    let gmod = found_gmod(&editor)?;
    let maps = gmod.join("garrysmod/maps");
    let file = maps.join(format!("{name}.bsp"));
    if !file.is_file() {
        return Err("The map is no longer in the game. Press Play to build it again.".into());
    }
    let points = map.blocks("entity");
    let points = points.filter(|e| {
        let class = e.get("classname").unwrap_or_default();
        class.eq_ignore_ascii_case("env_cubemap")
    });
    let settings = reflect::Settings {
        gmod: &gmod,
        name: &name,
        hdr,
        plain,
        close,
        points: points.count(),
    };
    let tell = |step: reflect::Step, tenths: u8| {
        let _ = app.emit("reflecting", json!({ "step": step, "tenths": tenths }));
    };
    let open = reflect::take(&settings, &editor.stop_building, &tell);
    // Also when it was stopped halfway: the map is still ours.
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    build::install::changed(&maps, &name, &data.join("our-maps.json"));
    let open = open?;
    let kept = folder(&app, path.as_deref()).ok_or("There is no place to keep the reflections.")?;
    if reflect::keep(&file, &map, &kept)? == 0 {
        return Err("The game took no pictures.".into());
    }
    // The one for the Workshop was built without them.
    *lock(&editor.sharing) = None;
    Ok(open)
}
