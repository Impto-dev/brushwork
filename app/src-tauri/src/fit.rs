//! Maps that are too big for the game: counted with the game's own compiler, and made to fit.

use crate::{content_of, found_gmod, lock, models::swapped, Editor, NO_MAP};
use build::fit::{self, Fit};
use serde_json::json;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Counting {
    /// One at a time.
    job: Mutex<()>,
    stop: AtomicBool,
}

pub fn stop(editor: &Editor) {
    editor.counting.stop.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub fn stop_fit(editor: State<Editor>) {
    stop(&editor);
}

/// Whether the game can build the map, and what would make it fit. Nothing when it was stopped.
/// `likely` is for a map that was just made to fit.
#[tauri::command(async)]
pub fn map_fit(likely: bool, app: AppHandle) -> Result<Option<Fit>, String> {
    let editor = app.state::<Editor>();
    // An older count has no use any more.
    stop(&editor);
    let _mine = lock(&editor.counting.job);
    editor.counting.stop.store(false, Ordering::Relaxed);
    let map = lock(&editor.desk.map).as_ref().ok_or(NO_MAP)?.map().clone();
    let gmod = found_gmod(&editor)?;
    let content = content_of(&editor);
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let settings = build::Settings {
        gmod: &gmod,
        // Two editors must not count in the same place.
        folder: &cache.join(format!("count/{}", std::process::id())),
        name: "count",
        full: false,
        anyway: true,
        solid: &build::solid_kinds(&gmod),
    };
    let tell = |tries: usize| {
        let _ = app.emit("fitting", json!({ "step": "count", "tries": tries }));
    };
    let stop = &editor.counting.stop;
    let found = fit::look(&map, &content, &settings, stop, likely, &tell);
    let _ = fs::remove_dir_all(settings.folder);
    match found {
        Err(e) if e == build::STOPPED => Ok(None),
        found => found.map(Some),
    }
}

/// Turns groups of detail into props, as one change.
#[tauri::command(async)]
pub fn fit_to_props(groups: Vec<(String, Vec<u32>)>, app: AppHandle) -> Result<Response, String> {
    swapped(&app, "Make the map fit", |map, library, with| {
        let keys: Vec<u32> = groups.iter().flat_map(|g| g.1.clone()).collect();
        if !fit::is_detail(map, &keys) || !fit::apart(&groups) {
            return Err("The map changed since it was counted. Count it again.".into());
        }
        let tell = |done: usize, of: usize| {
            let step = json!({ "step": "props", "done": done, "of": of });
            let _ = app.emit("fitting", step);
        };
        models::brushes::many(map, &groups, library, with, &tell)
    })
}
