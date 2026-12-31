//! Where scripts are kept. The ready-made ones are part of the program and never change.
//! The user's own are plain `.lua` files in one folder.

use crate::session::write_safely;
use script::{Tool, BUILT_IN, NEW};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// In front of the name of a ready-made script. A file name cannot have a colon.
const OURS: &str = "ready:";
const BIGGEST: u64 = 1 << 20;

/// One script for the shelf.
#[derive(Debug, Serialize)]
pub struct Listed {
    pub id: String,
    /// Made by the user, so it can be changed.
    pub own: bool,
    pub tool: Option<Tool>,
    /// Why it cannot be used.
    pub problem: Option<script::Problem>,
}

fn listed(id: String, own: bool, code: &str) -> Listed {
    let (tool, problem) = match script::read(code) {
        Ok(t) => (Some(t), None),
        Err(p) => (None, Some(p)),
    };
    Listed {
        id,
        own,
        tool,
        problem,
    }
}

pub fn list(folder: &Path) -> Vec<Listed> {
    let ready = BUILT_IN.map(|(name, code)| listed(format!("{OURS}{name}"), false, code));
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lua")))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    let own = names.into_iter().filter_map(|n| {
        let code = code(folder, &n).ok()?;
        Some(listed(n, true, &code))
    });
    ready.into_iter().chain(own).collect()
}

/// Names come from the window, so make sure they stay inside the folder.
fn file(folder: &Path, id: &str) -> Result<PathBuf, String> {
    let bad = id.is_empty() || id.starts_with('.') || id.contains(['/', '\\', ':']);
    if bad || Path::new(id).file_name().is_none_or(|n| n != id) {
        return Err("That is not a script name.".into());
    }
    Ok(folder.join(format!("{id}.lua")))
}

pub fn code(folder: &Path, id: &str) -> Result<String, String> {
    if let Some(name) = id.strip_prefix(OURS) {
        let found = BUILT_IN.iter().find(|b| b.0 == name);
        return found
            .map(|b| b.1.into())
            .ok_or("That script is gone.".into());
    }
    let path = file(folder, id)?;
    if fs::metadata(&path).is_ok_and(|m| m.len() > BIGGEST) {
        return Err("That script is too big.".into());
    }
    let data = fs::read(path).map_err(|e| format!("The script could not be read. {e}"))?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

/// Saves a script and gives back its name. A ready-made one becomes a copy of your own.
pub fn save(folder: &Path, id: &str, code: &str) -> Result<String, String> {
    let write = |path: &Path, code: &str| {
        fs::create_dir_all(folder)
            .and_then(|_| write_safely(path, code.as_bytes()))
            .map_err(|e| format!("The script was not saved. {e}"))
    };
    let Some(name) = id.strip_prefix(OURS) else {
        write(&file(folder, id)?, code)?;
        return Ok(id.into());
    };
    let id = free(folder, &format!("my_{name}"))?;
    write(
        &file(folder, &id)?,
        &code.replacen("name = \"", "name = \"My ", 1),
    )?;
    Ok(id)
}

pub fn create(folder: &Path) -> Result<String, String> {
    let id = free(folder, "my_tool")?;
    save(folder, &id, NEW)
}

/// A name that no file has yet.
fn free(folder: &Path, name: &str) -> Result<String, String> {
    let more = (2..1000).map(|n| format!("{name}_{n}"));
    std::iter::once(name.to_string())
        .chain(more)
        .find(|n| !folder.join(format!("{n}.lua")).exists())
        .ok_or("There are too many scripts with that name.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_scripts_are_files_and_ready_made_ones_never_change() {
        let f = crate::session::tests::folder("scripts");
        assert_eq!(list(&f).len(), BUILT_IN.len());
        let mine = create(&f).unwrap();
        assert_eq!(
            (mine.as_str(), create(&f).unwrap().as_str()),
            ("my_tool", "my_tool_2")
        );
        let arch = code(&f, "ready:arch").unwrap();
        let copy = save(&f, "ready:arch", &arch.replace("160", "200")).unwrap();
        assert_eq!(copy, "my_arch");
        assert_eq!(code(&f, "ready:arch").unwrap(), arch);
        fs::write(f.join("Broken.lua"), "function").unwrap();
        let all = list(&f);
        let own: Vec<&Listed> = all.iter().filter(|l| l.own).collect();
        assert_eq!(own.len(), 4);
        assert!(own[0].id == "Broken" && own[0].problem.is_some());
        assert_eq!(own[1].tool.as_ref().unwrap().name, "My Arch");
        for bad in ["../x", "..", "a/b", "a\\b", "C:x", "", "ready:../x"] {
            assert!(
                code(&f, bad).is_err() && save(&f, bad, "").is_err(),
                "{bad}"
            );
        }
        fs::remove_dir_all(f).unwrap();
    }
}
