// No console window next to the editor in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fit;
mod help;
mod helper;
mod models;
mod recovery;
mod reflections;
mod reply;
mod sharing;
mod workshop_maps;

use content::{model::Model, parts, Content};
use desk::{Desk, Game, Places, APP};
use edit::Command;
use recovery::{Found, Recovery};
use serde::{Deserialize, Serialize};
use serde_json::json;
use session::scripts::{self, Report};
use session::{props, Session};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use std::{fs, thread};
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State, WebviewWindow, WindowEvent};

struct Editor {
    /// The open map and the game's files. A helper uses the same ones as the window.
    desk: Desk,
    helper: helper::Helper,
    recovery: Mutex<Option<Recovery>>,
    status: Mutex<GameStatus>,
    stop_building: AtomicBool,
    /// Counting how full a big map is.
    counting: fit::Counting,
    /// The map with the change that is being tried out, to light that too.
    trying: Mutex<Option<vmf::Document>>,
    /// Models read for the light.
    models: Mutex<picture::Store>,
    /// What props are made of when they bump into things.
    shapes: props::Shapes,
    /// Goes up when another fall is asked for, and then the older one stops.
    falling: AtomicUsize,
    /// The map that was built for the Workshop.
    sharing: Mutex<Option<sharing::Ready>>,
    /// Goes up when newer light is asked for, and then older light stops.
    light: AtomicUsize,
    /// The same for looking for holes.
    leaks: AtomicUsize,
    /// And for reflections.
    reflecting: AtomicUsize,
    /// What the game has to play.
    played: Mutex<Option<reflections::Played>>,
    /// Models from Blender and the like.
    own: models::Models,
    /// Maps that are being taken apart.
    finished: workshop_maps::Finished,
}

impl Editor {
    fn new() -> Editor {
        let own = |folder: Option<PathBuf>| folder.unwrap_or_else(std::env::temp_dir);
        Editor {
            desk: Desk::live(Places {
                maps: own(dirs::document_dir()).join("Brushwork"),
                scripts: own(dirs::config_dir()).join(APP).join("scripts"),
                cache: own(dirs::data_local_dir()).join(APP),
            }),
            helper: Default::default(),
            recovery: Mutex::default(),
            status: Mutex::default(),
            stop_building: AtomicBool::default(),
            counting: Default::default(),
            trying: Mutex::default(),
            models: Mutex::default(),
            shapes: Default::default(),
            falling: AtomicUsize::default(),
            sharing: Mutex::default(),
            light: AtomicUsize::default(),
            leaks: AtomicUsize::default(),
            reflecting: AtomicUsize::default(),
            played: Mutex::default(),
            own: Default::default(),
            finished: Default::default(),
        }
    }
}

#[derive(Default, Clone, Serialize)]
struct GameStatus {
    /// Where Garry's Mod is, if it was found.
    gmod: Option<PathBuf>,
    /// Workshop addons are still being listed.
    workshop_loading: bool,
    addons: usize,
    /// Games that are installed, but not ticked in Garry's Mod.
    idle: Vec<String>,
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

fn map_dialog(window: &WebviewWindow, kinds: &[&str]) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new()
        .set_parent(window)
        .add_filter("Maps", kinds)
}

#[tauri::command]
async fn ask_open(window: WebviewWindow) -> Option<PathBuf> {
    let picked = map_dialog(&window, &["vmf", "vmx", "bsp", "gma"])
        .set_title("Open a map")
        .pick_file()
        .await;
    picked.map(|f| f.path().into())
}

const NO_MAP: &str = "No map is open.";

/// Everything in the map, ready to draw, and what the buttons need to know.
fn whole(s: &Session, select: Option<Vec<u32>>) -> Response {
    let about = json!({
        "path": s.path,
        "changed": s.changed(),
        "undo": s.undo_name(),
        "redo": s.redo_name(),
        "done": s.done(),
        "versions": s.versions(),
        "select": select,
        "groups": edit::groups(s.map()),
        "leaveOut": s.map().leaves_hidden_out(),
    });
    Response::new(reply::scene(&scene::build(s.map()), about))
}

/// Makes this the open map. The old one is gone, so the window asks first if it has changes.
fn show(editor: &Editor, s: Session) -> Response {
    let reply = whole(&s, Some(Vec::new()));
    let mut map = lock(&editor.desk.map);
    if let Some(r) = lock(&editor.recovery).as_mut() {
        r.clear();
    }
    *map = Some(s);
    reply
}

#[tauri::command(async)]
fn open_map(path: PathBuf, editor: State<Editor>) -> Result<Response, String> {
    Ok(show(&editor, Session::open(&path)?))
}

#[tauri::command(async)]
fn new_map(app: AppHandle, editor: State<Editor>) -> Response {
    reflections::clean(&app);
    show(&editor, Session::new_map())
}

/// A change to the map: a script, or one of the editor's own commands.
#[derive(Deserialize)]
#[serde(untagged)]
enum Change {
    Script {
        script: String,
        #[serde(flatten)]
        call: script::Call,
    },
    Edit(Command),
}

fn run_script(
    app: &AppHandle,
    map: &vmf::Document,
    id: &str,
    call: &script::Call,
) -> Result<(edit::Applied, Report), String> {
    let folder = scripts_folder(app)?;
    let code = scripts::code(&folder, id)?;
    let content = &app.state::<Editor>().desk.content;
    scripts::run(scripts::is_borrowed(id), &code, map, call, content, &folder)
}

/// What a change would do, without doing it. Only the changed things are sent.
#[tauri::command(async)]
fn preview(change: Change, app: AppHandle, editor: State<Editor>) -> Result<Response, String> {
    // A copy, so a slow preview never holds up saving.
    let map = lock(&editor.desk.map).as_ref().ok_or(NO_MAP)?.map().clone();
    let (done, report) = match &change {
        Change::Edit(command) => (edit::apply(&map, command)?, None),
        Change::Script { script, call } => {
            let (done, report) = run_script(&app, &map, script, call)?;
            (done, Some(report))
        }
    };
    let hide: HashSet<&u32> = done.changed.union(&done.removed).collect();
    let scene = scene::build_only(&done.map, &done.changed);
    let about = json!({ "hide": hide, "report": report });
    let reply = reply::scene(&scene, about);
    *lock(&editor.trying) = Some(done.map);
    Ok(Response::new(reply))
}

/// The light in the map, for the 3D view. `trying` is with the change that is shown but not made.
#[tauri::command(async)]
fn light_map(
    fine: bool,
    shadows: bool,
    off: bool,
    trying: bool,
    editor: State<Editor>,
) -> Result<Response, String> {
    let mine = editor.light.fetch_add(1, Ordering::Relaxed) + 1;
    let map = if trying {
        lock(&editor.trying).clone()
    } else {
        *lock(&editor.trying) = None;
        lock(&editor.desk.map).as_ref().map(|s| s.map().clone())
    };
    let scene = scene::build(&map.ok_or(NO_MAP)?);
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let ask = picture::bake::Ask { fine, shadows, off };
    let stop = || editor.light.load(Ordering::Relaxed) != mine;
    let light = picture::bake::bake(&scene, &content, &editor.models, &ask, &stop);
    Ok(Response::new(reply::light(light.as_ref())))
}

#[tauri::command(async)]
fn edit_map(change: Change, app: AppHandle, editor: State<Editor>) -> Result<Response, String> {
    let (script, call) = match change {
        Change::Edit(command) => {
            let mut map = lock(&editor.desk.map);
            let s = map.as_mut().ok_or(NO_MAP)?;
            let done = s.edit(&command)?;
            return Ok(whole(s, done.select));
        }
        Change::Script { script, call } => (script, call),
    };
    // It works on a copy, so a slow script never holds up saving.
    let (copy, number) = {
        let map = lock(&editor.desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.map().clone(), s.number())
    };
    let (done, report) = run_script(&app, &copy, &script, &call)?;
    if done.changed.is_empty() && done.removed.is_empty() {
        return Err(format!("{} changed nothing.", report.name));
    }
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    if s.number() != number {
        return Err("The map changed in the meantime. Try again.".into());
    }
    s.put(&report.name, &done);
    Ok(whole(s, done.select))
}

/// How to get things onto the floor, the ceiling or a wall. The window makes the change.
#[tauri::command(async)]
fn rest_things(
    keys: Vec<u32>,
    way: fall::Way,
    lean: bool,
    editor: State<Editor>,
) -> Result<serde_json::Value, String> {
    let map = lock(&editor.desk.map)
        .as_ref()
        .ok_or(NO_MAP)?
        .map()
        .as_built();
    let content = &editor.desk.content;
    let (list, lost) = props::rest(&map, content, &editor.shapes, &keys, way, lean);
    Ok(json!({ "list": list, "lost": lost }))
}

/// The parts of a prop you can't walk through, for the window to walk around in.
#[tauri::command(async)]
fn prop_shape(path: String, editor: State<Editor>) -> Vec<Vec<[f32; 3]>> {
    editor.shapes.parts(&editor.desk.content, &path)
}

/// Works out how props fall, for the window to show.
#[tauri::command(async)]
fn drop_props(ask: fall::Ask, editor: State<Editor>) -> Result<Response, String> {
    let mine = editor.falling.fetch_add(1, Ordering::Relaxed) + 1;
    let map = lock(&editor.desk.map)
        .as_ref()
        .ok_or(NO_MAP)?
        .map()
        .as_built();
    let stop = || editor.falling.load(Ordering::Relaxed) != mine;
    let done = props::drop(&map, &editor.desk.content, &editor.shapes, &ask, &stop)?;
    Ok(Response::new(reply::fall(&done)))
}

fn scripts_folder(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(data.join("scripts"))
}

#[tauri::command(async)]
fn list_scripts(app: AppHandle) -> Result<Vec<scripts::Listed>, String> {
    Ok(scripts::list(&scripts_folder(&app)?))
}

#[tauri::command(async)]
fn read_script(id: String, app: AppHandle) -> Result<String, String> {
    scripts::code(&scripts_folder(&app)?, &id)
}

/// Gives back the name it was saved under, which is new for a ready-made script.
#[tauri::command(async)]
fn save_script(id: String, code: String, app: AppHandle) -> Result<String, String> {
    scripts::save(&scripts_folder(&app)?, &id, &code)
}

#[tauri::command(async)]
fn new_script(app: AppHandle) -> Result<String, String> {
    scripts::create(&scripts_folder(&app)?)
}

fn script_dialog(window: &WebviewWindow, title: &str) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new()
        .set_parent(window)
        .set_title(title)
        .add_filter("Brushwork scripts", &["lua"])
}

#[tauri::command]
async fn ask_script(window: WebviewWindow) -> Option<PathBuf> {
    let picked = script_dialog(&window, "Bring in a script")
        .pick_file()
        .await;
    picked.map(|f| f.path().into())
}

/// What a script from somebody else says it is, from a file or from text.
#[tauri::command(async)]
fn look_at_script(file: Option<PathBuf>, text: Option<String>) -> Result<scripts::Seen, String> {
    match (file, text) {
        (Some(f), _) => scripts::look_at(&f),
        (None, text) => scripts::look_at_text(&text.unwrap_or_default()),
    }
}

/// Puts it on the shelf. Gives back its name there.
#[tauri::command(async)]
fn bring_script(name: String, code: String, app: AppHandle) -> Result<String, String> {
    scripts::bring(&scripts_folder(&app)?, &name, &code)
}

#[tauri::command(async)]
fn drop_script(id: String, app: AppHandle) -> Result<(), String> {
    scripts::drop_borrowed(&scripts_folder(&app)?, &id)
}

/// The code to give away. Without `by` it stays as it is.
fn to_share(app: &AppHandle, id: &str, by: Option<String>) -> Result<String, String> {
    let code = scripts::code(&scripts_folder(app)?, id)?;
    Ok(by.map_or(code.clone(), |by| scripts::signed(&code, &by)))
}

#[tauri::command(async)]
fn script_to_share(id: String, by: Option<String>, app: AppHandle) -> Result<String, String> {
    to_share(&app, &id, by)
}

/// Saves a script as a file to give away. Gives back its name, or nothing when it was called off.
#[tauri::command]
async fn share_script(
    id: String,
    by: Option<String>,
    window: WebviewWindow,
) -> Result<Option<String>, String> {
    let code = to_share(window.app_handle(), &id, by)?;
    let name = id.rsplit(':').next().unwrap_or("script");
    let picked = script_dialog(&window, "Save the script to share")
        .set_file_name(format!("{name}.lua"))
        .save_file()
        .await;
    let Some(file) = picked else {
        return Ok(None);
    };
    session::write_safely(file.path(), code.as_bytes())
        .map_err(|e| format!("The script was not saved. {e}"))?;
    Ok(Some(file.file_name()))
}

/// Shows the user's own scripts in Explorer.
#[tauri::command(async)]
fn open_scripts(app: AppHandle) -> Result<(), String> {
    let folder = scripts_folder(&app)?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let opened = std::process::Command::new("explorer").arg(folder).spawn();
    opened.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn undo(redo: bool, editor: State<Editor>) -> Result<Response, String> {
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    if redo {
        s.redo();
    } else {
        s.undo();
    }
    Ok(whole(s, None))
}

#[tauri::command(async)]
fn save_map(editor: State<Editor>) -> Result<(), String> {
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    s.save()?;
    keep(&editor, s);
    Ok(())
}

/// Returns the new path, or nothing when the user changed their mind.
#[tauri::command]
async fn save_map_as(
    window: WebviewWindow,
    editor: State<'_, Editor>,
) -> Result<Option<PathBuf>, String> {
    let old = lock(&editor.desk.map).as_ref().ok_or(NO_MAP)?.path.clone();
    let mut dialog = map_dialog(&window, &["vmf", "vmx"]).set_title("Save the map as");
    let name = old.as_deref().and_then(Path::file_name);
    dialog = dialog.set_file_name(name.map_or("new_map.vmf".into(), |n| n.to_string_lossy()));
    if let Some(folder) = old.as_deref().and_then(Path::parent) {
        dialog = dialog.set_directory(folder);
    }
    let Some(file) = dialog.save_file().await else {
        return Ok(None);
    };
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    s.save_as(file.path())?;
    reflections::moved(window.app_handle(), old.as_deref(), file.path());
    keep(&editor, s);
    Ok(Some(file.path().into()))
}

fn keep(editor: &Editor, s: &Session) {
    if let Some(r) = lock(&editor.recovery).as_mut() {
        if let Err(e) = r.keep(s) {
            eprintln!("could not keep a copy of unsaved work: {e}");
        }
    }
}

#[tauri::command]
fn found_work(editor: State<Editor>) -> Vec<Found> {
    lock(&editor.recovery)
        .as_ref()
        .map(Recovery::found)
        .unwrap_or_default()
}

const NO_COPY: &str = "That copy is gone.";

#[tauri::command(async)]
fn forget_work(folder: PathBuf, editor: State<Editor>) -> Result<(), String> {
    lock(&editor.recovery)
        .as_ref()
        .ok_or(NO_COPY)?
        .forget(&folder)
}

/// Opens work that was left behind.
#[tauri::command(async)]
fn restore_work(folder: PathBuf, editor: State<Editor>) -> Result<Response, String> {
    let s = lock(&editor.recovery)
        .as_ref()
        .ok_or(NO_COPY)?
        .restore(&folder)?;
    let reply = show(&editor, s);
    // Keep our own copy before letting go of the old one.
    let map = lock(&editor.desk.map);
    if let (Some(s), Some(r)) = (map.as_ref(), lock(&editor.recovery).as_mut()) {
        if r.keep(s).is_ok() {
            let _ = r.forget(&folder);
        }
    }
    Ok(reply)
}

/// How full the map is, before it is built.
#[tauri::command(async)]
fn map_room(editor: State<Editor>) -> Result<build::room::Room, String> {
    let map = lock(&editor.desk.map).as_ref().ok_or(NO_MAP)?.map().clone();
    let mut room = build::room::look(&map);
    let content = content_of(&editor);
    // Only models made to stand still can.
    let mut still = std::collections::HashMap::new();
    room.idle.retain(|key| {
        let model = map.find(*key).and_then(|e| e.get("model"));
        model.is_some_and(|m| {
            *still
                .entry(m.to_lowercase())
                .or_insert_with(|| Model::load(&content, &m, 0).is_some_and(|m| m.still))
        })
    });
    Ok(room)
}

/// Holes in the outer walls, before the map is built. Nothing when a newer look was asked for.
#[tauri::command(async)]
fn map_leaks(editor: State<Editor>) -> Result<Option<build::leak::Leaks>, String> {
    let ticket = editor.leaks.fetch_add(1, Ordering::Relaxed) + 1;
    let map = lock(&editor.desk.map).as_ref().ok_or(NO_MAP)?.map().clone();
    let content = content_of(&editor);
    let is_old = || editor.leaks.load(Ordering::Relaxed) != ticket;
    let clear = |m: &str| build::leak::is_clear(&content, m);
    let found = build::leak::find(&map, &clear, &is_old);
    Ok((!is_old()).then_some(found))
}

/// Small brushes become detail, so they no longer cut up what is visible from where. Each group
/// becomes a thing of its own, so a click still selects only that.
#[tauri::command(async)]
fn make_detail(groups: Vec<Vec<u32>>, editor: State<Editor>) -> Result<Response, String> {
    let class = "func_detail".to_string();
    let ties = groups.into_iter().map(|keys| Command::Tie {
        keys,
        class: class.clone(),
    });
    make_room("Make small brushes detail", ties, &editor)
}

/// Props that nothing moves become part of the map.
#[tauri::command(async)]
fn make_still(keys: Vec<u32>, editor: State<Editor>) -> Result<Response, String> {
    let list = keys.into_iter().map(|key| edit::Step {
        key,
        matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        class: Some("prop_static".into()),
    });
    let each = Command::Each {
        list: list.collect(),
    };
    make_room("Make props static", [each], &editor)
}

fn make_room(
    name: &'static str,
    all: impl IntoIterator<Item = Command>,
    editor: &Editor,
) -> Result<Response, String> {
    let mut map = lock(&editor.desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    let mut batch = edit::Batch::new(s.map());
    for c in all {
        batch.run(&c)?;
    }
    s.put(name, &batch.finish());
    Ok(whole(s, None))
}

/// How the texture lies on one side.
#[tauri::command]
fn face_texture(face: edit::FaceId, editor: State<Editor>) -> Option<serde_json::Value> {
    let map = lock(&editor.desk.map).as_ref()?.map().clone();
    let (_, side) = scene::brush::sides(map.find(face.key)?)
        .into_iter()
        .nth(face.side)?;
    Some(json!({
        "material": side.material,
        "shift": [side.u.shift, side.v.shift],
        "scale": [side.u.scale, side.v.scale],
    }))
}

/// Closes for good. The window has already asked about unsaved work, or it broke and could not:
/// then `keep` leaves a copy for the next time.
#[tauri::command]
fn quit(keep: bool, app: AppHandle, editor: State<Editor>) {
    helper::close(&editor);
    sharing::clean(&app);
    reflections::clean(&app);
    workshop_maps::clean(&app);
    let map = lock(&editor.desk.map);
    if let Some(r) = lock(&editor.recovery).as_mut() {
        match map.as_ref().filter(|_| keep) {
            Some(map) => drop(r.keep(map)),
            None => r.clear(),
        }
    }
    app.exit(0);
}

fn content_of(editor: &Editor) -> content::Content {
    let content = editor.desk.content.read();
    content.unwrap_or_else(|e| e.into_inner()).clone()
}

/// Everything that can be put on the shelf: a line that says where things come from, then one
/// line for each thing, with the number of its source.
#[tauri::command(async)]
fn list_assets(models: bool, editor: State<Editor>) -> Response {
    let (sources, all) = content::shelf::list(&content_of(&editor), models);
    let mut text = json!(sources).to_string();
    for (source, name) in all {
        text += &format!("\n{source} {name}");
    }
    Response::new(text.into_bytes())
}

/// Things from the shelf that show purple or nothing. Takes a few seconds.
#[tauri::command(async)]
fn broken_assets(models: bool, editor: State<Editor>) -> Vec<String> {
    content::shelf::broken(&content_of(&editor), models)
}

/// Reads the game's folders again, after a game was installed or ticked.
#[tauri::command(async)]
fn look_again(app: AppHandle, editor: State<Editor>) {
    let gmod = lock(&editor.status).gmod.clone();
    load_game(&app, gmod);
}

/// The other games somebody needs to see this map well, with what is from them.
#[tauri::command(async)]
fn map_needs(editor: State<Editor>) -> Vec<share::Group> {
    let content = content_of(&editor);
    if content.games().is_empty() {
        return Vec::new();
    }
    let Some(map) = lock(&editor.desk.map).as_ref().map(|s| s.map().as_built()) else {
        return Vec::new();
    };
    let mut found = share::find(&map, &scene::build(&map), &content, "").groups;
    found.retain(|g| g.whose == share::Whose::Game);
    found
}

#[tauri::command(async)]
fn load_picture(name: String, large: bool, second: bool, editor: State<Editor>) -> Response {
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Response::new(reply::picture(&content, &name, large, second))
}

/// Materials that blend two textures, for terrain.
#[tauri::command(async)]
fn terrain_materials(editor: State<Editor>) -> Vec<String> {
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    content::look::for_terrain(&content)
}

/// The marked parts of a texture, such as each window of a wall.
#[tauri::command(async)]
fn texture_parts(name: String, app: AppHandle) -> Result<parts::Parts, String> {
    let own = scripts::parts_file(&scripts_folder(&app)?);
    let content = &app.state::<Editor>().desk.content;
    let content = content.read().unwrap_or_else(|e| e.into_inner()).clone();
    Ok(parts::find(&content, &own, &name))
}

/// Keeps the user's own marks, or goes back to the ready-made ones.
#[tauri::command(async)]
fn save_texture_parts(
    name: String,
    list: Option<Vec<parts::Part>>,
    app: AppHandle,
) -> Result<parts::Parts, String> {
    let own = scripts::parts_file(&scripts_folder(&app)?);
    parts::save(&own, &name, list)?;
    texture_parts(name, app)
}

#[tauri::command(async)]
fn entity_classes(editor: State<Editor>) -> Vec<content::fgd::Class> {
    let gmod = lock(&editor.status).gmod.clone();
    gmod.map(|g| content::fgd::load(&g)).unwrap_or_default()
}

#[tauri::command]
fn game_status(editor: State<Editor>) -> GameStatus {
    lock(&editor.status).clone()
}

#[tauri::command(async)]
fn load_material(name: String, editor: State<Editor>) -> Response {
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Response::new(reply::material(&content, &name))
}

#[tauri::command(async)]
fn load_model(path: String, skin: usize, editor: State<Editor>) -> Response {
    let content = editor
        .desk
        .content
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Response::new(reply::model(Model::load(&content, &path, skin).as_ref()))
}

/// How a build went. `name` is what the game calls the map.
#[derive(Serialize)]
struct Built {
    name: Option<String>,
    #[serde(flatten)]
    outcome: build::Outcome,
}

/// Compiles the map as it is now, saved or not, and puts it in the game's maps folder.
#[tauri::command(async)]
fn build_map(full: bool, anyway: bool, app: AppHandle) -> Result<Built, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let list = data.join("our-maps.json");
    let (outcome, name) = compile(full, anyway, &app, Some(&list), |built, gmod, name| {
        build::install::install(built, &gmod.join("garrysmod/maps"), name, &list)
    })?;
    Ok(Built { name, outcome })
}

/// Compiles the map and hands the finished file to `then`, before everything is cleaned up.
/// `ours` is the list of our maps in the game, for a map that goes there.
fn compile<T>(
    full: bool,
    anyway: bool,
    app: &AppHandle,
    ours: Option<&Path>,
    then: impl FnOnce(&Path, &Path, &str) -> Result<T, String>,
) -> Result<(build::Outcome, Option<T>), String> {
    let editor = app.state::<Editor>();
    let _one = editor
        .desk
        .building
        .try_lock()
        .map_err(|_| "A map is being built already.")?;
    editor.stop_building.store(false, Ordering::Relaxed);
    // A build counts too, and both at once take twice as long.
    fit::stop(&editor);
    let (map, path) = {
        let map = lock(&editor.desk.map);
        let s = map.as_ref().ok_or(NO_MAP)?;
        (s.map().clone(), s.path.clone())
    };
    let gmod = found_gmod(&editor)?;
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let mut name = build::map_name(path.as_deref());
    if let Some(list) = ours {
        name = build::install::free_name(&gmod.join("garrysmod/maps"), &name, list)?;
    }
    let settings = build::Settings {
        gmod: &gmod,
        // Two editors must not build in the same place.
        folder: &cache.join(format!("build/{}", std::process::id())),
        name: &name,
        full,
        anyway,
        solid: &build::solid_kinds(&gmod),
    };
    let progress = |step: build::Step, tenths: u8| {
        let _ = app.emit("building", json!({ "step": step, "tenths": tenths }));
    };
    let outcome = {
        let content = editor
            .desk
            .content
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        build::build(&map, &content, &settings, &editor.stop_building, &progress)
    };
    let done = outcome.and_then(|outcome| {
        // Each build starts without pictures, so those the game took before go back in.
        if let Some((m, kept)) = outcome
            .map
            .as_deref()
            .zip(reflections::folder(app, path.as_deref()))
        {
            build::reflect::put(m, &kept)?;
        }
        let got = outcome.map.as_deref().map(|m| then(m, &gmod, &name));
        Ok((outcome.clone(), got.transpose()?))
    });
    if ours.is_some() && matches!(done, Ok((_, Some(_)))) {
        *lock(&editor.played) = Some(reflections::Played {
            name: name.clone(),
            map,
            path,
        });
    }
    let _ = fs::remove_dir_all(settings.folder);
    done
}

fn found_gmod(editor: &Editor) -> Result<PathBuf, String> {
    let gmod = lock(&editor.status).gmod.clone();
    gmod.ok_or("Garry's Mod was not found. Choose its folder first.".into())
}

#[tauri::command]
fn stop_build(editor: State<Editor>) {
    editor.stop_building.store(true, Ordering::Relaxed);
}

#[tauri::command(async)]
fn game_open() -> bool {
    build::game::is_open()
}

#[tauri::command(async)]
fn play_map(name: String) -> Result<(), String> {
    // It becomes part of a console command.
    if build::map_name(Some(Path::new(&name))) != name {
        return Err("That is not a map name.".into());
    }
    build::game::play(&name)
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
    let mut game = gmod.as_deref().map(Content::game).unwrap_or_default();
    game.add_models(editor.desk.models());
    game.add_kept(&editor.desk.kept());
    let idle = game.idle_games().iter();
    let idle = idle.map(|g| content::game_name(g)).collect();
    *editor
        .desk
        .content
        .write()
        .unwrap_or_else(|e| e.into_inner()) = game;
    lock(&editor.models).clear();
    editor.shapes.clear();
    let status = GameStatus {
        workshop_loading: gmod.is_some(),
        gmod: gmod.clone(),
        addons: 0,
        idle,
    };
    *lock(&editor.status) = status.clone();
    let _ = app.emit("game", status);
    let Some(gmod) = gmod else {
        return editor.desk.tell(Game::Missing);
    };
    editor.desk.tell(Game::Ready {
        gmod: gmod.clone(),
        addons: None,
    });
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
        let mut content = editor
            .desk
            .content
            .write()
            .unwrap_or_else(|e| e.into_inner());
        packs.into_iter().for_each(|p| content.add_pack(p));
        drop(content);
        lock(&editor.models).clear();
        editor.shapes.clear();
        editor.desk.tell(Game::Ready {
            gmod,
            addons: Some(status.addons),
        });
        let _ = app.emit("game", status.clone());
    });
}

/// Copies unsaved work every few seconds.
fn keep_copies(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(10));
        let editor = app.state::<Editor>();
        let map = lock(&editor.desk.map);
        if let Some(s) = map.as_ref() {
            keep(&editor, s);
        }
    });
}

fn main() {
    for root in [dirs::config_dir(), dirs::data_local_dir()]
        .into_iter()
        .flatten()
    {
        desk::bring_old(&root);
    }
    tauri::Builder::default()
        .manage(Editor::new())
        .setup(|app| {
            let app = app.handle();
            let chosen = gmod_setting(app).and_then(|f| fs::read_to_string(f).ok());
            let chosen = chosen.map(PathBuf::from).filter(|f| content::is_gmod(f));
            let folder = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir());
            *lock(&app.state::<Editor>().recovery) = Some(Recovery::new(folder.join("unsaved")));
            keep_copies(app.clone());
            load_game(app, chosen.or_else(content::find_gmod));
            Ok(())
        })
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else {
                return;
            };
            let editor = window.state::<Editor>();
            if lock(&editor.desk.map)
                .as_ref()
                .is_some_and(Session::changed)
            {
                api.prevent_close();
                let _ = window.emit("close-asked", ());
                return;
            }
            helper::close(&editor);
            sharing::clean(window.app_handle());
            reflections::clean(window.app_handle());
            models::clean(window.app_handle());
            workshop_maps::clean(window.app_handle());
            if let Some(r) = lock(&editor.recovery).as_mut() {
                r.clear();
            };
        })
        .invoke_handler(tauri::generate_handler![
            app_version,
            help::new_version,
            help::open_source,
            help::open_version,
            help::open_licences,
            help::open_report,
            start_file,
            ask_open,
            open_map,
            new_map,
            preview,
            light_map,
            edit_map,
            rest_things,
            drop_props,
            prop_shape,
            list_scripts,
            read_script,
            save_script,
            new_script,
            ask_script,
            look_at_script,
            bring_script,
            drop_script,
            script_to_share,
            share_script,
            open_scripts,
            undo,
            helper::helper_state,
            helper::helper_on,
            helper::helper_stop,
            helper::current_map,
            helper::undo_to,
            save_map,
            save_map_as,
            found_work,
            forget_work,
            restore_work,
            map_room,
            fit::map_fit,
            fit::stop_fit,
            fit::fit_to_props,
            map_leaks,
            reflections::reflections,
            reflections::make_reflections,
            make_detail,
            make_still,
            face_texture,
            quit,
            list_assets,
            broken_assets,
            look_again,
            map_needs,
            load_picture,
            terrain_materials,
            texture_parts,
            save_texture_parts,
            entity_classes,
            game_status,
            load_material,
            load_model,
            models::own_models,
            models::ask_model,
            models::has_blender,
            models::read_model,
            models::model_parts,
            models::make_model,
            models::stop_model,
            models::follow_models,
            models::model_back,
            models::follow_file,
            models::open_in_blender,
            models::place_model,
            models::brushes_to_props,
            workshop_maps::look_at_map,
            workshop_maps::bring_map,
            workshop_maps::stop_bring,
            workshop_maps::ask_finished,
            workshop_maps::find_missing,
            choose_gmod,
            build_map,
            stop_build,
            game_open,
            play_map,
            sharing::share_state,
            sharing::share_build,
            sharing::share_save,
            sharing::share_upload,
            sharing::share_open
        ])
        .run(tauri::generate_context!())
        .expect("the editor window could not start");
}
