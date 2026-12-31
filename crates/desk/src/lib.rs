//! What an AI helper can do with a map. Every tool takes plain values and gives back text, and
//! sometimes a picture. How the helper is connected does not matter here.

mod ask;
mod files;
mod find;
mod guide;
pub mod link;
mod look;
mod make;
mod moved;
mod title;

use content::Content;
use picture::Store;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use session::Session;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock};

pub use guide::INTRODUCTION;
pub use moved::bring_old;
pub use title::{title, Title};

/// The name the editor uses for its folders. The same as `identifier` in `tauri.conf.json`.
pub const APP: &str = "io.github.impto-dev.brushwork-editor";

/// Where things are on this computer.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// The only folder maps are saved in.
    pub maps: PathBuf,
    /// Scripts made in the editor.
    pub scripts: PathBuf,
    /// For files that may be thrown away.
    pub cache: PathBuf,
}

/// How far reading the game's files is.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Game {
    #[default]
    Loading,
    Missing,
    /// The game's own files are there. Workshop addons may still be coming.
    Ready {
        gmod: PathBuf,
        addons: Option<usize>,
    },
}

/// What a tool did to the open map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    /// Another map is open now.
    Opened,
    /// One undo step: the version before it and the one after.
    Step {
        before: u64,
        after: u64,
        brushes: usize,
        entities: usize,
    },
    Undone,
    Saved,
}

#[derive(Debug, Default)]
pub struct Reply {
    pub text: String,
    /// A PNG file.
    pub picture: Option<Vec<u8>>,
    /// Empty when the map is as it was.
    pub effect: Option<Effect>,
}

impl Reply {
    fn did(self, effect: Effect) -> Reply {
        Reply {
            effect: Some(effect),
            ..self
        }
    }
}

impl From<String> for Reply {
    fn from(text: String) -> Reply {
        Reply {
            text,
            ..Reply::default()
        }
    }
}

/// One thing the helper can do.
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// JSON schema of what it takes.
    pub takes: Map<String, Value>,
    /// Changes nothing, neither the map nor files.
    pub reads: bool,
    /// Throws something away that undo does not bring back.
    pub loses: bool,
}

/// What a long job needs: whether to stop, and somebody to tell how far it is.
pub struct Job<'a> {
    pub stop: &'a AtomicBool,
    pub progress: &'a dyn Fn(&str, f64),
}

pub struct Desk {
    pub map: Arc<Mutex<Option<Session>>>,
    pub content: Arc<RwLock<Content>>,
    pub places: Places,
    /// The map is also open in the editor, and somebody is working on it there.
    live: bool,
    game: Mutex<Game>,
    loaded: Condvar,
    store: Mutex<Store>,
    /// Only one map is built at a time.
    pub building: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// For the person who finds a mistake of ours.
pub const BROKE: &str = "Something in Brushwork broke. The map is as it was before this.";
const NO_MAP: &str = "No map is open. Use new_map or open_map first.";

impl Desk {
    pub fn new(places: Places) -> Desk {
        Desk {
            map: Arc::default(),
            content: Arc::default(),
            places,
            live: false,
            game: Mutex::default(),
            loaded: Condvar::new(),
            store: Mutex::default(),
            building: Mutex::default(),
        }
    }

    /// A desk in the editor's window. The person's own work is safe from the helper there.
    pub fn live(places: Places) -> Desk {
        Desk {
            live: true,
            ..Desk::new(places)
        }
    }

    /// Where models made from somebody's own files are. `BRUSHWORK_MODELS` can name another folder.
    pub fn models(&self) -> PathBuf {
        let other = std::env::var_os("BRUSHWORK_MODELS").filter(|f| !f.is_empty());
        other.map_or_else(|| self.places.maps.join("models"), PathBuf::from)
    }

    /// The textures and models that came inside maps that were opened. They stay out of the game.
    pub fn kept(&self) -> PathBuf {
        self.places.cache.join("map files")
    }

    /// Something the game has looks different now.
    pub fn forget(&self) {
        lock(&self.store).clear();
    }

    /// Says how far reading the game's files is.
    pub fn tell(&self, game: Game) {
        *lock(&self.game) = game;
        // What was missing before may be there now.
        lock(&self.store).clear();
        self.loaded.notify_all();
    }

    /// Reads the game's files. This takes a while, so it belongs in its own thread. Tools that
    /// need those files wait until the game's own are there, but not for the Workshop.
    pub fn load_game(&self, gmod: Option<PathBuf>) {
        let Some(gmod) = gmod else {
            return self.tell(Game::Missing);
        };
        let mut game = Content::game(&gmod);
        game.add_models(self.models());
        game.add_kept(&self.kept());
        *self.content.write().unwrap_or_else(|e| e.into_inner()) = game;
        self.tell(Game::Ready {
            gmod: gmod.clone(),
            addons: None,
        });
        let packs = content::workshop(&gmod, &self.places.cache.join("workshop"));
        let addons = Some(packs.len());
        {
            let mut content = self.content.write().unwrap_or_else(|e| e.into_inner());
            packs.into_iter().for_each(|p| content.add_pack(p));
        }
        self.tell(Game::Ready { gmod, addons });
    }

    fn game(&self) -> Game {
        let game = lock(&self.game);
        let loading = |g: &mut Game| *g == Game::Loading;
        let done = self.loaded.wait_while(game, loading);
        done.unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn gmod(&self) -> Result<PathBuf, String> {
        match self.game() {
            Game::Ready { gmod, .. } => Ok(gmod),
            _ => Err("Garry's Mod was not found on this computer, so its textures, props and compilers can't be used. Start Brushwork once and choose the game's folder.".into()),
        }
    }

    fn content(&self) -> Content {
        self.game();
        let content = self.content.read();
        content.unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// A copy of the map as it is now. Copies share everything, so this is cheap.
    fn copy(&self) -> Result<vmf::Document, String> {
        Ok(lock(&self.map).as_ref().ok_or(NO_MAP)?.map().clone())
    }

    pub fn tools() -> Vec<Tool> {
        TOOLS.iter().map(|t| (t.1)(t.0)).collect()
    }

    /// Uses a tool. An error is something the helper can read and act on.
    pub fn call(&self, name: &str, takes: Map<String, Value>, job: &Job) -> Result<Reply, String> {
        let tool = TOOLS.iter().find(|t| t.0 == name);
        (tool.ok_or(format!("There is no tool called {name}."))?.2)(self, takes, job)
    }
}

type Describe = fn(&'static str) -> Tool;
type Use = fn(&Desk, Map<String, Value>, &Job) -> Result<Reply, String>;

fn read<T: DeserializeOwned>(takes: Map<String, Value>) -> Result<T, String> {
    serde_json::from_value(Value::Object(takes)).map_err(|e| format!("That can't be used: {e}."))
}

fn schema<T: schemars::JsonSchema>() -> Map<String, Value> {
    let made = schemars::generate::SchemaSettings::draft2020_12().with(|s| {
        // Some helpers can't follow references.
        s.inline_subschemas = true;
        s.meta_schema = None;
    });
    let mut all = match made.into_generator().into_root_schema_for::<T>().to_value() {
        Value::Object(all) => all,
        _ => Map::new(),
    };
    all.remove("title");
    all.remove("description");
    // Without this some helpers refuse a tool that takes nothing.
    all.entry("properties").or_insert_with(|| Map::new().into());
    all
}

macro_rules! tools {
    ($($name:literal, $title:literal, $kind:ident, $takes:ty, $run:expr, $about:expr;)*) => {
        const TOOLS: &[(&str, Describe, Use)] = &[$((
            $name,
            |name| Tool {
                name,
                title: $title,
                about: $about,
                takes: schema::<$takes>(),
                reads: matches!(Kind::$kind, Kind::Reads),
                loses: matches!(Kind::$kind, Kind::Loses),
            },
            |desk, takes, job| $run(desk, read::<$takes>(takes)?, job),
        ),)*];
    };
}

enum Kind {
    Reads,
    Changes,
    Loses,
}

tools! {
    "guide", "Read the guide", Reads, ask::Guide, guide::guide,
        "How to map well and how to write scripts. Read topic \"mapping\" before the first map and \"scripts\" before the first script.";
    "new_map", "New map", Loses, ask::New, files::new_map,
        "Starts an empty map. It exists only in memory until save_map.";
    "open_map", "Open a map", Loses, ask::Open, files::open_map,
        "Opens a .vmf file: a name from the maps folder, or a full path. Opening never changes the file.";
    "save_map", "Save the map", Changes, ask::Save, files::save_map,
        "Saves the map in the maps folder. A file that is already there is first copied to \"old versions\". Save after every part that works.";
    "describe_map", "Describe the map", Reads, ask::Describe, look::describe,
        "Lists what is in the map: numbers, places, sizes, textures and settings. Use search or ids to see part of it, or details of a few things.";
    "run_script", "Build or change things", Changes, ask::Script, make::run_script,
        "Runs Lua that builds or changes things. This is how everything in the map is made. One call is one undo step. If anything fails, nothing changes. Give code, or the name of a ready-made script.";
    "undo", "Undo or redo", Changes, ask::Undo, make::undo,
        "Takes back the last changes, or brings them back with redo.";
    "take_picture", "Take a picture", Reads, ask::Picture, look::take_picture,
        "Draws the map from any side. Look after every change: numbers alone hide mistakes. Closed rooms need cut, or a camera inside.";
    "find_assets", "Find textures, props and entities", Reads, ask::Find, find::find,
        "Searches what this copy of the game has. Never guess names of textures or models: find them here. Can show pictures of them.";
    "check_map", "Check the map", Reads, ask::Nothing, make::check,
        "Quick look for problems without compiling: missing textures, no player start, no light, broken shapes. It can't find leaks.";
    "compile_map", "Compile the map", Reads, ask::Compile, make::compile,
        "Runs the game's own compilers and explains what they say. The only way to find leaks. It doesn't start the game or put the map in it. Quick takes seconds to minutes, best takes much longer.";
}
