//! Models from Blender and other programs: read, looked at, made and put in the map.

use crate::{found_gmod, lock, reply, whole, Editor, NO_MAP};
use base64::{prelude::BASE64_STANDARD, Engine};
use models::brushes::Swapped;
use models::{Card, Library, Settings, Shape, Use, With};
use scene::math::Vec3;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{ipc::Response, AppHandle, Manager, State, WebviewWindow};

type Stamp = (u64, u64);

struct Read {
    file: PathBuf,
    stamp: Stamp,
    shape: Shape,
}

#[derive(Default)]
pub struct Models {
    /// The file read last, because Blender takes a few seconds to open one.
    last: Mutex<Option<Arc<Read>>>,
    /// One at a time.
    job: Mutex<()>,
    stop: AtomicBool,
    /// Versions of files that did not work. They wait until they are saved again.
    bad: Mutex<HashMap<String, Stamp>>,
}

fn library(editor: &Editor) -> Library {
    Library {
        folder: editor.desk.models(),
    }
}

/// Each editor has its own, so two of them don't mix up their files.
fn work(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(cache.join(format!("models/{}", std::process::id())))
}

pub fn clean(app: &AppHandle) {
    if let Ok(f) = work(app) {
        let _ = std::fs::remove_dir_all(f);
    }
}

fn gone(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    format!("{name} is not there any more. It may have been moved or renamed.")
}

/// Reads the file, unless it is the one from last time and has not changed.
fn shape(app: &AppHandle, file: &Path) -> Result<Arc<Read>, String> {
    let own = &app.state::<Editor>().own;
    let stamp = models::stamp(file).ok_or_else(|| gone(file))?;
    let last = lock(&own.last).clone();
    if let Some(r) = last.filter(|r| r.file == file && r.stamp == stamp) {
        return Ok(r);
    }
    let shape = models::read(file, &work(app)?.join("read"), &own.stop)?;
    let read = Arc::new(Read {
        file: file.into(),
        stamp,
        shape,
    });
    *lock(&own.last) = Some(read.clone());
    Ok(read)
}

/// Makes the model, and forgets what the old one looked like.
fn make(app: &AppHandle, file: &Path, settings: &Settings) -> Result<Card, String> {
    let editor = app.state::<Editor>();
    let gmod = found_gmod(&editor)?;
    let read = shape(app, file)?;
    let content = crate::content_of(&editor);
    let with = With {
        gmod: &gmod,
        content: &content,
        work: &work(app)?.join("make"),
        stop: &editor.own.stop,
    };
    let card = library(&editor).bring(file, read.stamp, &read.shape, settings, &with)?;
    forget(&editor);
    Ok(card)
}

pub fn forget(editor: &Editor) {
    lock(&editor.models).clear();
    editor.shapes.clear();
    editor.desk.forget();
}

/// Somebody is waiting for this one, so it goes before anything else.
fn first<T>(app: &AppHandle, job: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let own = &app.state::<Editor>().own;
    own.stop.store(true, Ordering::Relaxed);
    let _mine = lock(&own.job);
    own.stop.store(false, Ordering::Relaxed);
    job()
}

/// The models that were brought in, and where they are in the game's folders.
#[derive(Serialize)]
pub struct Own {
    home: String,
    cards: Vec<Card>,
}

#[tauri::command(async)]
pub fn own_models(editor: State<Editor>) -> Own {
    let library = library(&editor);
    let cards = library.cards();
    // Looking must not leave anything on the disk.
    let home = if cards.is_empty() {
        String::new()
    } else {
        library.home().unwrap_or_default()
    };
    Own { home, cards }
}

#[tauri::command]
pub async fn ask_model(window: WebviewWindow) -> Option<PathBuf> {
    let picked = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title("Choose your model")
        .add_filter("3D models", &models::KINDS)
        .pick_file()
        .await;
    picked.map(|f| f.path().into())
}

#[tauri::command(async)]
pub fn has_blender() -> bool {
    models::blender::find().is_some()
}

/// Everything in a file, to look at before it is made.
#[tauri::command(async)]
pub fn read_model(file: PathBuf, app: AppHandle) -> Result<Response, String> {
    if !work(&app)?.exists() {
        crate::sharing::clean_old(work(&app).ok());
    }
    let read = first(&app, || shape(&app, &file))?;
    let library = library(&app.state::<Editor>());
    let card = library.cards().into_iter().find(|c| c.file == file);
    let mut numbers: Vec<f32> = Vec::new();
    let mut objects = Vec::new();
    for o in &read.shape.objects {
        let start = numbers.len() / 8;
        let mut order: Vec<_> = o.tris.iter().collect();
        order.sort_by_key(|t| t.paint);
        let mut groups: Vec<[usize; 3]> = Vec::new();
        for t in order {
            let at = numbers.len() / 8;
            match groups.last_mut() {
                Some(g) if g[0] == t.paint => g[2] += 3,
                _ => groups.push([t.paint, at, 3]),
            }
            for i in 0..3 {
                let all = t.at[i].iter().chain(&t.normal[i]).chain(&t.uv[i]);
                numbers.extend(all.map(|n| *n as f32));
            }
        }
        objects.push(
            json!({ "name": o.name, "triangles": o.tris.len(), "start": start, "groups": groups }),
        );
    }
    let paints = read.shape.paints.iter().map(|p| {
        let picture = models::small(p).map(|png| format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png)));
        json!({ "name": p.name, "color": p.color, "picture": picture, "see": p.see, "twoSided": p.two_sided })
    });
    let head = json!({
        "file": file,
        "objects": objects,
        "paints": paints.collect::<Vec<_>>(),
        "notes": read.shape.notes,
        "fresh": card.as_ref().is_some_and(|c| c.stamp == read.stamp),
        "card": card,
        "length": numbers.len(),
    });
    Ok(Response::new(reply::numbers(&head, &numbers)))
}

/// What players bump into and which blocks it becomes, in map units around where it is placed.
#[tauri::command(async)]
pub fn model_parts(file: PathBuf, settings: Settings, app: AppHandle) -> Result<Response, String> {
    let read = first(&app, || shape(&app, &file))?;
    let base = models::base(&read.shape, &settings);
    let all = models::sized(&read.shape, &settings, base);
    let mut numbers = Vec::new();
    let mut add = |hull: &models::Hull| {
        let corners = hull.sides.iter().flatten();
        numbers.extend(corners.flat_map(|i| hull.points[*i]).map(|n| n as f32));
        hull.sides.len() * 3
    };
    let bumps: Vec<usize> = models::bumps(&all, settings.bump)
        .iter()
        .map(&mut add)
        .collect();
    let mut blocks = Vec::new();
    for (_, o) in all.iter().filter(|(u, _)| *u == Use::Blocks) {
        for part in models::blocks(o) {
            blocks.push((o.name.clone(), add(&part.hull)));
        }
    }
    let head = json!({ "base": base, "bumps": bumps, "blocks": blocks, "length": numbers.len() });
    Ok(Response::new(reply::numbers(&head, &numbers)))
}

#[tauri::command(async)]
pub fn make_model(file: PathBuf, settings: Settings, app: AppHandle) -> Result<Card, String> {
    first(&app, || make(&app, &file, &settings))
}

#[tauri::command]
pub fn stop_model(editor: State<Editor>) {
    editor.own.stop.store(true, Ordering::Relaxed);
}

/// A file was saved again.
#[derive(Serialize)]
pub struct Newer {
    card: Option<Card>,
    /// Why there is no new model.
    error: String,
    name: String,
}

/// Makes these models again if their files were saved since. The window asks every second or so.
#[tauri::command(async)]
pub fn follow_models(names: Vec<String>, app: AppHandle) -> Vec<Newer> {
    let editor = app.state::<Editor>();
    let own = &editor.own;
    let Ok(_mine) = own.job.try_lock() else {
        return Vec::new();
    };
    // Left over from a job that ended before it heard of it.
    own.stop.store(false, Ordering::Relaxed);
    let library = library(&editor);
    let mut out = Vec::new();
    for name in library.changed(&names) {
        let Some(card) = library.card(&name) else {
            continue;
        };
        let stamp = models::stamp(&card.file).unwrap_or_default();
        if lock(&own.bad).get(&name) == Some(&stamp) {
            continue;
        }
        let (card, error) = match make(&app, &card.file, &card.settings) {
            Ok(c) => (Some(c), String::new()),
            // Something else was more urgent. This one comes round again.
            Err(e) if e == "Stopped." => break,
            Err(e) => {
                lock(&own.bad).insert(name.clone(), stamp);
                (None, e)
            }
        };
        out.push(Newer { card, error, name });
    }
    out
}

/// The version before the last one, or that one again.
#[tauri::command(async)]
pub fn model_back(name: String, app: AppHandle) -> Result<Card, String> {
    first(&app, || {
        let editor = app.state::<Editor>();
        let card = library(&editor).back(&name)?;
        forget(&editor);
        Ok(card)
    })
}

#[tauri::command(async)]
pub fn follow_file(name: String, on: bool, editor: State<Editor>) -> Result<Card, String> {
    let library = library(&editor);
    let mut card = library.card(&name).ok_or("That model is gone.")?;
    card.follow = on;
    library.keep(&card)?;
    Ok(card)
}

#[tauri::command(async)]
pub fn open_in_blender(name: String, editor: State<Editor>) -> Result<(), String> {
    let card = library(&editor).card(&name).ok_or("That model is gone.")?;
    if !card.file.is_file() {
        return Err(gone(&card.file));
    }
    models::blender::show(&card.file)
}

/// Puts a model with blocks or ladders in the map, as one change.
#[tauri::command(async)]
pub fn place_model(
    name: String,
    class: String,
    origin: Vec3,
    values: Vec<(String, String)>,
    editor: State<Editor>,
) -> Result<Response, String> {
    let library = library(&editor);
    let card = library.card(&name).ok_or("That model is gone.")?;
    let home = library.home()?;
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    let done = models::place(s.map(), &card, &home, &class, origin, &values)?;
    s.put(&format!("Add {}", card.name.replace('_', " ")), &done);
    Ok(whole(s, done.select))
}

/// Turns brushes into props that look the same, as one change.
#[tauri::command(async)]
pub fn brushes_to_props(keys: Vec<u32>, name: String, app: AppHandle) -> Result<Response, String> {
    swapped(&app, "Turn brushes into a prop", |map, library, with| {
        models::brushes::props(map, &keys, &name, library, with)
    })
}

/// Has `make` swap brushes for props in a copy of the map, because each prop takes a few seconds.
pub fn swapped(
    app: &AppHandle,
    what: &str,
    make: impl FnOnce(&vmf::Document, &Library, &With) -> Result<Swapped, String>,
) -> Result<Response, String> {
    first(app, || {
        let editor = app.state::<Editor>();
        let gmod = found_gmod(&editor)?;
        let content = crate::content_of(&editor);
        let (map, number) = {
            let map = lock(&editor.desk.map);
            let s = map.as_ref().ok_or(NO_MAP)?;
            (s.map().clone(), s.number())
        };
        let library = library(&editor);
        let with = With {
            gmod: &gmod,
            content: &content,
            work: &work(app)?.join("make"),
            stop: &editor.own.stop,
        };
        let made = make(&map, &library, &with)?;
        let mut open = lock(&editor.desk.map);
        let s = open
            .as_mut()
            .ok_or(NO_MAP)
            .inspect_err(|_| made.forget(&library))?;
        if s.number() != number {
            made.forget(&library);
            return Err("The map changed in the meantime. Try again.".into());
        }
        s.put(what, &made.map);
        let reply = whole(s, made.map.select.clone());
        drop(open);
        forget(&editor);
        Ok(reply)
    })
}
