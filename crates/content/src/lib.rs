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

/// Places to look for a file, first match wins.
#[derive(Default)]
pub struct Content {
    layers: Vec<Layer>,
}

enum Layer {
    Folder(PathBuf),
    Pack(Pack),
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
        if folder.is_dir() {
            self.layers.push(Layer::Folder(folder));
        }
    }

    pub fn add_pack(&mut self, pack: Pack) {
        if !pack.is_empty() {
            self.layers.push(Layer::Pack(pack));
        }
    }

    /// The game was not found.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = tidy(path)?;
        self.layers.iter().find_map(|l| match l {
            Layer::Folder(f) => fs::read(f.join(&path)).ok(),
            Layer::Pack(p) => p.read(&path),
        })
    }

    /// The same, but nothing when the file the game would use comes with the game itself.
    pub fn read_addon(&self, path: &str) -> Option<Vec<u8>> {
        let path = tidy(path)?;
        self.layers.iter().find_map(|l| match l {
            Layer::Folder(f) => f.join(&path).is_file().then_some(None),
            Layer::Pack(p) if !p.has(&path) => None,
            Layer::Pack(p) => Some(if p.from_game() { None } else { p.read(&path) }),
        })?
    }

    pub fn has(&self, path: &str) -> bool {
        let Some(path) = tidy(path) else {
            return false;
        };
        self.layers.iter().any(|l| match l {
            Layer::Folder(f) => f.join(&path).is_file(),
            Layer::Pack(p) => p.has(&path),
        })
    }

    /// Every file in `folder` with this ending, without the folder and the ending. What comes
    /// with the game goes before what addons bring.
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
        let (mut games, mut all) = (Vec::new(), Vec::new());
        for l in &self.layers {
            match l {
                Layer::Folder(f) => walk(&f.join(folder), "", 0, &mut all),
                Layer::Pack(p) => {
                    let inside = p
                        .names()
                        .filter_map(|n| n.strip_prefix(folder)?.strip_prefix('/'));
                    let to = if p.from_game() { &mut games } else { &mut all };
                    to.extend(inside.map(String::from));
                }
            }
        }
        let names = |found: Vec<String>| {
            let names = found.iter().filter_map(|n| n.strip_suffix(ending));
            names.map(String::from).collect::<BTreeSet<_>>()
        };
        let (games, all) = (names(games), names(all));
        let rest: Vec<String> = all.difference(&games).cloned().collect();
        games.into_iter().chain(rest).collect()
    }

    /// Everything that comes with the game, without Workshop addons.
    pub fn game(gmod: &Path) -> Content {
        let mut c = Content::default();
        let game = gmod.join("garrysmod");
        c.add_folder(game.clone());
        for addon in sorted(&game.join("addons")) {
            if addon.extension().is_some_and(|e| e == "gma") {
                c.try_pack(Pack::gma(&addon));
            } else {
                c.add_folder(addon);
            }
        }
        // fallbacks_dir.vpk holds stand-ins for games you do not own, so it goes last.
        let engine = gmod.join("sourceengine");
        for vpk in ["garrysmod_dir.vpk"]
            .map(|n| game.join(n))
            .into_iter()
            .chain(vpks(&engine))
        {
            c.try_pack(Pack::vpk(&vpk));
        }
        c.add_folder(engine);
        for folder in mounted(&game.join("cfg/mount.cfg")) {
            for vpk in vpks(&folder) {
                c.try_pack(Pack::vpk(&vpk));
            }
            c.add_folder(folder);
        }
        c.add_folder(game.join("download"));
        c.try_pack(Pack::vpk(&game.join("fallbacks_dir.vpk")));
        c
    }

    fn try_pack(&mut self, pack: std::io::Result<Pack>) {
        // One damaged archive must not stop the rest from loading.
        if let Ok(p) = pack {
            self.add_pack(p);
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

/// Extra games listed by the player.
fn mounted(file: &Path) -> Vec<PathBuf> {
    let Some(doc) = fs::read(file)
        .ok()
        .and_then(|d| vmf::Document::parse(&d).ok())
    else {
        return Vec::new();
    };
    let blocks = doc.blocks("mountcfg");
    blocks
        .flat_map(|b| b.pairs().map(|(_, v)| PathBuf::from(v)))
        .collect()
}

pub fn is_gmod(folder: &Path) -> bool {
    folder.join("garrysmod/garrysmod_dir.vpk").is_file()
}

/// Looks through every Steam library for Garry's Mod.
pub fn find_gmod() -> Option<PathBuf> {
    let steam = steam_folder()?;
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
    let games = libraries
        .iter()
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
