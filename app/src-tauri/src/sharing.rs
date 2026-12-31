//! Puts the open map on the Steam Workshop. Only the window can do this, never an AI helper.

use crate::{compile, found_gmod, lock, Editor, NO_MAP};
use base64::{prelude::BASE64_STANDARD, Engine};
use serde::Serialize;
use serde_json::json;
use share::known::{self, Shared};
use share::{Ask, Packed, Sent, Target, Uses};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// A map that was built with the best light and waits to be packed.
pub struct Ready {
    file: PathBuf,
    path: Option<PathBuf>,
    version: u64,
    when: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sharing {
    /// What the finished map is called.
    name: String,
    /// Where it is on the Workshop, when it is there.
    known: Option<Shared>,
    uses: Uses,
    /// When the finished map was built. Nothing when the map changed since then.
    built: Option<u64>,
    size: u64,
}

fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |t| t.as_secs())
}

fn list(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(data.join("workshop.json"))
}

/// The folder for this editor. Two of them must not mix up their maps.
fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(cache.join(format!("share/{}", std::process::id())))
}

pub fn clean(app: &AppHandle) {
    if let Ok(f) = folder(app) {
        let _ = fs::remove_dir_all(f);
    }
}

/// Editors that crashed leave their maps behind. No build takes two days.
fn clean_old(app: &AppHandle) {
    let mine = folder(app).ok();
    let all = mine.as_deref().and_then(Path::parent).map(fs::read_dir);
    let Some(Ok(all)) = all else { return };
    for f in all.flatten().filter(|f| Some(f.path()) != mine) {
        let age = f.metadata().and_then(|m| m.modified()).ok();
        let age = age.and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a.as_secs() > 2 * 24 * 60 * 60) {
            let _ = fs::remove_dir_all(f.path());
        }
    }
}

fn uses(editor: &Editor) -> Result<(Uses, String, Option<PathBuf>, u64), String> {
    let (map, path, version) = {
        let map = lock(&editor.desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.map().clone(), s.path.clone(), s.number())
    };
    let name = build::map_name(path.as_deref());
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let uses = share::find(&map, &scene::build(&map), &content, &name);
    Ok((uses, name, path, version))
}

#[tauri::command(async)]
pub fn share_state(app: AppHandle, editor: State<Editor>) -> Result<Sharing, String> {
    let (uses, name, path, version) = uses(&editor)?;
    let known = match &path {
        Some(p) => known::get(&list(&app)?, p),
        None => None,
    };
    let ready = lock(&editor.sharing);
    let ready = ready
        .as_ref()
        .filter(|r| r.path == path && r.version == version && r.file.is_file());
    let size = ready.and_then(|r| fs::metadata(&r.file).ok());
    Ok(Sharing {
        name,
        known,
        uses,
        built: ready.map(|r| r.when),
        size: size.map_or(0, |m| m.len()),
    })
}

/// Builds the map with the best light and keeps it here. It does not go into the game.
#[tauri::command(async)]
pub fn share_build(app: AppHandle, editor: State<Editor>) -> Result<build::Outcome, String> {
    let (path, version) = {
        let map = lock(&editor.desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.path.clone(), s.number())
    };
    clean_old(&app);
    let folder = folder(&app)?;
    let (outcome, file) = compile(true, false, &app, |built, _, name| {
        let to = folder.join(format!("{name}.bsp"));
        fs::create_dir_all(&folder)
            .and_then(|()| fs::copy(built, &to))
            .map_err(|e| format!("The finished map could not be kept. {e}"))?;
        Ok(to)
    })?;
    *lock(&editor.sharing) = file.map(|file| Ready {
        file,
        path,
        version,
        when: now(),
    });
    Ok(outcome)
}

fn picture(data: &str) -> Result<Vec<u8>, String> {
    let data = data.split_once(',').map_or(data, |(_, d)| d);
    let bytes = BASE64_STANDARD.decode(data);
    bytes.map_err(|_| "The picture is damaged.".into())
}

/// Returns the packed map, where the map itself is, and the groups that stayed out.
fn pack(app: &AppHandle, ask: &Ask, thumb: &str) -> Result<(Packed, PathBuf, Vec<String>), String> {
    let editor = app.state::<Editor>();
    let (uses, _, path, version) = uses(&editor)?;
    let path = path.ok_or("Save the map first, so it has a name.")?;
    let built = {
        let ready = lock(&editor.sharing);
        let ready = ready.as_ref();
        let ready = ready.filter(|r| r.path.as_ref() == Some(&path) && r.version == version);
        ready.map(|r| r.file.clone())
    };
    let built = built.ok_or("The map changed since it was built. Build it again.")?;
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let packed = share::pack(
        &found_gmod(&editor)?,
        &content,
        &built,
        &uses,
        ask,
        &picture(thumb)?,
        &folder(app)?.join("packed"),
    )?;
    let left = uses.groups.into_iter().map(|g| g.id);
    let left = left.filter(|id| !ask.with.contains(id)).collect();
    Ok((packed, path, left))
}

/// Keeps the packed map as a file, for people who upload it another way.
#[tauri::command]
pub async fn share_save(
    ask: Ask,
    thumb: String,
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Packed>, String> {
    let work = app.clone();
    let packed = tauri::async_runtime::spawn_blocking(move || pack(&work, &ask, &thumb));
    let (mut packed, path, _) = packed.await.map_err(|e| e.to_string())??;
    let name = packed.file.file_name().unwrap_or_default();
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title("Save the packed map")
        .add_filter("Garry's Mod addon", &["gma"])
        .set_file_name(name.to_string_lossy());
    if let Some(folder) = path.parent() {
        dialog = dialog.set_directory(folder);
    }
    let Some(to) = dialog.save_file().await else {
        return Ok(None);
    };
    fs::copy(&packed.file, to.path()).map_err(|e| format!("It could not be saved. {e}"))?;
    packed.file = to.path().into();
    Ok(Some(packed))
}

/// Uploads the map as a new page, or as the next version of `number`.
#[tauri::command(async)]
pub fn share_upload(
    ask: Ask,
    icon: Option<String>,
    thumb: String,
    number: Option<String>,
    news: String,
    app: AppHandle,
) -> Result<Sent, String> {
    // Pressing the button twice must not make two pages.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE
        .try_lock()
        .map_err(|_| "It is being uploaded already.")?;
    let tell = |text: &str, percent: Option<u8>| {
        let _ = app.emit("sharing", json!({ "text": text, "percent": percent }));
    };
    let icon = icon.map(|i| picture(&i)).transpose()?;
    if let Some(i) = &icon {
        share::picture::check(i)?;
    } else if number.is_none() {
        return Err("Your map needs a picture first.".into());
    }
    tell("Packing", None);
    let (packed, path, left) = pack(&app, &ask, &thumb)?;
    let picture = icon.map(|i| -> Result<PathBuf, String> {
        let to = packed.file.with_file_name("picture.jpg");
        fs::write(&to, i).map_err(|e| e.to_string())?;
        Ok(to)
    });
    let picture = picture.transpose()?;
    let target = match &number {
        Some(number) => Target::Update {
            number,
            news: &news,
        },
        None => Target::New,
    };
    let gmod = found_gmod(&app.state::<Editor>())?;
    let mut sent = share::upload(&gmod, &packed.file, picture.as_deref(), &target, &tell)?;
    if let Some(number) = &sent.number {
        let list = list(&app)?;
        let old = known::get(&list, &path).filter(|o| o.number == *number);
        let done = sent.error.is_none();
        let mut new = old.unwrap_or_default();
        new.number = number.clone();
        new.title = ask.title.trim().into();
        new.tags = ask.tags.clone();
        new.with = ask.with.clone();
        new.left = left;
        if done {
            new.when = Some(now());
            new.files = packed.files;
        }
        if let Err(e) = known::set(&list, &path, &new) {
            sent.error.get_or_insert(e);
        }
    }
    Ok(sent)
}

/// Opens a page on Steam: a map, an addon, or the rules someone has to accept.
#[tauri::command(async)]
pub fn share_open(number: Option<String>) -> Result<(), String> {
    let page = match number {
        Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            format!("filedetails/?id={n}")
        }
        Some(_) => return Err("That is not a Workshop number.".into()),
        None => "workshoplegalagreement".into(),
    };
    let page = format!("https://steamcommunity.com/sharedfiles/{page}");
    let open = std::process::Command::new(Path::new("explorer"))
        .arg(page)
        .spawn();
    open.map(|_| ()).map_err(|e| e.to_string())
}
