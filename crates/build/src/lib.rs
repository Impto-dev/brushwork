//! Turns a map into something Garry's Mod can load, using the game's own compilers.

pub mod check;
mod extra;
pub mod fit;
pub mod game;
pub mod install;
pub mod leak;
pub mod log;
pub mod reflect;
pub mod room;

use check::{Level, Problem};
use content::Content;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::thread;
use std::time::Duration;
use vmf::Document;

pub struct Settings<'a> {
    pub gmod: &'a Path,
    /// Everything made along the way goes in here. It is emptied first.
    pub folder: &'a Path,
    pub name: &'a str,
    /// Best looking light, for a map that is done. Takes much longer.
    pub full: bool,
    /// Go on when the map has a leak.
    pub anyway: bool,
    /// Kinds of entity that must have brushes.
    pub solid: &'a HashSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Shapes,
    Sight,
    Light,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Outcome {
    /// The finished map, if it got that far.
    pub map: Option<PathBuf>,
    pub problems: Vec<Problem>,
    /// The way out of the map, from outside to the thing that can be reached.
    pub leak: Vec<[f64; 3]>,
    /// Files from elsewhere that the map needs. They are inside the finished map.
    pub packed: usize,
    /// How full the finished map is, as the game counts it.
    pub counted: Vec<room::Count>,
    pub log: String,
}

pub const STOPPED: &str = "Stopped.";

pub fn build(
    map: &Document,
    content: &Content,
    s: &Settings,
    stop: &AtomicBool,
    progress: &dyn Fn(Step, u8),
) -> Result<Outcome, String> {
    build_part(map, content, s, stop, progress, None)
}

/// The same, but it can end after a step. Then there is no finished map, only what was counted.
fn build_part(
    map: &Document,
    content: &Content,
    s: &Settings,
    stop: &AtomicBool,
    progress: &dyn Fn(Step, u8),
    last: Option<Step>,
) -> Result<Outcome, String> {
    let map = &map.as_built();
    let scene = scene::build(map);
    let lit = check::is_lit(&scene, s.gmod);
    let mut out = Outcome {
        problems: check::before(&scene, map, s.solid, lit),
        ..Default::default()
    };
    if last.is_none() && out.problems.iter().any(|p| p.level == Level::Stop) {
        return Ok(out);
    }

    let write = |e| format!("The map could not be built. {e}");
    if s.folder.exists() {
        fs::remove_dir_all(s.folder).map_err(write)?;
    }
    fs::create_dir_all(s.folder).map_err(write)?;
    let file = |ending: &str| s.folder.join(format!("{}.{ending}", s.name));
    fs::write(file("vmf"), map.to_bytes()).map_err(write)?;
    let packed = s.folder.join("workshop");
    out.packed = extra::collect(map, &scene, content, s.name, &packed).map_err(write)?;
    let game = extra::game(s.gmod, content, s.folder).map_err(write)?;

    let run = |tool: &str, args: &[&str], out: &mut Outcome, step| {
        run(s, &game, tool, args, stop, &|n| progress(step, n)).map(|(text, ok)| {
            log::read(&text, &scene, &mut out.problems);
            out.log += &text;
            if !ok && !out.problems.iter().any(|p| p.level == Level::Stop) {
                out.problems.push(log::gave_up(tool, &text));
            }
            ok
        })
    };

    progress(Step::Shapes, 0);
    let embed = packed.to_string_lossy();
    let mut args: Vec<&str> = Vec::new();
    if out.packed > 0 {
        args.extend(["-embed", &embed]);
    }
    let before = out.problems.clone();
    let mut ok = run("vbsp", &args, &mut out, Step::Shapes)?;
    // Closing the tiny gaps between faces can need more room than a map has. Then leave them open.
    if !ok && log::too_many_joins(&out.log) {
        out.problems = before;
        out.log += "\nTrying again with -notjunc.\n\n";
        progress(Step::Shapes, 0);
        args.push("-notjunc");
        ok = run("vbsp", &args, &mut out, Step::Shapes)?;
        if ok {
            out.problems.push(log::open_joins());
        }
    }
    out.leak = fs::read_to_string(file("lin"))
        .map(|t| log::line(&t))
        .unwrap_or_default();
    if ok {
        out.counted = room::counted(s.gmod, s.folder, s.name);
    }
    let leaks = out.problems.iter().any(|p| p.leak);
    if !ok || (leaks && !s.anyway) || last == Some(Step::Shapes) {
        return Ok(out);
    }

    // With a leak, or nothing placed in the map yet, the compiler doesn't know what is inside.
    // Then there is nothing to work out, and it leaves this file out.
    if file("prt").is_file() {
        progress(Step::Sight, 0);
        let fast: &[&str] = if s.full { &[] } else { &["-fast"] };
        if !run("vvis", fast, &mut out, Step::Sight)? {
            return Ok(out);
        }
    }
    // Without this step the game shows everything fully bright. With it, but no lights, it is black.
    if lit {
        progress(Step::Light, 0);
        let args: &[&str] = if s.full {
            &[
                "-both",
                "-final",
                "-StaticPropLighting",
                "-StaticPropPolys",
                "-textureshadows",
            ]
        } else {
            // Not `-fast`: it leaves a wall black when only lamps that can be switched light it.
            &["-both", "-noextra"]
        };
        if !run("vrad", args, &mut out, Step::Light)? {
            return Ok(out);
        }
    }
    out.map = Some(file("bsp")).filter(|f| f.is_file());
    Ok(out)
}

/// Runs one compiler. Returns what it wrote and whether it finished well.
fn run(
    s: &Settings,
    game: &Path,
    tool: &str,
    args: &[&str],
    stop: &AtomicBool,
    progress: &dyn Fn(u8),
) -> Result<(String, bool), String> {
    let exe = [format!("bin/win64/{tool}.exe"), format!("bin/{tool}.exe")]
        .iter()
        .map(|p| s.gmod.join(p))
        .find(|p| p.is_file())
        .ok_or(format!(
            "{tool}.exe is missing from Garry's Mod. In Steam, verify the game's files."
        ))?;
    // Leave some of the computer free.
    let cores = thread::available_parallelism().map_or(4, |n| n.get());
    let threads = cores.saturating_sub(2).clamp(1, 32).to_string();
    let mut command = Command::new(exe);
    command
        .current_dir(s.folder)
        .args(["-low", "-novconfig", "-threads", &threads])
        .args(args)
        .arg("-game")
        .arg(game)
        .arg(s.name)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("{tool} could not start. {e}"))?;
    let mut pipe = child.stdout.take().ok_or("no output")?;
    let (send, parts) = channel();
    thread::spawn(move || {
        let mut part = [0; 4096];
        while let Ok(n @ 1..) = pipe.read(&mut part) {
            if send.send(part[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut text = Vec::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(STOPPED.into());
        }
        match parts.recv_timeout(Duration::from_millis(100)) {
            Ok(part) => {
                text.extend(part);
                if let Some(n) = log::tenths(&text) {
                    progress(n);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let ok = child.wait().is_ok_and(|e| e.success());
    let text = String::from_utf8_lossy(&text).replace("\r", "");
    let ok = ok || log::finished_anyway(&text);
    Ok((text, ok))
}

/// Kinds of entity that must have brushes, in lower case.
pub fn solid_kinds(gmod: &Path) -> HashSet<String> {
    let all = content::fgd::load(gmod).into_iter();
    let solid = all.filter(|c| c.solid);
    solid.map(|c| c.name.to_lowercase()).collect()
}

/// A name the compilers and the game's console can handle.
pub fn map_name(path: Option<&Path>) -> String {
    let stem = path.and_then(Path::file_stem).unwrap_or_default();
    let name: String = stem
        .to_string_lossy()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    if name.chars().any(|c| c.is_ascii_alphanumeric()) {
        name
    } else {
        "new_map".into()
    }
}
