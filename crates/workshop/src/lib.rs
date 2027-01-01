//! Opens finished maps: gets them from the Workshop, turns them back into blocks, and keeps the
//! textures and models that came inside them where Brushwork finds them. Nothing is put in the
//! game's folders.

pub mod find;
pub mod run;
pub mod steam;
pub mod tools;

pub use content::Inside;
use run::{quiet, wait, STOPPED};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Explains an error, unless the person stopped it themselves.
fn or_stopped(e: String, explain: impl FnOnce(String) -> String) -> String {
    if e == STOPPED {
        e
    } else {
        explain(e)
    }
}

fn size_of(folder: &Path) -> u64 {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    all.map(|e| match e.metadata() {
        Ok(m) if m.is_dir() => size_of(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    })
    .sum()
}

/// Whether a file is a finished map, or an addon that can have some.
pub fn is_finished(file: &Path) -> bool {
    let end = file.extension().unwrap_or_default().to_string_lossy();
    ["bsp", "gma", "bin"].contains(&end.to_lowercase().as_str())
}

/// The finished maps in a file. `work` gets what has to be unpacked.
pub fn maps(file: &Path, work: &Path) -> Result<Vec<Inside>, String> {
    let bsp = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bsp"));
    let found = if bsp {
        let len = fs::metadata(file).map_err(|e| e.to_string())?.len();
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        vec![Inside {
            name: name.into(),
            file: file.into(),
            start: 0,
            len,
        }]
    } else {
        content::maps(file, work).map_err(|e| format!("That addon can't be read: {e}."))?
    };
    if found.is_empty() {
        return Err("There is no map in that addon.".into());
    }
    Ok(found)
}

/// Where the zip in a map starts and how long it is. Nothing when it has none.
pub(crate) fn zip_in(map: &Inside) -> Result<Option<(u64, u64)>, String> {
    let odd = || format!("{} is not a map Garry's Mod can open.", map.name);
    let mut f = File::open(&map.file).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(map.start)).map_err(|_| odd())?;
    let mut head = [0; 8 + 64 * 16];
    f.read_exact(&mut head).map_err(|_| odd())?;
    if !head.starts_with(b"VBSP") {
        return Err(odd());
    }
    let word = |at: usize| {
        u64::from(u32::from_le_bytes(
            head[at..at + 4].try_into().unwrap_or_default(),
        ))
    };
    // Part 40 holds the files.
    let (start, len) = (word(8 + 40 * 16), word(12 + 40 * 16));
    if start + len > map.len {
        return Err(format!("{} is damaged or not whole.", map.name));
    }
    Ok((len > 22).then_some((map.start + start, len)))
}

/// A name that is fine for a file everywhere.
fn plain(name: &str) -> String {
    let fine = |c: char| {
        if c.is_ascii_alphanumeric() || "_-".contains(c) {
            c
        } else {
            '_'
        }
    };
    let name: String = name.chars().take(80).map(fine).collect();
    if name.is_empty() {
        "map".into()
    } else {
        name
    }
}

/// Copies a part of a file and gives its hash.
fn copy_part(
    from: &Path,
    start: u64,
    len: u64,
    to: &Path,
    stop: &AtomicBool,
) -> Result<String, String> {
    let text = |e: io::Error| e.to_string();
    let mut f = File::open(from).map_err(text)?;
    f.seek(SeekFrom::Start(start)).map_err(text)?;
    let mut f = f.take(len);
    let mut out = BufWriter::new(File::create(to).map_err(text)?);
    let mut hash = Sha256::new();
    let mut part = vec![0; 1 << 20];
    let mut done = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        let n = f.read(&mut part).map_err(text)?;
        if n == 0 {
            break;
        }
        hash.update(&part[..n]);
        out.write_all(&part[..n]).map_err(text)?;
        done += n as u64;
    }
    out.flush().map_err(text)?;
    if done != len {
        return Err("The file is not whole.".into());
    }
    Ok(tools::hex(&hash.finalize()))
}

/// Keeps the textures and models of a map in `kept`. Nothing when it has none of its own.
pub fn keep(map: &Inside, kept: &Path, stop: &AtomicBool) -> Result<Option<PathBuf>, String> {
    let Some((start, len)) = zip_in(map)? else {
        return Ok(None);
    };
    let pack = content::Pack::zip(&map.file, start, len).map_err(|e| e.to_string())?;
    if pack.is_empty() {
        return Ok(None);
    }
    fs::create_dir_all(kept).map_err(|e| e.to_string())?;
    let name = plain(&map.name);
    let part = kept.join(format!("{name}-{}.part", std::process::id()));
    let done = copy_part(&map.file, start, len, &part, stop).and_then(|hash| {
        let to = kept.join(format!("{name}.{}.zip", &hash[..8]));
        // The same one again: the copy becomes the newest, so it is looked at first.
        let moved = fs::rename(&part, &to);
        moved.or_else(|e| {
            if to.is_file() {
                Ok(())
            } else {
                Err(e.to_string())
            }
        })?;
        Ok(to)
    });
    if done.is_err() || part.exists() {
        let _ = fs::remove_file(&part);
    }
    done.map(Some).map_err(|e| {
        or_stopped(e, |e| {
            format!("Its textures and models could not be kept. {e}")
        })
    })
}

/// Keeps the textures, models, sounds and particles that lie next to a map in its addon. Nothing
/// when there are none. They count as less than what is inside the map, so keep those after this.
pub fn keep_addon(map: &Inside, kept: &Path, stop: &AtomicBool) -> Result<Option<PathBuf>, String> {
    if map.start == 0 {
        // Not in an addon.
        return Ok(None);
    }
    let text = |e: io::Error| e.to_string();
    fs::create_dir_all(kept).map_err(text)?;
    let name = plain(&map.name);
    let part = kept.join(format!("{name}-{}.addon.part", std::process::id()));
    let write = || {
        let mut out = BufWriter::new(File::create(&part)?);
        let mut hash = Sha256::new();
        let any = content::without_maps(&map.file, |data| {
            if stop.load(Ordering::Relaxed) {
                return Err(io::Error::other(STOPPED));
            }
            hash.update(data);
            out.write_all(data)
        })?;
        out.flush()?;
        drop(out);
        if !any {
            return Ok(None);
        }
        let hash = tools::hex(&hash.finalize());
        let to = kept.join(format!("{name}.{}.gma", &hash[..8]));
        if !to.is_file() {
            fs::rename(&part, &to)?;
        }
        Ok(Some(to))
    };
    let done = write();
    let _ = fs::remove_file(&part);
    done.map_err(|e| {
        or_stopped(text(e), |e| {
            format!("The textures and models of the addon could not be kept. {e}")
        })
    })
}

/// A file name in `folder` that is not taken.
fn free(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(format!("{name}.vmf"));
    let more = (2..).map(|n| folder.join(format!("{name}_{n}.vmf")));
    let mut all = std::iter::once(first).chain(more);
    all.find(|p| !p.exists()).unwrap_or_default()
}

pub struct Opened {
    pub file: PathBuf,
    /// Its maker marked it as not to be taken apart.
    pub guarded: bool,
}

/// Turns a map back into blocks and puts it in `folder`. It never replaces a file.
pub fn take_apart(
    map: &Inside,
    java: &Path,
    folder: &Path,
    work: &Path,
    stop: &AtomicBool,
) -> Result<Opened, String> {
    let text = |e: io::Error| e.to_string();
    zip_in(map)?;
    fs::create_dir_all(work).map_err(text)?;
    let name = plain(&map.name);
    let (bsp, vmf) = (
        work.join(format!("{name}.bsp")),
        work.join(format!("{name}.vmf")),
    );
    let _ = fs::remove_file(&vmf);
    copy_part(&map.file, map.start, map.len, &bsp, stop)?;
    let mut c = quiet(java);
    c.args([
        "-Xmx3g",
        "-m",
        "info.ata4.bspsrc.app/info.ata4.bspsrc.app.src.BspSourceLauncher",
    ]);
    // A solid wall can have a see-through texture on a side nobody sees. The compiler then takes the
    // whole wall for see-through, and the map has a hole.
    c.arg("--nodraw_invis-sides");
    c.arg("-o").arg(&vmf).arg(&bsp);
    let done = wait(
        c,
        &work.join("bspsource.txt"),
        Duration::from_secs(900),
        stop,
        &|| {},
    );
    let _ = fs::remove_file(&bsp);
    let (_, said) = done.map_err(|e| {
        or_stopped(e, |e| {
            format!("The map could not be turned back into blocks. {e}")
        })
    })?;
    if !fs::metadata(&vmf).is_ok_and(|m| m.len() > 0) {
        let why = said
            .lines()
            .find(|l| l.contains("ERROR"))
            .unwrap_or_default();
        return Err(
            format!("The map could not be turned back into blocks. {why}")
                .trim()
                .into(),
        );
    }
    fs::create_dir_all(folder).map_err(text)?;
    let to = free(folder, &name);
    // The folders can be on different drives.
    fs::rename(&vmf, &to)
        .or_else(|_| fs::copy(&vmf, &to).map(|_| ()))
        .map_err(text)?;
    Ok(Opened {
        file: to,
        guarded: said.contains("contains anti-decompiling flags"),
    })
}
