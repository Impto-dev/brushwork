//! Where scripts are kept. The ready-made ones are part of the program and never change.
//! The user's own are plain `.lua` files in one folder.

use crate::{props, write_safely};
use content::{look, model, Content};
use script::{Tool, BUILT_IN, NEW};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

/// In front of the name of a ready-made script. A file name cannot have a colon.
const OURS: &str = "ready:";
const BIGGEST: u64 = 1 << 20;
const LONGEST_FALL: Duration = Duration::from_secs(20);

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

/// What a script did, for the result line.
#[derive(Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub brushes: usize,
    pub entities: usize,
    pub changed: usize,
    pub log: Vec<String>,
    pub ms: u64,
}

/// Where the user's marked parts of textures are: next to the scripts.
pub fn parts_file(folder: &Path) -> PathBuf {
    folder.with_file_name("texture parts.json")
}

/// Runs a script on a copy of the map. `folder` has the user's own scripts. `Session::put` makes the result real.
pub fn run(
    code: &str,
    map: &vmf::Document,
    call: &script::Call,
    content: &Arc<RwLock<Content>>,
    folder: &Path,
) -> Result<(edit::Applied, Report), String> {
    let start = Instant::now();
    let done = script::run(code, map, call, game(content, parts_file(folder)))
        .map_err(|p| p.to_string())?;
    let report = Report {
        name: script::read(code).map_or("Script".into(), |t| t.name),
        brushes: done.brushes,
        entities: done.entities,
        changed: done.changed,
        log: done.log,
        ms: start.elapsed().as_millis() as u64,
    };
    Ok((done.applied, report))
}

/// What a script may learn from the game's files.
fn game(content: &Arc<RwLock<Content>>, own: PathBuf) -> script::Game {
    let [a, b, c, d] = [(); 4].map(|_| content.clone());
    let model = move |path: &str| {
        let content = a.read().unwrap_or_else(|e| e.into_inner());
        let m = model::Model::load(&content, path, 0)?;
        // Eight numbers for each point. The third is its height.
        let low = m.vertices.iter().skip(2).step_by(8);
        Some(script::Model {
            low: low.fold(0.0, |a: f32, b| a.min(*b)).into(),
            still: m.still,
            moves: m.moves,
        })
    };
    let texture = move |name: &str| {
        let content = b.read().unwrap_or_else(|e| e.into_inner());
        if content.is_empty() {
            // Without the game any size will do.
            return Some(script::Shown {
                start: [0.0; 2],
                size: [512.0; 2],
            });
        }
        let [left, top, right, bottom] = look::shown(&look::picture(&content, name, 512)?);
        Some(script::Shown {
            start: [left, top],
            size: [right - left, bottom - top],
        })
    };
    let parts = move |name: &str| {
        let content = c.read().unwrap_or_else(|e| e.into_inner());
        let found = content::parts::find(&content, &own, name).list.into_iter();
        let part = |p: content::parts::Part| {
            let (start, size) = (p.start, p.size);
            (p.name, script::Shown { start, size })
        };
        Some(found.map(part).collect())
    };
    let shapes = props::Shapes::default();
    let settle = move |map: &vmf::Document, keys: &[u32], how: &script::Settle| match *how {
        script::Settle::Rest { way, lean } => {
            let way = match way {
                script::Toward::Down => fall::Way::Down,
                script::Toward::Up => fall::Way::Up,
                script::Toward::Wall => fall::Way::Wall,
            };
            Ok(props::rest(map, &d, &shapes, keys, way, lean))
        }
        script::Settle::Drop {
            bounce,
            push,
            pushed,
            again,
        } => {
            let ask = fall::Ask {
                keys: keys.to_vec(),
                bounce,
                push,
                others: false,
                seed: again,
            };
            let start = Instant::now();
            let stop = || start.elapsed() > LONGEST_FALL;
            let done = props::drop(map, &d, &shapes, &ask, &stop)?;
            Ok((done.steps(pushed), done.fall.lost))
        }
    };
    script::Game {
        settle: Rc::new(settle),
        model: Rc::new(model),
        texture: Rc::new(texture),
        parts: Rc::new(parts),
    }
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
        let f = crate::tests::folder("scripts");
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
