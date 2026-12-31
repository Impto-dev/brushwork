//! The lists people pick textures and props from: who each one comes from, and which are broken.

use crate::{game_name, model, model::Model, vmt::Material, Content, Origin};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Where things come from, as people think of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    /// A few letters for a mark on the picture. Only for games players need too.
    pub short: String,
}

impl Source {
    pub fn of(origin: &Origin) -> Source {
        let (id, name, short) = match origin {
            Origin::Game => ("gmod", "Garry's Mod".into(), ""),
            Origin::Mounted(g) => {
                return Source {
                    id: format!("game {g}"),
                    name: game_name(g),
                    short: short(g),
                }
            }
            Origin::Workshop(_) => ("workshop", "Workshop addons".into(), ""),
            Origin::Model => ("models", "My models".into(), ""),
            Origin::Map(_) => ("maps", "From maps you opened".into(), ""),
            Origin::Own | Origin::Folder(_) => ("own", "Your own files".into(), ""),
            Origin::Download => ("server", "From servers you joined".into(), ""),
        };
        Source {
            id: id.into(),
            name,
            short: short.into(),
        }
    }
}

fn short(game: &str) -> String {
    match game {
        "left4dead" => "L4D".into(),
        "left4dead2" => "L4D2".into(),
        "portal" => "P1".into(),
        "portal2" => "P2".into(),
        "dod" => "DoD".into(),
        "tf" => "TF2".into(),
        "cstrike" => "CSS".into(),
        other => other.chars().take(4).collect::<String>().to_uppercase(),
    }
}

/// All materials or models, each with the number of its source.
pub fn list(content: &Content, models: bool) -> (Vec<Source>, Vec<(usize, String)>) {
    let mut sources: Vec<Source> = Vec::new();
    let mut known: HashMap<Origin, usize> = HashMap::new();
    let (folder, ending) = kind(models);
    // A model with blocks has a second half that is of no use alone.
    let half = |name: &str, o: &Origin| *o == Origin::Model && models && name.ends_with("_prop");
    let all = content.listed(folder, ending).into_iter();
    let all = all.filter(|(name, o)| !half(name, o)).map(|(name, o)| {
        let at = *known.entry(o).or_insert_with_key(|o| {
            let new = Source::of(o);
            sources.iter().position(|s| *s == new).unwrap_or_else(|| {
                sources.push(new);
                sources.len() - 1
            })
        });
        (at, name)
    });
    let all = all.collect();
    (sources, all)
}

fn kind(models: bool) -> (&'static str, &'static str) {
    match models {
        true => ("models", ".mdl"),
        false => ("materials", ".vmt"),
    }
}

/// Remembers which materials show, because many models share them.
#[derive(Default)]
struct Seen(Mutex<HashMap<String, bool>>);

impl Seen {
    fn shows(&self, content: &Content, name: &str) -> bool {
        let known = |s: &Seen| {
            s.0.lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(name)
                .copied()
        };
        known(self).unwrap_or_else(|| {
            let file = format!("materials/{name}.vmt");
            let shows = content.squeezed(&file) || material_shows(content, name);
            let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
            all.insert(name.into(), shows);
            shows
        })
    }
}

/// Whether the game has the texture this material asks for. Without it, it is purple.
pub fn material_shows(content: &Content, name: &str) -> bool {
    let Some(m) = Material::load(content, name) else {
        return false;
    };
    let Some(texture) = m.get("$basetexture").map(str::trim) else {
        return true;
    };
    let texture = texture.strip_suffix(".vtf").unwrap_or(texture);
    // Pictures the game makes itself while it runs.
    let made = texture.is_empty() || texture.starts_with("_rt") || texture.starts_with("env_");
    made || content.has(&format!("materials/{texture}.vtf"))
}

/// Whether a prop has a shape, and every texture on it is there.
pub fn model_shows(content: &Content, path: &str) -> bool {
    model_ok(content, path, &Seen::default())
}

fn model_ok(content: &Content, path: &str, seen: &Seen) -> bool {
    let fine = |names: Vec<String>| names.iter().all(|n| seen.shows(content, n));
    // Quick look first. It also counts textures that are only seen from far away.
    if model::has_shape(content, path) && model::first_skin(content, path).is_some_and(fine) {
        return true;
    }
    let shape = Model::load(content, path, 0).filter(|m| !m.meshes.is_empty());
    shape.is_some_and(|m| fine(m.meshes.into_iter().map(|m| m.material).collect()))
}

/// Names from `list` that show purple, or show nothing. The game has some of those itself.
pub fn broken(content: &Content, models: bool) -> Vec<String> {
    let (folder, ending) = kind(models);
    let all = content.list(folder, ending);
    let (next, seen) = (AtomicUsize::new(0), Seen::default());
    let found = Mutex::new(Vec::new());
    // Leaves most of the computer free: this runs while somebody works.
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 3).clamp(1, 4));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(name) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    // Unpacking every old addon would fill the disk for little.
                    let file = format!("{folder}/{name}{ending}");
                    let ok = content.squeezed(&file)
                        || match models {
                            true => model_ok(content, &file, &seen),
                            false => material_shows(content, name),
                        };
                    if !ok {
                        let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
                        found.push(name.clone());
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap_or_else(|e| e.into_inner());
    found.sort_unstable();
    found
}
