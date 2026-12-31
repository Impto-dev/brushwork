//! Asks Blender to open a file, without its window. Only Blender can read its own files well.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Writes the scene as glTF, and what could not come along as text.
const SCRIPT: &str = include_str!("export.py");

/// The newest Blender on this computer.
pub fn find() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "blender.exe"
    } else {
        "blender"
    };
    let mut found: Vec<PathBuf> = Vec::new();
    for root in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
    {
        for home in ["Blender Foundation", "Programs/Blender Foundation"] {
            let all = fs::read_dir(Path::new(&root).join(home));
            found.extend(
                all.into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path().join(name)),
            );
        }
    }
    found.retain(|f| f.is_file());
    // The version is part of the folder's name.
    let version = |f: &PathBuf| -> Vec<u32> {
        let folder = f
            .parent()
            .and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy();
        folder
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    found.sort_by_key(version);
    let steam = content::libraries().into_iter();
    let steam = steam
        .map(|l| l.join("steamapps/common/Blender").join(name))
        .find(|f| f.is_file());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = || {
        std::env::split_paths(&path)
            .map(|f| f.join(name))
            .find(|f| f.is_file())
    };
    found.pop().or(steam).or_else(path)
}

pub(crate) fn quiet(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Waits for a program. Gives what it said, or nothing when it was stopped or took too long.
pub(crate) fn wait(
    mut c: Command,
    log: &Path,
    most: Duration,
    stop: &AtomicBool,
) -> Result<String, String> {
    let file = fs::File::create(log).map_err(|e| e.to_string())?;
    let twin = file.try_clone().map_err(|e| e.to_string())?;
    let mut child = c
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(twin)
        .spawn()
        .map_err(|e| e.to_string())?;
    let end = Instant::now() + most;
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        let stopped = stop.load(Ordering::Relaxed);
        if stopped || Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if stopped {
                "Stopped."
            } else {
                "It took too long."
            }
            .into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(String::from_utf8_lossy(&fs::read(log).unwrap_or_default()).into())
}

pub const MISSING: &str = "This kind of file needs Blender, and it was not found on this computer. It is free at blender.org. Or save your model as .glb instead.";

/// Opens the file and gives it back as glTF, with notes for the person. `work` holds what is
/// made along the way.
pub fn open(file: &Path, work: &Path, stop: &AtomicBool) -> Result<(Vec<u8>, Vec<String>), String> {
    let blender = find().ok_or(MISSING)?;
    let write = |e: std::io::Error| format!("The model could not be read. {e}");
    fs::create_dir_all(work).map_err(write)?;
    let (script, out, notes) = (
        work.join("export.py"),
        work.join("model.glb"),
        work.join("notes.txt"),
    );
    fs::write(&script, SCRIPT).map_err(write)?;
    let _ = fs::remove_file(&out);
    let _ = fs::remove_file(&notes);
    let mut c = quiet(&blender);
    // Files can carry programs of their own. Those never run.
    c.args(["--background", "--factory-startup", "--disable-autoexec"]);
    let own = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("blend"));
    if own {
        c.arg(file);
    }
    c.arg("--python-exit-code")
        .arg("7")
        .arg("--python")
        .arg(&script)
        .arg("--")
        .arg(&out)
        .arg(&notes);
    if !own {
        c.arg(file);
    }
    let said = wait(c, &work.join("blender.txt"), Duration::from_secs(180), stop).map_err(|e| {
        if e == "Stopped." {
            e
        } else {
            format!("Blender could not open it. {e}")
        }
    })?;
    let data = fs::read(&out).map_err(|_| {
        let newer = said.contains("newer") || said.contains("not a blend file");
        let last = said
            .lines()
            .rev()
            .find(|l| l.contains("Error"))
            .unwrap_or_default()
            .trim();
        if newer {
            "This file was saved with a newer Blender than the one on this computer.".into()
        } else {
            let why = if last.is_empty() {
                "The file may be damaged."
            } else {
                last
            };
            format!("Blender could not open it. {why}")
        }
    })?;
    let notes = fs::read_to_string(&notes).unwrap_or_default();
    Ok((data, notes.lines().map(String::from).collect()))
}

/// Shows the file in Blender's own window.
pub fn show(file: &Path) -> Result<(), String> {
    let blender = find().ok_or(MISSING)?;
    Command::new(blender)
        .arg(file)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
