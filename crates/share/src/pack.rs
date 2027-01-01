//! Makes the `.gma` file that goes to the Workshop.

use crate::{tool, Uses, Whose};
use content::inside;
use content::Content;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The only ones Steam takes for this game.
pub const TAGS: [&str; 9] = [
    "fun", "roleplay", "scenic", "movie", "realism", "cartoon", "water", "comic", "build",
];

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Ask {
    pub title: String,
    pub tags: Vec<String>,
    /// Groups of files that go along.
    pub with: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Packed {
    pub file: PathBuf,
    pub size: u64,
    /// Everything in it, with its size.
    pub files: BTreeMap<String, u64>,
    /// The Workshop does not take these kinds of files.
    pub refused: Vec<String>,
}

/// Whether the Workshop takes this file.
fn allowed(path: &str) -> bool {
    let is = |folder: &str, endings: &[&str]| {
        path.starts_with(folder) && endings.iter().any(|e| path.ends_with(e))
    };
    path.is_ascii()
        && (is("materials/", &[".vmt", ".vtf", ".png", ".jpg", ".jpeg"])
            || is("materials/colorcorrection/", &[".raw"])
            || is("models/", &[".mdl", ".phy", ".ani", ".vvd", ".vtx"])
            || is("sound/", &[".wav", ".mp3", ".ogg"])
            || is("particles/", &[".pcf"]))
}

/// `built` is the finished map. `folder` is emptied first and holds the result.
pub fn pack(
    gmod: &Path,
    content: &Content,
    built: &Path,
    uses: &Uses,
    ask: &Ask,
    thumb: &[u8],
    folder: &Path,
) -> Result<Packed, String> {
    let title = ask.title.trim();
    if title.is_empty() {
        return Err("Give your map a name first.".into());
    }
    let tags: Vec<String> = ask.tags.iter().map(|t| t.to_lowercase()).collect();
    if tags.len() > 2 || !tags.iter().all(|t| TAGS.contains(&t.as_str())) {
        return Err("Pick up to 2 tags from the list.".into());
    }
    let write = |e| format!("The map could not be packed. {e}");
    let name = built.file_stem().unwrap_or_default().to_string_lossy();
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(write)?;
    }
    let addon = folder.join("addon");
    let mut files = BTreeMap::new();
    let mut put = |path: &str, data: &[u8]| {
        let to = addon.join(path);
        files.insert(path.to_string(), data.len() as u64);
        fs::create_dir_all(to.parent().unwrap_or(&addon))
            .and_then(|()| fs::write(to, data))
            .map_err(write)
    };

    // The compiler put files from addons inside the map. They go along next to it or not at all.
    let theirs: HashSet<String> = uses.groups.iter().flat_map(|g| g.files.clone()).collect();
    let mut extra = uses.scripts.clone();
    let mut refused = Vec::new();
    for g in &uses.groups {
        // Files of other games may not be given away.
        if g.whose == Whose::Game || !ask.with.contains(&g.id) {
            extra.retain(|(name, _)| !g.files.contains(name));
            continue;
        }
        for f in &g.files {
            // Stand-ins for very old computers. The game has no use for them.
            if f.ends_with(".sw.vtx") {
                continue;
            }
            // Goes inside the map.
            if extra.iter().any(|(name, _)| name == f) {
                continue;
            }
            let Some(data) = content.read(f) else {
                return Err(format!("{f} can't be read."));
            };
            if allowed(f) {
                put(f, &data)?;
            } else {
                refused.push(f.clone());
            }
        }
    }
    let map = inside::change(&fs::read(built).map_err(write)?, &theirs, &extra)?;
    put(&format!("maps/{name}.bsp"), &map)?;
    if !thumb.is_empty() {
        put(&format!("maps/thumb/{name}.png"), thumb)?;
    }
    let about = serde_json::json!({ "title": title, "type": "map", "tags": tags, "ignore": [] });
    fs::write(addon.join("addon.json"), about.to_string()).map_err(write)?;

    // Names without a folder, because the tool can't handle letters like é in a path.
    let out = format!("{name}.gma");
    let done = tool(gmod, "gmad")?
        .current_dir(folder)
        .args(["create", "-folder", "addon", "-out", &out, "-warninvalid"])
        .stdout(Stdio::piped())
        .output()
        .map_err(write)?;
    let file = folder.join(&out);
    let size = fs::metadata(&file).map_or(0, |m| m.len());
    let said = String::from_utf8_lossy(&done.stdout).replace('\r', "");
    let lines: Vec<&str> = said.lines().map(str::trim).collect();
    for two in lines
        .windows(2)
        .filter(|l| l[1].starts_with("[Not allowed"))
    {
        if files.remove(two[0]).is_some() {
            refused.push(two[0].into());
        }
    }
    if size == 0 {
        let why = lines
            .iter()
            .rfind(|l| !l.is_empty() && !l.contains("Press any key"));
        return Err(format!(
            "Garry's Mod's packing tool stopped. {}",
            why.copied().unwrap_or_default()
        ));
    }
    let _ = fs::remove_dir_all(&addon);
    Ok(Packed {
        file,
        size,
        files,
        refused,
    })
}
