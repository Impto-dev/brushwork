//! Where scripts are kept. The ready-made ones are part of the program and never change.
//! The user's own are plain `.lua` files in one folder. Those of other people are in a folder inside
//! it, so it is always clear which ones may not be trusted.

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
/// The same for one that somebody else made.
const THEIRS: &str = "other:";
const BIGGEST: u64 = 1 << 20;
const LONGEST_FALL: Duration = Duration::from_secs(20);

/// One script for the shelf.
#[derive(Debug, Serialize)]
pub struct Listed {
    pub id: String,
    /// Made by the user, so it can be changed.
    pub own: bool,
    /// Made by somebody else.
    pub other: bool,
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
        other: is_borrowed(&id),
        id,
        own,
        tool,
        problem,
    }
}

/// Whether somebody else made it. Then it may do less.
pub fn is_borrowed(id: &str) -> bool {
    id.starts_with(THEIRS)
}

fn borrowed(folder: &Path) -> PathBuf {
    folder.join("from others")
}

pub fn list(folder: &Path) -> Vec<Listed> {
    let ready = BUILT_IN.map(|(name, code)| listed(format!("{OURS}{name}"), false, code));
    let own = names(folder).into_iter().filter_map(|n| {
        let code = code(folder, &n).ok()?;
        Some(listed(n, true, &code))
    });
    let others = names(&borrowed(folder)).into_iter().filter_map(|n| {
        let id = format!("{THEIRS}{n}");
        let code = code(folder, &id).ok()?;
        Some(listed(id, false, &code))
    });
    ready.into_iter().chain(own).chain(others).collect()
}

fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lua")))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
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
    let path = match id.strip_prefix(THEIRS) {
        Some(name) => file(&borrowed(folder), name)?,
        None => file(folder, id)?,
    };
    read(&path)
}

fn read(path: &Path) -> Result<String, String> {
    if fs::metadata(path).is_ok_and(|m| m.len() > BIGGEST) {
        return Err("That script is too big.".into());
    }
    let data = fs::read(path).map_err(|e| format!("The script could not be read. {e}"))?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

/// Saves a script and gives back its name. A ready-made or borrowed one becomes a copy of your own.
pub fn save(folder: &Path, id: &str, code: &str) -> Result<String, String> {
    let write = |path: &Path, code: &str| {
        fs::create_dir_all(folder)
            .and_then(|_| write_safely(path, code.as_bytes()))
            .map_err(|e| format!("The script was not saved. {e}"))
    };
    let Some(name) = id.strip_prefix(OURS).or(id.strip_prefix(THEIRS)) else {
        write(&file(folder, id)?, code)?;
        return Ok(id.into());
    };
    file(folder, name)?;
    let id = free(folder, &format!("my_{}", plain(name)))?;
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

/// A script that is not on the shelf yet.
#[derive(Debug, Serialize)]
pub struct Seen {
    /// What its file would be called.
    pub name: String,
    pub code: String,
    pub tool: Option<Tool>,
    pub problem: Option<script::Problem>,
}

/// Looks at a file from somebody else. Only what it says about itself is run.
pub fn look_at(path: &Path) -> Result<Seen, String> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    Ok(seen(&name, &read(path)?))
}

/// The same for text that was pasted. A chat may have put marks around it.
pub fn look_at_text(text: &str) -> Result<Seen, String> {
    if text.len() as u64 > BIGGEST {
        return Err("That script is too big.".into());
    }
    let text = text.trim();
    let inside = text.strip_prefix("```").and_then(|t| t.strip_suffix("```"));
    let code = match inside {
        Some(t) => t.strip_prefix("lua").unwrap_or(t).trim(),
        None => text,
    };
    Ok(seen("", code))
}

fn seen(name: &str, code: &str) -> Seen {
    let (tool, problem) = match script::read(code) {
        Ok(t) => (Some(t), None),
        Err(p) => (None, Some(p)),
    };
    let called = tool.as_ref().map_or("", |t| t.name.as_str());
    Seen {
        name: plain(if name.is_empty() { called } else { name }),
        code: code.into(),
        tool,
        problem,
    }
}

/// A name for a file that is fine everywhere.
fn plain(name: &str) -> String {
    let fine = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let name: String = name.to_lowercase().chars().map(fine).take(60).collect();
    let words: Vec<&str> = name.split('_').filter(|w| !w.is_empty()).collect();
    match words.join("_") {
        n if n.is_empty() => "script".into(),
        n if is_taken(&n) => format!("script_{n}"),
        n => n,
    }
}

/// Windows keeps a few names for itself.
fn is_taken(name: &str) -> bool {
    let port = name.strip_prefix("com").or(name.strip_prefix("lpt"));
    ["con", "prn", "aux", "nul"].contains(&name)
        || port.is_some_and(|n| n.len() == 1 && n.starts_with(|c: char| c.is_ascii_digit()))
}

/// Puts a script from somebody else on the shelf. The same one again stays one.
pub fn bring(folder: &Path, name: &str, code: &str) -> Result<String, String> {
    if code.len() as u64 > BIGGEST {
        return Err("That script is too big.".into());
    }
    script::read(code).map_err(|p| p.to_string())?;
    let place = borrowed(folder);
    let path = |n: &str| place.join(format!("{n}.lua"));
    // A chat can leave out empty lines at the end.
    let lines = |c: &str| c.trim().replace("\r\n", "\n");
    let same = |n: &String| read(&path(n)).is_ok_and(|c| lines(&c) == lines(code));
    if let Some(n) = names(&place).iter().find(|n| same(n)) {
        return Ok(format!("{THEIRS}{n}"));
    }
    let name = free(&place, &plain(name))?;
    fs::create_dir_all(&place)
        .and_then(|()| write_safely(&path(&name), code.as_bytes()))
        .map_err(|e| format!("The script was not saved. {e}"))?;
    Ok(format!("{THEIRS}{name}"))
}

/// Takes one from somebody else off the shelf again. Nothing else can be removed this way.
pub fn drop_borrowed(folder: &Path, id: &str) -> Result<(), String> {
    let name = id.strip_prefix(THEIRS).ok_or("That script is yours.")?;
    fs::remove_file(file(&borrowed(folder), name)?)
        .map_err(|e| format!("The script could not be removed. {e}"))
}

/// The code with the name of its maker in it, ready to give away. An empty name takes it out.
pub fn signed(code: &str, by: &str) -> String {
    let fine = |c: &char| !c.is_control() && !['"', '\\'].contains(c);
    let by: String = by.chars().filter(fine).take(60).collect();
    let by = by.trim();
    let is_right = |code: &str| script::read(code).is_ok_and(|t| t.by == by);
    if is_right(code) {
        return code.into();
    }
    let is_by = |line: &&str| {
        let rest = line.trim().strip_prefix("by = \"");
        rest.is_some_and(|r| r.ends_with("\","))
    };
    let old = code.split_inclusive('\n').find(is_by);
    let mut new = old.map_or(code.to_string(), |line| code.replacen(line, "", 1));
    const START: &str = "tool {";
    if let (Some(n), false) = (new.find(START), by.is_empty()) {
        let n = n + START.len();
        let alone = new[n..].trim_start_matches([' ', '\r']).starts_with('\n');
        let line = if alone { "\n " } else { "" };
        new.insert_str(n, &format!("{line} by = \"{by}\","));
    }
    // Somebody may have written it in another way. Then it stays as it is.
    if is_right(&new) {
        new
    } else {
        code.into()
    }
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
/// One that is `borrowed` can't put code for the game in the map.
pub fn run(
    borrowed: bool,
    code: &str,
    map: &vmf::Document,
    call: &script::Call,
    content: &Arc<RwLock<Content>>,
    folder: &Path,
) -> Result<(edit::Applied, Report), String> {
    let start = Instant::now();
    let done = script::run(code, map, call, game(content, parts_file(folder)), borrowed)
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

    #[test]
    fn scripts_of_others_stay_apart() {
        let f = crate::tests::folder("borrowed");
        let bridge = "tool {\n  name = \"Rope bridge!\",\n}\nfunction build(at, s) end";
        let seen = look_at_text(&format!("```lua\n{bridge}\n```\n")).unwrap();
        assert_eq!(
            (seen.name.as_str(), seen.code.as_str()),
            ("rope_bridge", bridge)
        );
        let id = bring(&f, &seen.name, &seen.code).unwrap();
        assert_eq!(id, "other:rope_bridge");
        assert!(is_borrowed(&id) && !is_borrowed("ready:arch") && !is_borrowed("rope_bridge"));
        // The same again is the same one, another with that name is not.
        assert_eq!(bring(&f, "again", bridge).unwrap(), id);
        let pasted = format!("{}\r\n\r\n", bridge.trim());
        assert_eq!(bring(&f, "again", &pasted).unwrap(), id);
        let other = bring(&f, "Rope Bridge", &format!("{bridge}\n-- newer")).unwrap();
        assert_eq!(other, "other:rope_bridge_2");
        assert!(bring(&f, "x", "function").is_err());
        let all = list(&f);
        let theirs: Vec<&Listed> = all.iter().filter(|l| l.other).collect();
        assert!(theirs.len() == 2 && theirs.iter().all(|l| !l.own && l.tool.is_some()));
        // Saving it makes a copy of your own, and leaves the other as it was.
        assert_eq!(save(&f, &id, "changed").unwrap(), "my_rope_bridge");
        assert_eq!(code(&f, &id).unwrap(), bridge);
        for bad in [
            "other:../my_rope_bridge",
            "my_rope_bridge",
            "ready:arch",
            "other:",
        ] {
            assert!(drop_borrowed(&f, bad).is_err(), "{bad}");
        }
        drop_borrowed(&f, &id).unwrap();
        assert!(code(&f, &id).is_err() && code(&f, "my_rope_bridge").is_ok());
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn file_names_are_fine_on_windows() {
        for (name, want) in [
            ("My Tower", "my_tower"),
            ("../../evil", "evil"),
            ("con", "script_con"),
            ("", "script"),
            ("\u{442}\u{43e}", "script"),
        ] {
            assert_eq!(plain(name), want);
        }
    }

    #[test]
    fn the_maker_is_written_in_the_script() {
        let by = |code: &str| script::read(code).unwrap().by;
        for (_, code) in BUILT_IN {
            let one = signed(code, "Sam \"x\" \\");
            assert_eq!(by(&one), "Sam x");
            let two = signed(&one, "Kim");
            assert_eq!(by(&two), "Kim");
            assert_eq!(signed(&two, ""), code);
            assert_eq!(signed(code, ""), code);
        }
        let short = "tool { name = \"A\" }\nfunction build() end";
        assert_eq!(by(&signed(short, "Sam")), "Sam");
        // Nothing to write it in.
        let none = "function build() end";
        assert_eq!(signed(none, "Sam"), none);
    }
}
