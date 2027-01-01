//! Finds Garry's Mod and reads its materials, textures and models.

mod bytes;
pub mod fgd;
pub mod inside;
pub mod look;
pub mod model;
pub mod named;
mod pack;
pub mod parts;
pub mod shelf;
pub mod solid;
pub mod vmt;
pub mod vtf;

pub use pack::{map_names, maps, without_maps, Inside, Pack};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Places to look for a file, first match wins. A copy costs next to nothing, so work that takes
/// long uses its own: then nobody has to wait for it.
#[derive(Default, Clone)]
pub struct Content {
    layers: Vec<Arc<Layer>>,
    games: Vec<(String, PathBuf)>,
    idle: Vec<String>,
}

struct Layer {
    place: Place,
    origin: Origin,
    known: named::Known,
}

impl Layer {
    fn new(place: Place, origin: Origin) -> Arc<Layer> {
        let known = named::Known::default();
        Arc::new(Layer {
            place,
            origin,
            known,
        })
    }

    /// Every file in `folder`, without the folder.
    fn names(&self, folder: &str) -> Vec<String> {
        fn walk(at: &Path, name: &str, depth: usize, out: &mut Vec<String>) {
            for e in fs::read_dir(at).into_iter().flatten().flatten() {
                let name = format!("{name}{}", e.file_name().to_string_lossy().to_lowercase());
                match e.file_type() {
                    Ok(t) if t.is_dir() && depth < 24 => {
                        walk(&e.path(), &format!("{name}/"), depth + 1, out);
                    }
                    _ => out.push(name),
                }
            }
        }
        let mut names = Vec::new();
        match &self.place {
            Place::Folder(f) => walk(&f.join(folder), "", 0, &mut names),
            Place::Pack(p) => {
                let inside = p
                    .names()
                    .filter_map(|n| n.strip_prefix(folder)?.strip_prefix('/'));
                names.extend(inside.map(String::from));
            }
        }
        names
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        match &self.place {
            Place::Folder(f) => fs::read(f.join(path)).ok(),
            Place::Pack(p) => p.read(path),
        }
    }
}

enum Place {
    Folder(PathBuf),
    Pack(Pack),
}

/// Who a file comes from, and so who has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// Comes with Garry's Mod, so every player has it.
    Game,
    /// Loose in the game's folder: the player put it there.
    Own,
    /// Made by Brushwork from somebody's own model. The game does not have it: maps carry it.
    Model,
    /// Came inside a compiled map that was opened, by the name of that map. The game does not
    /// have it: maps carry it.
    Map(String),
    /// A folder or file in `addons`, by its name.
    Folder(String),
    /// A Workshop addon, by its number.
    Workshop(String),
    /// Another game the player owns, by its folder. Its files may never go into a map.
    Mounted(String),
    /// Came from a server the player joined.
    Download,
}

/// Lower case, forward slashes, no way out of the game folder.
pub fn tidy(path: &str) -> Option<String> {
    let path = path.trim().to_lowercase().replace('\\', "/");
    let parts: Vec<&str> = path
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let safe = !parts.is_empty() && parts.iter().all(|p| *p != ".." && !p.contains(':'));
    safe.then(|| parts.join("/"))
}

impl Content {
    pub fn add_folder(&mut self, folder: PathBuf) {
        self.folder(folder, Origin::Own);
    }

    /// The models Brushwork made. They go first, because nobody else has files with those names.
    pub fn add_models(&mut self, folder: PathBuf) {
        let place = Place::Folder(folder);
        let origin = Origin::Model;
        self.layers.insert(0, Layer::new(place, origin));
    }

    fn folder(&mut self, folder: PathBuf, origin: Origin) {
        if folder.is_dir() {
            let place = Place::Folder(folder);
            self.layers.push(Layer::new(place, origin));
        }
    }

    /// The files that came with maps that were opened, newest first.
    pub fn add_kept(&mut self, folder: &Path) {
        let mut all = sorted(folder);
        all.retain(|f| f.extension().is_some_and(|e| e == "zip" || e == "gma"));
        all.sort_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok());
        all.iter().for_each(|f| self.add_kept_file(f));
    }

    /// One of those. It goes after the game and before Workshop addons, which may have other
    /// things under the same names.
    pub fn add_kept_file(&mut self, file: &Path) {
        let len = fs::metadata(file).map_or(0, |m| m.len());
        // What lay next to the map is in an addon, what was inside it in a zip.
        let pack = if file.extension().is_some_and(|e| e == "gma") {
            Pack::gma(file)
        } else {
            Pack::zip(file, 0, len)
        };
        let Ok(pack) = pack else {
            return;
        };
        if pack.is_empty() {
            return;
        }
        // The name ends with a few letters that tell versions apart.
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let name = name.rsplit_once('.').map_or(&*name, |n| n.0);
        let origin = Origin::Map(name.into());
        let place = Place::Pack(pack);
        let later = |l: &Arc<Layer>| matches!(l.origin, Origin::Map(_) | Origin::Workshop(_));
        let at = self.layers.iter().position(later);
        let at = at.unwrap_or(self.layers.len());
        self.layers.insert(at, Layer::new(place, origin));
    }

    /// A Workshop addon.
    pub fn add_pack(&mut self, pack: Pack) {
        let number = pack.folder_name();
        self.pack(pack, Origin::Workshop(number));
    }

    fn pack(&mut self, pack: Pack, origin: Origin) {
        if !pack.is_empty() {
            let place = Place::Pack(pack);
            self.layers.push(Layer::new(place, origin));
        }
    }

    fn holder(&self, path: &str) -> Option<&Layer> {
        let found = self.layers.iter().find(|l| match &l.place {
            Place::Folder(f) => f.join(path).is_file(),
            Place::Pack(p) => p.has(path),
        });
        found.map(Arc::as_ref)
    }

    /// In an old addon that has to be unpacked before anything in it can be read.
    fn squeezed(&self, path: &str) -> bool {
        let layer = tidy(path).and_then(|p| self.holder(&p));
        layer.is_some_and(|l| matches!(&l.place, Place::Pack(p) if p.is_squeezed()))
    }

    /// A map that was opened can carry files that another game has too. Whoever plays it may not
    /// have that game, so for a map that uses things only the opened one has, its files win.
    /// `used` is what the map uses.
    #[must_use]
    pub fn for_map(&self, used: impl IntoIterator<Item = String>) -> Content {
        let mut out = self.clone();
        let from: HashSet<&Origin> = used
            .into_iter()
            .filter_map(|f| self.origin(&f))
            .filter(|o| matches!(o, Origin::Map(_)))
            .collect();
        let other = |l: &Arc<Layer>| matches!(l.origin, Origin::Mounted(_));
        let Some(at) = self.layers.iter().position(other) else {
            return out;
        };
        let (first, rest) = self.layers[at..]
            .iter()
            .cloned()
            .partition::<Vec<_>, _>(|l| from.contains(&l.origin));
        out.layers.truncate(at);
        out.layers.extend(first.into_iter().chain(rest));
        out
    }

    /// Who the file the game would use comes from.
    pub fn origin(&self, path: &str) -> Option<&Origin> {
        Some(&self.holder(&tidy(path)?)?.origin)
    }

    pub fn size(&self, path: &str) -> Option<u64> {
        let path = tidy(path)?;
        match &self.holder(&path)?.place {
            Place::Folder(f) => Some(fs::metadata(f.join(path)).ok()?.len()),
            Place::Pack(p) => p.size(&path),
        }
    }

    /// What the makers of a Workshop addon called it.
    pub fn addon_title(&self, number: &str) -> Option<String> {
        self.layers
            .iter()
            .find_map(|l| match (&l.place, &l.origin) {
                (Place::Pack(p), Origin::Workshop(n)) if n == number => p.title(),
                _ => None,
            })
    }

    /// Folders of other games that are used, with the short name of the game.
    pub fn games(&self) -> &[(String, PathBuf)] {
        &self.games
    }

    /// Short names of games that are installed, but not ticked in Garry's Mod.
    pub fn idle_games(&self) -> &[String] {
        &self.idle
    }

    /// The game was not found.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = tidy(path)?;
        self.layers.iter().find_map(|l| l.read(&path))
    }

    /// The same, but nothing when the file the game would use comes with this or another game.
    pub fn read_addon(&self, path: &str) -> Option<Vec<u8>> {
        let path = tidy(path)?;
        let layer = self.holder(&path)?;
        match &layer.place {
            _ if matches!(layer.origin, Origin::Game | Origin::Mounted(_)) => None,
            Place::Pack(p) => p.read(&path),
            Place::Folder(f) if layer.origin == Origin::Model => fs::read(f.join(&path)).ok(),
            Place::Folder(_) => None,
        }
    }

    pub fn has(&self, path: &str) -> bool {
        tidy(path).is_some_and(|p| self.holder(&p).is_some())
    }

    /// Every file in `folder` with this ending, without the folder and the ending. What comes
    /// with the game goes first, then other games, then what addons bring.
    pub fn list(&self, folder: &str, ending: &str) -> Vec<String> {
        let all = self.listed(folder, ending).into_iter();
        all.map(|(name, _)| name).collect()
    }

    /// The same, with who the file comes from.
    pub fn listed(&self, folder: &str, ending: &str) -> Vec<(String, Origin)> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for l in &self.layers {
            let names = l.names(folder);
            for name in names.iter().filter_map(|n| n.strip_suffix(ending)) {
                if seen.insert(name.to_string()) {
                    out.push((name.to_string(), l.origin.clone()));
                }
            }
        }
        let group = |o: &Origin| match o {
            Origin::Game => 0,
            Origin::Mounted(_) => 1,
            _ => 2,
        };
        out.sort_unstable_by(|a, b| (group(&a.1), &a.0).cmp(&(group(&b.1), &b.0)));
        out
    }

    /// Everything that comes with the game, without Workshop addons.
    pub fn game(gmod: &Path) -> Content {
        let mut c = Content::default();
        let game = gmod.join("garrysmod");
        c.add_folder(game.clone());
        for addon in sorted(&game.join("addons")) {
            let name = addon.file_stem().unwrap_or_default().to_string_lossy();
            let origin = Origin::Folder(name.into());
            if addon.extension().is_some_and(|e| e == "gma") {
                c.try_pack(Pack::gma(&addon), origin);
            } else {
                c.folder(addon, origin);
            }
        }
        // fallbacks_dir.vpk holds stand-ins for games you do not own, so it goes last.
        let engine = gmod.join("sourceengine");
        for vpk in ["garrysmod_dir.vpk"]
            .map(|n| game.join(n))
            .into_iter()
            .chain(vpks(&engine))
        {
            c.try_pack(Pack::vpk(&vpk), Origin::Game);
        }
        c.folder(engine, Origin::Game);
        (c.games, c.idle) = mounted(gmod);
        for (name, folder) in c.games.clone() {
            let origin = Origin::Mounted(name);
            for vpk in vpks(&folder) {
                c.try_pack(Pack::vpk(&vpk), origin.clone());
            }
            c.folder(folder, origin);
        }
        c.folder(game.join("download"), Origin::Download);
        c.try_pack(Pack::vpk(&game.join("fallbacks_dir.vpk")), Origin::Game);
        c
    }

    fn try_pack(&mut self, pack: std::io::Result<Pack>, origin: Origin) {
        // One damaged archive must not stop the rest from loading.
        if let Ok(p) = pack {
            self.pack(p, origin);
        }
    }
}

/// Reads the file list of every downloaded Workshop addon. Nothing is unpacked here.
pub fn workshop(gmod: &Path, cache: &Path) -> Vec<Pack> {
    let Some(steamapps) = gmod.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    let files = sorted(&steamapps.join("workshop/content/4000"))
        .into_iter()
        .flat_map(|folder| sorted(&folder));
    files
        .filter_map(|f| match f.extension()?.to_str()? {
            "gma" => Pack::gma(&f).ok(),
            "bin" => Pack::squeezed_gma(&f, cache).ok(),
            _ => None,
        })
        .collect()
}

fn sorted(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(folder)
        .map(|d| d.filter_map(|e| Some(e.ok()?.path())).collect())
        .unwrap_or_default();
    all.sort();
    all
}

fn vpks(folder: &Path) -> Vec<PathBuf> {
    let mut all = sorted(folder);
    all.retain(|p| p.to_string_lossy().ends_with("_dir.vpk"));
    all
}

/// Games that Garry's Mod can use, by their folder. Half-Life 2 and Counter-Strike: Source come
/// with it.
const USABLE: [&str; 27] = [
    "ageofchivalry",
    "berimbau",
    "bms",
    "csgo",
    "dinodday",
    "diprip",
    "dod",
    "dystopia",
    "fof",
    "gstringv2",
    "hl1",
    "hl1mp",
    "hl2mp",
    "infra",
    "insurgency",
    "left4dead",
    "left4dead2",
    "nucleardawn",
    "portal",
    "portal2",
    "pvkii",
    "swarm",
    "tf",
    "thestanleyparable",
    "treason",
    "vietnam",
    "zps",
];

/// Folders of the other games the player uses in Garry's Mod: those written in `mount.cfg`, and
/// those ticked in the game's own list. A ticked game that is not installed is left out. Also
/// the names of games that are installed but not ticked.
fn mounted(gmod: &Path) -> (Vec<(String, PathBuf)>, Vec<String>) {
    let pairs = |file: &str, block: &str| {
        let doc = fs::read(gmod.join("garrysmod/cfg").join(file)).ok();
        let doc = doc.and_then(|d| vmf::Document::parse(&d).ok());
        let blocks = doc.iter().flat_map(|d| d.blocks(block));
        let pairs = blocks.flat_map(|b| b.pairs().map(|(k, v)| (k.to_string(), v.to_string())));
        pairs.collect::<Vec<_>>()
    };
    let mut all: Vec<(String, PathBuf)> = pairs("mount.cfg", "mountcfg")
        .into_iter()
        .map(|(_, v)| PathBuf::from(v))
        .map(|f| {
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            (name.to_lowercase(), f)
        })
        .collect();
    let mut ticked = pairs("mountdepots.txt", "gamedepotsystem");
    ticked.retain(|(name, on)| on != "0" && name != "hl2" && tidy(name).as_ref() == Some(name));
    let mut homes: Vec<PathBuf> = gmod.parent().map(sorted).unwrap_or_default();
    for library in libraries().iter().map(|l| l.join("steamapps/common")) {
        homes.extend(sorted(&library));
    }
    let home = |name: &str| {
        let has = |h: &&PathBuf| h.join(name).join("gameinfo.txt").is_file();
        homes.iter().find(has)
    };
    let known = |name: &str| all.iter().any(|(n, _)| n == name);
    let on = |name: &str| known(name) || ticked.iter().any(|(n, _)| n == name);
    let idle = USABLE.iter().filter(|n| !on(n) && home(n).is_some());
    let idle = idle.map(|n| n.to_string()).collect();
    for (name, _) in &ticked {
        let Some(home) = home(name) else {
            continue;
        };
        // Newer files are in folders beside it, and win.
        let mut more = sorted(home);
        more.retain(|f| {
            let folder = f.file_name().unwrap_or_default().to_string_lossy();
            let folder = folder.to_lowercase();
            folder.starts_with(&format!("{name}_dlc"))
                || (folder == "update" && name.starts_with("left4dead"))
        });
        let folders = more.into_iter().rev().chain([home.join(name)]);
        all.extend(folders.map(|f| (name.clone(), f)));
    }
    (all, idle)
}

/// What people call the game in this folder.
pub fn game_name(folder: &str) -> String {
    match folder {
        "cstrike" => "Counter-Strike: Source".into(),
        "tf" => "Team Fortress 2".into(),
        "ep2" => "Half-Life 2: Episode Two".into(),
        "episodic" => "Half-Life 2: Episode One".into(),
        "hl2" => "Half-Life 2".into(),
        "hl2mp" => "Half-Life 2: Deathmatch".into(),
        "dod" => "Day of Defeat: Source".into(),
        "portal" => "Portal".into(),
        "portal2" => "Portal 2".into(),
        "left4dead" => "Left 4 Dead".into(),
        "left4dead2" => "Left 4 Dead 2".into(),
        "ageofchivalry" => "Age of Chivalry".into(),
        "berimbau" => "Blade Symphony".into(),
        "csgo" => "Counter-Strike: Global Offensive".into(),
        "dinodday" => "Dino D-Day".into(),
        "diprip" => "D.I.P.R.I.P.".into(),
        "dystopia" => "Dystopia".into(),
        "fof" => "Fistful of Frags".into(),
        "gstringv2" => "G String".into(),
        "infra" => "INFRA".into(),
        "insurgency" => "Insurgency".into(),
        "nucleardawn" => "Nuclear Dawn".into(),
        "pvkii" => "Pirates, Vikings and Knights II".into(),
        "thestanleyparable" => "The Stanley Parable".into(),
        "treason" => "Klaus Veen's Treason".into(),
        "vietnam" => "Military Conflict: Vietnam".into(),
        "zps" => "Zombie Panic! Source".into(),
        "hl1" => "Half-Life: Source".into(),
        "hl1mp" => "Half-Life Deathmatch: Source".into(),
        "swarm" => "Alien Swarm".into(),
        "bms" => "Black Mesa".into(),
        other => other.into(),
    }
}

pub fn is_gmod(folder: &Path) -> bool {
    folder.join("garrysmod/garrysmod_dir.vpk").is_file()
}

/// Every folder Steam installs games in.
pub fn libraries() -> Vec<PathBuf> {
    let Some(steam) = steam_folder() else {
        return Vec::new();
    };
    let list = fs::read(steam.join("steamapps/libraryfolders.vdf")).ok();
    let list = list.and_then(|d| vmf::Document::parse(&d).ok());
    let mut libraries = vec![steam];
    for block in list.iter().flat_map(|d| d.blocks("libraryfolders")) {
        for library in block.children.iter().filter_map(|n| match n {
            vmf::Node::Block(b) => b.get("path"),
            _ => None,
        }) {
            libraries.push(library.replace("\\\\", "\\").into());
        }
    }
    libraries
}

/// Looks through every Steam library for Garry's Mod.
pub fn find_gmod() -> Option<PathBuf> {
    let games = libraries()
        .into_iter()
        .map(|l| l.join("steamapps/common/GarrysMod"));
    games.into_iter().find(|g| is_gmod(g))
}

/// The program that starts the game.
pub fn steam_exe() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "steam.exe"
    } else {
        "steam.sh"
    };
    Some(steam_folder()?.join(name)).filter(|f| f.is_file())
}

#[cfg(windows)]
fn steam_folder() -> Option<PathBuf> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Valve\\Steam")
        .ok()?;
    key.get_value::<String, _>("SteamPath")
        .ok()
        .map(PathBuf::from)
}

#[cfg(not(windows))]
fn steam_folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join(".steam/steam"))
}
