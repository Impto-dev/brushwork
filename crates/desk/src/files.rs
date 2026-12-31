//! Opening and saving. A helper can read any map, but writes only in the maps folder.

use crate::{ask, lock, Desk, Effect, Job, Reply, NO_MAP};
use session::{write_safely, Session};
use std::fs;
use std::path::{Path, PathBuf};

const UNSAVED: &str =
    "The open map has changes that are not saved. Use save_map first, or set discard to true.";
const THEIRS: &str =
    "The person has work in the open editor that is not saved. Build in the map that is open, or ask them to save it first.";
/// Where the older version goes when a map is saved again.
const OLD: &str = "old versions";

/// Refuses to drop work. In the editor it may be somebody else's, so there is no way around it.
fn may_leave(desk: &Desk, open: Option<&Session>, discard: bool) -> Result<(), String> {
    match open.is_some_and(Session::changed) {
        true if desk.live => Err(THEIRS.into()),
        true if !discard => Err(UNSAVED.into()),
        _ => Ok(()),
    }
}

pub fn new_map(desk: &Desk, ask: ask::New, _: &Job) -> Result<Reply, String> {
    let mut map = lock(&desk.map);
    may_leave(desk, map.as_ref(), ask.discard)?;
    *map = Some(Session::new_map());
    let folder = desk.places.maps.display();
    let text = format!("An empty map is open. It will be saved in {folder}.");
    Ok(Reply::from(text).did(Effect::Opened))
}

pub fn open_map(desk: &Desk, ask: ask::Open, job: &Job) -> Result<Reply, String> {
    let mut path = PathBuf::from(ask.map.trim());
    // Another computer would be asked for the file, and learn who is asking.
    if ask.map.trim().starts_with("\\\\") || ask.map.trim().starts_with("//") {
        return Err("Maps on other computers can't be opened.".into());
    }
    if path.is_relative() {
        path = desk.places.maps.join(file_name(&ask.map)?);
    }
    let known = path.extension().is_some_and(|e| {
        let e = e.to_ascii_lowercase();
        e == "vmf" || e == "vmx"
    });
    if !known {
        return Err("Only .vmf files can be opened.".into());
    }
    if !path.is_file() {
        let maps = names(&desk.places.maps);
        let list = match maps.is_empty() {
            true => "The maps folder is empty.".into(),
            false => format!("The maps folder has: {}.", maps.join(", ")),
        };
        return Err(format!("There is no map at {}. {list}", path.display()));
    }
    let opened = Session::open(&path)?;
    {
        let mut map = lock(&desk.map);
        may_leave(desk, map.as_ref(), ask.discard)?;
        *map = Some(opened);
    }
    let all = ask::Describe {
        search: None,
        ids: Vec::new(),
        within: None,
        page: 1,
    };
    Ok(crate::look::describe(desk, all, job)?.did(Effect::Opened))
}

/// Maps in the folder, without their ending.
fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vmf")))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
        .collect();
    names.sort();
    names
}

/// Turns a name into a file name that can't lead anywhere else.
fn file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    let short = name
        .len()
        .checked_sub(4)
        .and_then(|n| name.split_at_checked(n));
    let name = short
        .filter(|s| s.1.eq_ignore_ascii_case(".vmf"))
        .map_or(name, |s| s.0);
    let fine = |c: char| c.is_alphanumeric() || " _-.()".contains(c);
    let first = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    // Windows keeps these names for devices.
    let device = ["con", "prn", "aux", "nul"].contains(&first.as_str())
        || (first.len() == 4 && (first.starts_with("com") || first.starts_with("lpt")));
    let bad = name.is_empty()
        || name.len() > 80
        || name.starts_with('.')
        || name.ends_with(['.', ' '])
        || !name.chars().all(fine)
        || device;
    if bad {
        return Err("Use a plain name such as \"castle\", with letters, numbers, - and _ and without a folder.".into());
    }
    Ok(format!("{name}.vmf"))
}

pub fn save_map(desk: &Desk, ask: ask::Save, _: &Job) -> Result<Reply, String> {
    let mut map = lock(&desk.map);
    let s = map.as_mut().ok_or(NO_MAP)?;
    let folder = &desk.places.maps;
    let own = s.path.as_deref().and_then(Path::file_name);
    let name = match (&ask.name, own) {
        (Some(name), _) => name.clone(),
        (None, Some(own)) => own.to_string_lossy().into_owned(),
        (None, None) => return Err("This map has no name yet. Give one.".into()),
    };
    let path = folder.join(file_name(&name)?);
    fs::create_dir_all(folder).map_err(|e| format!("The maps folder can't be used. {e}"))?;
    // A link could lead out of the folder.
    let link = fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file());
    if link {
        return Err("Something that is not a map has that name. Choose another.".into());
    }
    let mine = s.path.as_ref() == Some(&path);
    let mut kept = String::new();
    if let Ok(old) = fs::read(&path) {
        if !mine && !ask.replace {
            return Err(format!(
                "There is already a map called {name}. Choose another name, or set replace to true. The old one is copied to \"{OLD}\" first."
            ));
        }
        if old != s.map().to_bytes() {
            let copy = keep(folder, &path, &old)?;
            kept = format!(" The version before is in {}.", copy.display());
        }
    }
    if let Some(theirs) = s.path.as_ref().filter(|p| desk.live && **p != path) {
        // The window keeps pointing at the person's own file.
        write_safely(&path, &s.map().to_bytes()).map_err(|e| format!("Not saved. {e}"))?;
        return Ok(format!(
            "A copy is saved as {}.{kept} The person's own file {} was not touched. They save that one themselves.",
            path.display(),
            theirs.display()
        )
        .into());
    }
    s.save_as(&path)?;
    let text = format!("Saved as {}.{kept}", path.display());
    Ok(Reply::from(text).did(Effect::Saved))
}

/// Copies what the file holds to a name that is still free.
fn keep(folder: &Path, path: &Path, old: &[u8]) -> Result<PathBuf, String> {
    let fail = |e| format!("The old version could not be copied, so nothing was saved. {e}");
    let to = folder.join(OLD);
    fs::create_dir_all(&to).map_err(fail)?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let free = (1..100_000)
        .map(|n| to.join(format!("{stem} {n}.vmf")))
        .find(|p| !p.exists());
    let copy = free.ok_or("There are too many old versions of this map.")?;
    write_safely(&copy, old).map_err(fail)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn names_never_lead_out_of_the_folder() {
        assert_eq!(file_name(" gm_castle.VMF ").unwrap(), "gm_castle.vmf");
        assert_eq!(file_name("Dust 2.0").unwrap(), "Dust 2.0.vmf");
        for bad in [
            "",
            ".vmf",
            "..",
            "../a",
            "a/b",
            "a\\b",
            "C:a",
            "C:\\a",
            "a:b",
            "nul",
            "CON.x",
            "com1",
            "a.",
            "a*",
            "\\\\pc\\a",
            ".hidden",
            "a\nb",
        ] {
            assert!(file_name(bad).is_err(), "{bad:?}");
        }
    }
}
