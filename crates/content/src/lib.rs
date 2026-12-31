//! Finds Garry's Mod and reads its materials, textures and models.

mod bytes;
pub mod fgd;
pub mod look;
pub mod model;
mod pack;
pub mod parts;
pub mod solid;
pub mod vmt;
pub mod vtf;

pub use pack::Pack;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Places to look for a file, first match wins. A copy costs next to nothing, so work that takes
/// long uses its own: then nobody has to wait for it.
#[derive(Default, Clone)]
pub struct Content {
    layers: Vec<Arc<Layer>>,
    games: Vec<(String, PathBuf)>,
}

struct Layer {
    place: Place,
    origin: Origin,
}

enum Place {
    Folder(PathBuf),
    Pack(Pack),
}

/// Who a file comes from, and so who has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// Comes with Garry's Mod, so every player has it.
    Game,
    /// Loose in the game's folder: the player put it there.
    Own,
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

    fn folder(&mut self, folder: PathBuf, origin: Origin) {
        if folder.is_dir() {
            let place = Place::Folder(folder);
            self.layers.push(Arc::new(Layer { place, origin }));
        }
    }

    /// A Workshop addon.
    pub fn add_pack(&mut self, pack: Pack) {
        let number = pack.folder_name();
        self.pack(pack, Origin::Workshop(number));
    }

    fn pack(&mut self, pack: Pack, origin: Origin) {
        if !pack.is_empty() {
            let place = Place::Pack(pack);
            self.layers.push(Arc::new(Layer { place, origin }));
        }
    }

    fn holder(&self, path: &str) -> Option<&Layer> {
        let found = self.layers.iter().find(|l| match &l.place {
            Place::Folder(f) => f.join(path).is_file(),
            Place::Pack(p) => p.has(path),
        });
        found.map(Arc::as_ref)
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

    /// The game was not found.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = tidy(path)?;
        self.layers.iter().find_map(|l| match &l.place {
            Place::Folder(f) => fs::read(f.join(&path)).ok(),
            Place::Pack(p) => p.read(&path),
        })
    }

    /// The same, but nothing when the file the game would use comes with this or another game.
    pub fn read_addon(&self, path: &str) -> Option<Vec<u8>> {
        let path = tidy(path)?;
        let layer = self.holder(&path)?;
        match &layer.place {
            _ if matches!(layer.origin, Origin::Game | Origin::Mounted(_)) => None,
            Place::Pack(p) => p.read(&path),
            Place::Folder(_) => None,
        }
    }

    pub fn has(&self, path: &str) -> bool {
        tidy(path).is_some_and(|p| self.holder(&p).is_some())
    }

    /// Every file in `folder` with this ending, without the folder and the ending. What comes
    /// with the game goes first, then other games, then what addons bring.
    pub fn list(&self, folder: &str, ending: &str) -> Vec<String> {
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
        let mut found = [Vec::new(), Vec::new(), Vec::new()];
        for l in &self.layers {
            let to = match l.origin {
                Origin::Game => &mut found[0],
                Origin::Mounted(_) => &mut found[1],
                _ => &mut found[2],
            };
            match &l.place {
                Place::Folder(f) => walk(&f.join(folder), "", 0, to),
                Place::Pack(p) => {
                    let inside = p
                        .names()
                        .filter_map(|n| n.strip_prefix(folder)?.strip_prefix('/'));
                    to.extend(inside.map(String::from));
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for mut names in found {
            names.retain_mut(|n| {
                let stem = n.strip_suffix(ending).map(str::len);
                n.truncate(stem.unwrap_or(0));
                stem.is_some() && seen.insert(n.clone())
            });
            names.sort_unstable();
            out.append(&mut names);
        }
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
        c.games = mounted(gmod);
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

/// Folders of the other games the player uses in Garry's Mod: those written in `mount.cfg`, and
/// those ticked in the game's own list. A ticked game that is not installed is left out.
fn mounted(gmod: &Path) -> Vec<(String, PathBuf)> {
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
    // Half-Life 2 comes with Garry's Mod.
    let mut ticked = pairs("mountdepots.txt", "gamedepotsystem");
    ticked.retain(|(name, on)| on != "0" && name != "hl2" && tidy(name).as_ref() == Some(name));
    if ticked.is_empty() {
        return all;
    }
    let mut homes: Vec<PathBuf> = gmod.parent().map(sorted).unwrap_or_default();
    for library in libraries() {
        homes.extend(sorted(&library.join("steamapps/common")));
    }
    for (name, _) in ticked {
        let Some(home) = homes
            .iter()
            .find(|h| h.join(&name).join("gameinfo.txt").is_file())
        else {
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
        let folders = more.into_iter().rev().chain([home.join(&name)]);
        all.extend(folders.map(|f| (name.clone(), f)));
    }
    all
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
fn libraries() -> Vec<PathBuf> {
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
