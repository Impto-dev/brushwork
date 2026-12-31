//! The models somebody brought in: a folder with their files, and a card for each.

use crate::make::*;
use crate::mesh::{bounds, Object, Shape, Tri};
use content::Content;
use edit::{Batch, Command, NewEntity};
use scene::math::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};
use vmf::Document;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub name: String,
    /// Where it came from.
    pub file: PathBuf,
    /// Length and time of that file when it was read.
    pub stamp: (u64, u64),
    pub settings: Settings,
    /// See [`base`]. It stays the same when the file changes, so what is in the map stays put.
    pub base: Vec3,
    pub made: Made,
    /// When, in milliseconds.
    pub time: u64,
    /// Reads the file again each time it is saved.
    pub follow: bool,
    /// There is an older version to go back to.
    #[serde(default)]
    pub older: bool,
    #[serde(default)]
    pub objects: Vec<Known>,
    /// What is different from the version before, for people.
    #[serde(default)]
    pub changes: Vec<String>,
}

/// An object, as far as it is remembered to say what changed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Known {
    name: String,
    size: Vec3,
    /// Another number for another shape.
    shape: i64,
    paints: BTreeSet<String>,
}

fn known(shape: &Shape) -> Vec<Known> {
    let one = |o: &Object| {
        let points = || o.tris.iter().flat_map(|t| t.at);
        let (low, high) = bounds(points()).unwrap_or_default();
        let sum: f64 = points()
            .enumerate()
            .map(|(i, p)| dot(p, [1.0, 1.7, 2.3]) * (1.0 + (i % 7) as f64))
            .sum();
        let paint = |t: &Tri| Some(shape.paints.get(t.paint)?.name.clone());
        Known {
            name: o.name.clone(),
            size: sub(high, low),
            shape: (sum * 100.0).round() as i64,
            paints: o.tris.iter().filter_map(paint).collect(),
        }
    };
    shape.objects.iter().map(one).collect()
}

fn changes(old: &[Known], new: &[Known]) -> Vec<String> {
    let mut out = Vec::new();
    for n in new {
        let Some(o) = old.iter().find(|o| o.name == n.name) else {
            out.push(format!("{}: new", n.name));
            continue;
        };
        let mut what = Vec::new();
        let by = |i: usize| n.size[i] - o.size[i];
        let much = |i: usize| by(i).abs() > 0.005 * o.size[i].abs().max(0.1);
        let grown: Vec<f64> = (0..3).filter(|i| much(*i)).map(by).collect();
        if !grown.is_empty() {
            what.push(match grown.iter().filter(|b| **b > 0.0).count() {
                0 => "smaller".to_string(),
                n if n == grown.len() => "bigger".to_string(),
                _ => "another size".to_string(),
            });
        } else if n.shape != o.shape {
            what.push("changed".to_string());
        }
        let fresh: Vec<&str> = n.paints.difference(&o.paints).map(String::as_str).collect();
        if !fresh.is_empty() {
            what.push(format!("new texture {}", fresh.join(", ")));
        }
        if !what.is_empty() {
            out.push(format!("{}: {}", n.name, what.join(", ")));
        }
    }
    let gone = old.iter().filter(|o| new.iter().all(|n| n.name != o.name));
    out.extend(gone.map(|o| format!("{}: gone", o.name)));
    out
}

/// What making a model needs.
pub struct With<'a> {
    pub gmod: &'a Path,
    pub content: &'a Content,
    /// Emptied first.
    pub work: &'a Path,
    pub stop: &'a AtomicBool,
}

pub struct Library {
    /// Holds `materials` and `models`, like the game.
    pub folder: PathBuf,
}

pub fn stamp(file: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(file).ok()?;
    let time = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((m.len(), time.as_millis() as u64))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |t| t.as_millis() as u64)
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir_all(to)?;
    for f in fs::read_dir(from)?.flatten() {
        copy(&f.path(), &to.join(f.file_name()))?;
    }
    Ok(())
}

/// Copies the files that are not there yet.
fn fill(from: &Path, to: &Path) -> std::io::Result<()> {
    for f in fs::read_dir(from).into_iter().flatten().flatten() {
        let new = to.join(f.file_name());
        if !new.exists() {
            fs::create_dir_all(to)?;
            fs::copy(f.path(), new)?;
        }
    }
    Ok(())
}

const GONE: &str = "That model is gone.";

impl Library {
    fn card_file(&self, name: &str) -> PathBuf {
        self.folder
            .join("cards")
            .join(format!("{}.json", plain(name)))
    }

    /// Where the models of this person are in the game's folders. Random letters keep two people
    /// with a model of the same name apart, because the game mixes the files of all maps.
    pub fn home(&self) -> Result<String, String> {
        let file = self.folder.join("id.txt");
        let known = fs::read_to_string(&file).unwrap_or_default();
        let known = known.trim();
        if known.len() == 6 && known.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Ok(format!("brushwork/{known}"));
        }
        let mut bytes = [0u8; 6];
        getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
        let letters = b"abcdefghijkmnpqrstuvwxyz23456789";
        let id: String = bytes
            .iter()
            .map(|b| letters[*b as usize % letters.len()] as char)
            .collect();
        let write = fs::create_dir_all(&self.folder).and_then(|()| fs::write(&file, &id));
        write.map_err(|e| format!("The model could not be kept. {e}"))?;
        Ok(format!("brushwork/{id}"))
    }

    pub fn cards(&self) -> Vec<Card> {
        let all = fs::read_dir(self.folder.join("cards"));
        let all = all.into_iter().flatten().flatten();
        let mut all: Vec<Card> = all
            .filter_map(|e| serde_json::from_slice(&fs::read(e.path()).ok()?).ok())
            .collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    pub fn card(&self, name: &str) -> Option<Card> {
        serde_json::from_slice(&fs::read(self.card_file(name)).ok()?).ok()
    }

    /// The card of a model in the map.
    pub fn of(&self, model: &str) -> Option<Card> {
        let path = model.to_lowercase().replace('\\', "/");
        let home = format!("models/{}/", self.home().ok()?);
        let name = path.strip_prefix(&home)?.strip_suffix(".mdl")?;
        self.card(name)
            .or_else(|| self.card(name.strip_suffix("_prop")?))
    }

    /// The name for a file: the one it has already, or a new one.
    pub fn name(&self, file: &Path) -> String {
        let cards = self.cards();
        if let Some(c) = cards.iter().find(|c| c.file == file) {
            return c.name.clone();
        }
        let first = plain(&file.file_stem().unwrap_or_default().to_string_lossy());
        // This ending has a meaning of its own.
        let first = first.strip_suffix("_prop").unwrap_or(&first).to_string();
        let taken = |n: &str| cards.iter().any(|c| c.name == n);
        let mut name = first.clone();
        let mut n = 2;
        while taken(&name) {
            name = format!("{first}_{n}");
            n += 1;
        }
        name
    }

    /// The folders and files of one model, from the library's folder.
    fn files(&self, home: &str, name: &str) -> Vec<String> {
        let mut out = vec![
            format!("materials/models/{home}/{name}"),
            format!("materials/{home}/{name}"),
        ];
        for n in [name.to_string(), format!("{name}_prop")] {
            for e in ["mdl", "vvd", "phy", "dx90.vtx", "dx80.vtx", "sw.vtx"] {
                out.push(format!("models/{home}/{n}.{e}"));
            }
        }
        out
    }

    /// Moves one model's files from one folder to another. What was there is gone after this.
    fn shift(&self, files: &[String], from: &Path, to: &Path) -> std::io::Result<()> {
        for f in files {
            let (a, b) = (from.join(f), to.join(f));
            if b.is_dir() {
                fs::remove_dir_all(&b)?;
            } else if b.is_file() {
                fs::remove_file(&b)?;
            }
            if a.exists() {
                fs::create_dir_all(b.parent().unwrap_or(to))?;
                if fs::rename(&a, &b).is_err() {
                    // Another disk.
                    copy(&a, &b)?;
                }
            }
        }
        Ok(())
    }

    /// Makes the model and puts it in the library. The version before stays, to go back to.
    pub fn bring(
        &self,
        file: &Path,
        was: (u64, u64),
        shape: &Shape,
        settings: &Settings,
        with: &With,
    ) -> Result<Card, String> {
        let write = |e: std::io::Error| format!("The model could not be kept. {e}");
        let name = self.name(file);
        let home = self.home()?;
        let old = self.card(&name).filter(|c| c.file == file);
        let start = match &old {
            Some(c) if c.settings.upright == settings.upright => c.base,
            _ => base(shape, settings),
        };
        let job = Job {
            gmod: with.gmod,
            content: with.content,
            work: with.work,
            folder: &home,
            name: &name,
            stop: with.stop,
        };
        let made = make(shape, settings, start, &job)?;
        let files = self.files(&home, &name);
        let mut card = Card {
            name: name.clone(),
            file: file.into(),
            stamp: was,
            settings: settings.clone(),
            base: start,
            made,
            time: now(),
            follow: old.as_ref().is_none_or(|c| c.follow),
            older: old.as_ref().is_some_and(|c| c.older),
            objects: known(shape),
            changes: old.as_ref().map(|c| c.changes.clone()).unwrap_or_default(),
        };
        let before = self.folder.join("before").join(&name);
        // Only another version of the file is worth keeping, not each try with the settings.
        if let Some(c) = old.as_ref().filter(|c| c.stamp != was) {
            self.shift(&files, &self.folder, &before).map_err(write)?;
            fs::create_dir_all(&before)
                .and_then(|()| {
                    fs::write(
                        before.join("card.json"),
                        serde_json::to_vec(c).unwrap_or_default(),
                    )
                })
                .map_err(write)?;
            card.older = true;
            card.changes = changes(&c.objects, &card.objects);
        }
        self.shift(&files, &with.work.join("game"), &self.folder)
            .map_err(write)?;
        if card.older {
            // Blocks in a map may still have a texture that the file does not have any more.
            for f in files.iter().filter(|f| f.starts_with("materials/")) {
                fill(&before.join(f), &self.folder.join(f)).map_err(write)?;
            }
        }
        self.keep(&card)?;
        Ok(card)
    }

    /// Takes a model out again, such as when the rest of a job failed.
    pub fn remove(&self, name: &str) {
        let Some(home) = self.home().ok() else {
            return;
        };
        for f in self.files(&home, name) {
            let f = self.folder.join(f);
            let _ = if f.is_dir() {
                fs::remove_dir_all(f)
            } else {
                fs::remove_file(f)
            };
        }
        let _ = fs::remove_file(self.card_file(name));
    }

    pub fn keep(&self, card: &Card) -> Result<(), String> {
        let file = self.card_file(&card.name);
        let data = serde_json::to_vec(card).map_err(|e| e.to_string())?;
        let write = fs::create_dir_all(file.parent().unwrap_or(&self.folder))
            .and_then(|()| fs::write(file, data));
        write.map_err(|e| format!("The model could not be kept. {e}"))
    }

    /// Goes back to the version before, and keeps this one to go back to again.
    pub fn back(&self, name: &str) -> Result<Card, String> {
        let write = |e: std::io::Error| format!("The older version could not be put back. {e}");
        let card = self.card(name).ok_or(GONE)?;
        let before = self.folder.join("before").join(&card.name);
        let old = fs::read(before.join("card.json")).map_err(write)?;
        let mut old: Card =
            serde_json::from_slice(&old).map_err(|_| "There is no older version.")?;
        let files = self.files(&self.home()?, &card.name);
        let aside = self
            .folder
            .join("before")
            .join(format!("{}.swap", card.name));
        self.shift(&files, &before, &aside).map_err(write)?;
        self.shift(&files, &self.folder, &before).map_err(write)?;
        self.shift(&files, &aside, &self.folder).map_err(write)?;
        let _ = fs::remove_dir_all(&aside);
        fs::write(
            before.join("card.json"),
            serde_json::to_vec(&card).unwrap_or_default(),
        )
        .map_err(write)?;
        // It is up to date until the file is saved again.
        old.stamp = card.stamp;
        old.follow = card.follow;
        old.older = true;
        old.changes = changes(&card.objects, &old.objects);
        old.time = now();
        self.keep(&old)?;
        Ok(old)
    }

    /// Which of these files were saved again since they were read. One that is still being
    /// written waits.
    pub fn changed(&self, names: &[String]) -> Vec<String> {
        let changed = |n: &&String| {
            let Some(c) = self.card(n).filter(|c| c.follow) else {
                return false;
            };
            let Some(s) = stamp(&c.file) else {
                return false;
            };
            s != c.stamp && now().saturating_sub(s.1) > 600
        };
        names.iter().filter(changed).cloned().collect()
    }
}

/// Puts a model with blocks or ladders in the map. `values` are those of its prop.
pub fn place(
    map: &Document,
    card: &Card,
    home: &str,
    class: &str,
    origin: Vec3,
    values: &[(String, String)],
) -> Result<edit::Applied, String> {
    let mut batch = Batch::new(map);
    let mut keys = Vec::new();
    let made = &card.made;
    if !made.blocks.is_empty() {
        keys.extend(batch.run(&Command::AddSolids {
            list: made.blocks.clone(),
        })?);
    }
    let mut list = Vec::new();
    let point = |v: Vec3| v.map(|n| format!("{:.2}", n)).join(" ");
    for l in &made.ladders {
        let entity = |class: &str, origin: Vec3, more: Vec<(String, String)>| NewEntity {
            class: class.into(),
            origin,
            values: more,
        };
        list.push(entity(
            "func_useableladder",
            l.foot,
            vec![
                ("point0".into(), point(l.foot)),
                ("point1".into(), point(l.top)),
            ],
        ));
        // Where you step off: in front of it below, and on what it leads to above.
        let behind = mul(l.front, -56.0);
        list.push(entity(
            "info_ladder_dismount",
            add(l.foot, mul(l.front, 20.0)),
            Vec::new(),
        ));
        list.push(entity(
            "info_ladder_dismount",
            add(add(l.top, behind), [0.0, 0.0, 2.0]),
            Vec::new(),
        ));
    }
    if !list.is_empty() {
        keys.extend(batch.run(&Command::AddEntities { list })?);
    }
    let get = |k: &str| values.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let angles = get("angles").and_then(vec3).unwrap_or_default();
    batch.run(&Command::Transform {
        keys: keys.clone(),
        matrix: edit::placed(angles, origin),
        texture_lock: true,
    })?;
    if made.prop {
        let mut values = values.to_vec();
        for (k, v) in &mut values {
            if k == "model" && !made.blocks.is_empty() {
                *v = format!("models/{home}/{}_prop.mdl", card.name);
            }
        }
        keys.extend(batch.run(&Command::AddEntity {
            class: class.into(),
            origin,
            values,
        })?);
    }
    let mut done = batch.finish();
    done.select = Some(keys);
    Ok(done)
}
