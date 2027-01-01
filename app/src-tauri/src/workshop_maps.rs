//! Finished maps in the window: from the Workshop or a file, and what they bring with them.
//! Only the window can do this, never an AI helper.

use crate::{content_of, found_gmod, lock, models, sharing, Editor};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use workshop::find::{self, Offer};
use workshop::steam::{self, Item};
use workshop::tools::{Tool, SOURCE, STEAM};
use workshop::Inside;

#[derive(Default)]
pub struct Finished {
    /// One at a time.
    job: Mutex<()>,
    stop: AtomicBool,
    /// The last download, for when an addon has several maps to choose from.
    last: Mutex<Option<(String, PathBuf)>>,
    /// The map that has what the open one is missing.
    offer: Mutex<Option<Offer>>,
    /// Goes up when the search starts again, and then the older one stops.
    looking: Mutex<std::sync::Arc<AtomicBool>>,
}

/// Each editor has its own, so two of them don't mix up their files.
fn work(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(cache.join(format!("opening/{}", std::process::id())))
}

fn tools(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(cache.join("tools"))
}

pub fn clean(app: &AppHandle) {
    app.state::<Editor>()
        .finished
        .stop
        .store(true, Ordering::Relaxed);
    if let Ok(f) = work(app) {
        let _ = std::fs::remove_dir_all(f);
    }
}

/// Where a finished map comes from.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum From {
    /// A link to a Workshop page, or its number.
    Link(String),
    File(PathBuf),
    /// The map that [`find_missing`] found.
    Found,
}

/// What a link leads to, and which programs have to be downloaded for it.
#[derive(Serialize)]
pub struct Seen {
    item: Option<Item>,
    needs: Vec<Tool>,
}

/// `files` is when only the textures and models are wanted.
#[tauri::command(async)]
pub fn look_at_map(from: From, files: bool, app: AppHandle) -> Result<Seen, String> {
    let gmod = found_gmod(&app.state::<Editor>()).ok();
    let mut needs = Vec::new();
    let item = match &from {
        From::Link(text) => {
            let number = steam::number(text).ok_or("That is not a link to a Workshop page.")?;
            let item = steam::look_up(&number, gmod.as_deref(), &work(&app)?.join("look"))?;
            if !item.here {
                needs.push(STEAM);
            }
            Some(item)
        }
        _ => None,
    };
    if !files {
        needs.push(SOURCE);
    }
    let home = tools(&app)?;
    needs.retain(|t| t.find(&home).is_none());
    Ok(Seen { item, needs })
}

/// How it went. Without a file there are several maps, and one has to be chosen.
#[derive(Default, Serialize)]
pub struct Brought {
    file: Option<PathBuf>,
    maps: Vec<String>,
    /// Its maker marked it as not to be taken apart.
    guarded: bool,
}

#[tauri::command(async)]
pub fn bring_map(
    from: From,
    files: bool,
    which: Option<String>,
    app: AppHandle,
) -> Result<Brought, String> {
    let editor = app.state::<Editor>();
    let own = &editor.finished;
    let _mine = own
        .job
        .try_lock()
        .map_err(|_| "A map is being opened already.")?;
    own.stop.store(false, Ordering::Relaxed);
    let work = work(&app)?;
    if !work.exists() {
        sharing::clean_old(Some(work.clone()));
    }
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let done = bring(&from, files, which.as_deref(), &work, &app);
    // Kept only while there is something to choose.
    if !done.as_ref().is_ok_and(|d| !d.maps.is_empty()) {
        *lock(&own.last) = None;
        let _ = std::fs::remove_dir_all(&work);
    }
    done
}

fn bring(
    from: &From,
    files: bool,
    which: Option<&str>,
    work: &Path,
    app: &AppHandle,
) -> Result<Brought, String> {
    let editor = app.state::<Editor>();
    let own = &editor.finished;
    let stop = &own.stop;
    let home = tools(app)?;
    let tell = |step: &str, part: Option<f64>| {
        let percent = part.map(|p| (p.clamp(0.0, 1.0) * 100.0).round());
        let _ = app.emit("bringing", json!({ "step": step, "percent": percent }));
    };
    let found = match from {
        From::Found => vec![lock(&own.offer)
            .as_ref()
            .ok_or("Look for it again.")?
            .map
            .clone()],
        From::File(file) => workshop::maps(file, &work.join("addon"))?,
        From::Link(text) => {
            let number = steam::number(text).ok_or("That is not a link to a Workshop page.")?;
            let gmod = found_gmod(&editor).ok();
            let last = lock(&own.last).clone().filter(|l| l.0 == number);
            let file = match last {
                Some((_, file)) => file,
                None => match steam::local(&number, gmod.as_deref()) {
                    Some(file) => file,
                    None => {
                        tell("tool", Some(0.0));
                        let ready = |p: f64| tell("tool", Some(p));
                        let program = STEAM.get(&home, work, stop, &ready)?;
                        let item = steam::look_up(&number, gmod.as_deref(), &work.join("look"))?;
                        // It gets itself ready first, and doesn't say how long that takes.
                        let part = |p: f64| tell("download", Some(p).filter(|p| *p > 0.0));
                        tell("download", None);
                        steam::download(&item, &program, &work.join("steam"), stop, &part)?
                    }
                },
            };
            *lock(&own.last) = Some((number, file.clone()));
            workshop::maps(&file, &work.join("addon"))?
        }
    };
    let map: &Inside = match which {
        Some(name) => found
            .iter()
            .find(|m| m.name == name)
            .ok_or("That map is not in it.")?,
        None if found.len() > 1 && !files => {
            return Ok(Brought {
                maps: found.into_iter().map(|m| m.name).collect(),
                ..Brought::default()
            })
        }
        None => &found[0],
    };
    let mut out = Brought::default();
    if !files {
        tell("tool", Some(0.0));
        let java = SOURCE.get(&home, work, stop, &|p| tell("tool", Some(p)))?;
        tell("blocks", None);
        let maps = &editor.desk.places.maps;
        let opened = workshop::take_apart(map, &java, maps, &work.join("blocks"), stop)?;
        out.file = Some(opened.file);
        out.guarded = opened.guarded;
    }
    tell("files", None);
    // An addon can have several maps that share their files unevenly.
    let all = if files && which.is_none() {
        &found[..]
    } else {
        std::slice::from_ref(map)
    };
    let mut kept = Vec::new();
    // Brushwork sees the files of an addon that Steam keeps here, unless it is an old one.
    let here = match from {
        From::Link(text) => {
            steam::number(text).and_then(|n| steam::local(&n, found_gmod(&editor).ok().as_deref()))
        }
        _ => None,
    };
    if here.as_ref() != Some(&map.file) {
        kept.extend(workshop::keep_addon(map, &editor.desk.kept(), stop)?);
    }
    for map in all {
        kept.extend(workshop::keep(map, &editor.desk.kept(), stop)?);
    }
    if files && kept.is_empty() {
        return Err("That map brings no textures or models of its own.".into());
    }
    {
        let mut content = editor
            .desk
            .content
            .write()
            .unwrap_or_else(|e| e.into_inner());
        kept.iter().for_each(|f| content.add_kept_file(f));
    }
    models::forget(&editor);
    // The window looks again for what was missing.
    let status = lock(&editor.status).clone();
    let _ = app.emit("game", status);
    Ok(out)
}

#[tauri::command]
pub fn stop_bring(editor: State<Editor>) {
    editor.finished.stop.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn ask_finished(window: WebviewWindow) -> Option<PathBuf> {
    let picked = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title("Choose the map that brings them")
        .add_filter("Finished maps and addons", &["bsp", "gma"])
        .pick_file()
        .await;
    picked.map(|f| f.path().into())
}

/// The map on this computer that has the most of what is missing.
#[derive(Serialize)]
pub struct Has {
    name: String,
    has: usize,
}

#[tauri::command(async)]
pub fn find_missing(materials: Vec<String>, props: Vec<String>, app: AppHandle) -> Option<Has> {
    let editor = app.state::<Editor>();
    let own = &editor.finished;
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *lock(&own.looking), stop.clone()).store(true, Ordering::Relaxed);
    let gmod = found_gmod(&editor).ok()?;
    let content = content_of(&editor);
    let missing = materials
        .iter()
        .map(|m| format!("materials/{m}.vmt"))
        .chain(props);
    let missing: Vec<String> = missing.filter(|m| !content.has(m)).collect();
    if missing.is_empty() {
        return None;
    }
    let path = lock(&editor.desk.map).as_ref()?.path.clone();
    let name = path
        .as_deref()
        .and_then(Path::file_stem)
        .unwrap_or_default();
    let cache = app.path().app_cache_dir().ok()?.join("workshop");
    let offer = find::best(&missing, &name.to_string_lossy(), &gmod, &cache, &stop);
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let has = offer.as_ref().map(|o| Has {
        name: o.map.name.clone(),
        has: o.has,
    });
    *lock(&own.offer) = offer;
    has
}
