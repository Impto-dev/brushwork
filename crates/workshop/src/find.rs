//! Looks on this computer for the map that brings what another map is missing.

use crate::zip_in;
use content::{tidy, Inside, Pack};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// A map that has some of what is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub map: Inside,
    pub has: usize,
}

fn inside(folder: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<PathBuf> = all.map(|e| e.path()).collect();
    all.sort();
    all
}

fn ends(file: &Path, ending: &str) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ending))
}

fn maps_in(folder: &Path) -> impl Iterator<Item = Inside> {
    let all = inside(folder).into_iter().filter(|f| ends(f, "bsp"));
    all.filter_map(|file| {
        Some(Inside {
            name: file.file_stem()?.to_string_lossy().into(),
            start: 0,
            len: fs::metadata(&file).ok()?.len(),
            file,
        })
    })
}

/// Every finished map in the game and its addons. Old addons have to be unpacked, so only one
/// with a map called `name` is looked into.
fn everywhere(gmod: &Path, name: &str, cache: &Path, stop: &AtomicBool) -> Vec<Inside> {
    let game = gmod.join("garrysmod");
    let mut out: Vec<Inside> = maps_in(&game.join("maps")).collect();
    out.extend(maps_in(&game.join("download/maps")));
    let steam = gmod.parent().and_then(Path::parent);
    let steam = steam.map(|s| s.join("workshop/content/4000"));
    let bought = steam
        .iter()
        .flat_map(|s| inside(s))
        .flat_map(|f| inside(&f));
    for addon in inside(&game.join("addons")).into_iter().chain(bought) {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if addon.is_dir() {
            out.extend(maps_in(&addon.join("maps")));
            continue;
        }
        let old = ends(&addon, "bin");
        let known = || content::map_names(&addon).unwrap_or_default();
        if ends(&addon, "gma") || old && known().iter().any(|n| same(name, n)) {
            out.extend(content::maps(&addon, cache).unwrap_or_default());
        }
    }
    out
}

/// Whether an open map was made from a finished one, going by its name.
fn same(open: &str, finished: &str) -> bool {
    let (open, finished) = (open.to_lowercase(), finished.to_lowercase());
    let rest = open.strip_prefix(&finished);
    // Such as gm_house_d or gm_house_2, but not gm_housing.
    !finished.is_empty() && rest.is_some_and(|r| r.is_empty() || r.starts_with('_'))
}

/// The map with the most of `missing`, which has paths such as `materials/a/b.vmt`. `name` is
/// what the open map is called.
pub fn best(
    missing: &[String],
    name: &str,
    gmod: &Path,
    cache: &Path,
    stop: &AtomicBool,
) -> Option<Offer> {
    let missing: Vec<String> = missing.iter().filter_map(|m| tidy(m)).collect();
    let offers = everywhere(gmod, name, cache, stop)
        .into_iter()
        .filter_map(|map| {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let (start, len) = zip_in(&map).ok()??;
            let pack = Pack::zip(&map.file, start, len).ok()?;
            let has = missing.iter().filter(|m| pack.has(m)).count();
            (has > 0).then_some(Offer { map, has })
        });
    offers.max_by_key(|o| (o.has, same(name, &o.map.name)))
}
