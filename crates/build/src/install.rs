//! Puts a finished map where the game looks for maps, and never over a map we did not make.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Length and time of each map we put there. If either differs, someone else changed it.
type Ours = BTreeMap<String, (u64, u64)>;

fn stamp(file: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(file).ok()?;
    let time = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((m.len(), time.as_millis() as u64))
}

/// Returns the name the map got, which differs when the first choice was taken.
/// `list` is a file that remembers which maps are ours.
pub fn install(built: &Path, maps: &Path, name: &str, list: &Path) -> Result<String, String> {
    let mut ours: Ours = fs::read(list)
        .ok()
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default();
    let place = |n: &str| -> PathBuf { maps.join(format!("{n}.bsp")) };
    let free = |n: &String| !place(n).exists() || ours.get(n).copied() == stamp(&place(n));
    let more = (2..100).map(|n| format!("{name}_test{n}"));
    let name = [name.to_string(), format!("{name}_test")]
        .into_iter()
        .chain(more)
        .find(free)
        .ok_or("Too many maps with this name are in the game already.")?;
    let to = place(&name);
    let part = maps.join(format!("{name}.bsp.copying"));
    let copied = fs::create_dir_all(maps)
        .and_then(|()| fs::copy(built, &part))
        .and_then(|_| fs::rename(&part, &to));
    copied.map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("The map could not be put in the game's maps folder. {e}")
    })?;
    if let Some(s) = stamp(&to) {
        ours.insert(name.clone(), s);
    }
    // Losing this list only means the next build gets another name.
    let _ = fs::create_dir_all(list.parent().unwrap_or(maps));
    let _ = fs::write(list, serde_json::to_vec(&ours).unwrap_or_default());
    Ok(name)
}
