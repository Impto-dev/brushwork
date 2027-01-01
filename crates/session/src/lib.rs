//! The open map: changing it, undo, and saving it without ever losing work.

pub mod props;
pub mod scripts;

use edit::{Applied, Command};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use vmf::Document;

/// Copies share everything that did not change, so many steps cost little memory.
const MOST_STEPS: usize = 500;

/// Goes on over all maps, so a number always means one version of one map.
static LAST: AtomicU64 = AtomicU64::new(0);

fn next() -> u64 {
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// One version of the map. `number` is never used twice, so it can tell versions apart.
#[derive(Clone)]
struct Version {
    map: Document,
    number: u64,
}

/// A change that can be taken back or brought back.
struct Step {
    name: String,
    /// The map on the other side of the change.
    version: Version,
    /// An AI helper did it.
    helper: bool,
}

pub struct Session {
    /// `None` for a new map that has not been saved yet.
    pub path: Option<PathBuf>,
    now: Version,
    /// Each holds the version before the change.
    undo: Vec<Step>,
    redo: Vec<Step>,
    saved: Option<u64>,
    /// What the file held when we last read or wrote it.
    on_disk: Vec<u8>,
}

/// Saving would overwrite someone else's work.
pub const CHANGED: &str =
    "This map was changed by another program since you opened it. Use Save as to keep both.";

impl Session {
    pub fn new_map() -> Session {
        Session::with(None, edit::new_map(), Vec::new())
    }

    fn with(path: Option<PathBuf>, map: Document, on_disk: Vec<u8>) -> Session {
        let number = next();
        Session {
            path,
            now: Version { map, number },
            undo: Vec::new(),
            redo: Vec::new(),
            saved: Some(number),
            on_disk,
        }
    }

    pub fn open(path: &Path) -> Result<Session, String> {
        let data = fs::read(path).map_err(|e| format!("The map could not be read. {e}"))?;
        Ok(Session::with(Some(path.into()), read_map(&data)?, data))
    }

    /// Brings back work from a session that did not close properly.
    /// `disk` is what the map's own file held back then, as length and time.
    pub fn recover(
        data: &[u8],
        path: Option<PathBuf>,
        disk: Option<(u64, u64)>,
    ) -> Result<Session, String> {
        let same = path
            .as_deref()
            .filter(|p| disk.is_some() && stamp(p) == disk);
        // When the file has changed since, `save` notices that and asks for another name.
        let on_disk = same.and_then(|p| fs::read(p).ok()).unwrap_or_default();
        let mut s = Session::with(path, read_map(data)?, on_disk);
        s.saved = None;
        Ok(s)
    }

    pub fn map(&self) -> &Document {
        &self.now.map
    }

    pub fn number(&self) -> u64 {
        self.now.number
    }

    pub fn changed(&self) -> bool {
        self.saved != Some(self.now.number)
    }

    pub fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(|u| u.name.as_str())
    }

    /// Names of everything done so far, oldest first. The guide for a first map reads these.
    pub fn done(&self) -> Vec<&str> {
        self.undo.iter().map(|u| u.name.as_str()).collect()
    }

    pub fn redo_name(&self) -> Option<&str> {
        self.redo.last().map(|r| r.name.as_str())
    }

    pub fn edit(&mut self, command: &Command) -> Result<Applied, String> {
        let done = edit::apply(&self.now.map, command)?;
        self.put(command.name(), &done);
        Ok(done)
    }

    /// Makes a finished change the map as it is now.
    pub fn put(&mut self, name: &str, done: &Applied) {
        self.step(name, done, false);
    }

    /// The same for a change an AI helper made.
    pub fn put_for_helper(&mut self, name: &str, done: &Applied) {
        self.step(name, done, true);
    }

    fn step(&mut self, name: &str, done: &Applied, helper: bool) {
        let after = Version {
            map: done.map.clone(),
            number: next(),
        };
        self.undo.push(Step {
            name: name.into(),
            version: std::mem::replace(&mut self.now, after),
            helper,
        });
        if self.undo.len() > MOST_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Whether an AI helper made the change that undo (or redo) comes to next.
    pub fn helper_is_next(&self, redo: bool) -> bool {
        let steps = if redo { &self.redo } else { &self.undo };
        steps.last().is_some_and(|s| s.helper)
    }

    /// Every version undo can reach and the one now, oldest first. True when a helper made it.
    pub fn versions(&self) -> Vec<(u64, bool)> {
        let numbers = self.undo.iter().map(|s| s.version.number);
        let made = std::iter::once(false).chain(self.undo.iter().map(|s| s.helper));
        numbers.chain([self.now.number]).zip(made).collect()
    }

    /// Goes back to an older version. `redo` can still bring everything back.
    pub fn undo_to(&mut self, number: u64) -> bool {
        if !self.versions().iter().any(|v| v.0 == number) {
            return false;
        }
        while self.now.number != number && self.undo() {}
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(mut step) = self.undo.pop() else {
            return false;
        };
        std::mem::swap(&mut self.now, &mut step.version);
        self.redo.push(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(mut step) = self.redo.pop() else {
            return false;
        };
        std::mem::swap(&mut self.now, &mut step.version);
        self.undo.push(step);
        true
    }

    pub fn save(&mut self) -> Result<(), String> {
        let path = self
            .path
            .clone()
            .ok_or("Choose where to save this map first.")?;
        // If the file was deleted, saving simply brings it back.
        if fs::read(&path).is_ok_and(|now| now != self.on_disk) {
            return Err(CHANGED.into());
        }
        self.save_as(&path)
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        let data = self.now.map.to_bytes();
        write_safely(path, &data).map_err(|e| format!("The map was not saved. {e}"))?;
        self.path = Some(path.into());
        self.on_disk = data;
        self.saved = Some(self.now.number);
        Ok(())
    }
}

fn read_map(data: &[u8]) -> Result<Document, String> {
    let map = Document::parse(data)
        .map_err(|e| format!("This file is damaged or is not a map. Problem on {e}."))?;
    if map.blocks("world").next().is_none() {
        return Err("This file is not a map. It has no world section.".into());
    }
    Ok(map)
}

/// Length and time of a file, to notice changes.
pub fn stamp(path: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(path).ok()?;
    let time = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some((m.len(), time.as_millis() as u64))
}

/// Writes a new file next to the old one, then swaps them. A crash or a full disk
/// half way through leaves the old file as it was.
pub fn write_safely(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = path.with_file_name(format!("{name}.saving"));
    let swap = || {
        let mut f = File::create(&part)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&part, path)
    };
    swap().inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const MAP: &[u8] = b"world\r\n{\r\n\t\"id\" \"1\" // mine\r\n}\r\n";

    pub fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("gme-{name}-{}", std::process::id()));
        fs::create_dir_all(&f).unwrap();
        f
    }

    fn block() -> Command {
        Command::AddBlock {
            low: [0.0; 3],
            high: [64.0; 3],
            material: "a".into(),
        }
    }

    #[test]
    fn saving_keeps_every_byte() {
        let f = folder("save");
        fs::write(f.join("a.vmf"), MAP).unwrap();
        let mut m = Session::open(&f.join("a.vmf")).unwrap();
        m.save().unwrap();
        m.save_as(&f.join("b.vmf")).unwrap();
        assert_eq!(fs::read(f.join("a.vmf")).unwrap(), MAP);
        assert_eq!(fs::read(f.join("b.vmf")).unwrap(), MAP);
        assert_eq!(
            fs::read_dir(&f).unwrap().count(),
            2,
            "nothing is left behind"
        );
        // Deleted while open: saving brings it back.
        fs::remove_file(f.join("b.vmf")).unwrap();
        m.save().unwrap();
        assert_eq!(fs::read(f.join("b.vmf")).unwrap(), MAP);
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn undo_goes_back_to_the_very_same_file() {
        let f = folder("undo");
        fs::write(f.join("a.vmf"), MAP).unwrap();
        let mut m = Session::open(&f.join("a.vmf")).unwrap();
        m.edit(&block()).unwrap();
        m.edit(&block()).unwrap();
        let two = m.map().to_bytes();
        assert!(m.changed() && m.undo_name() == Some("Add block"));
        m.save().unwrap();
        assert!(!m.changed());
        assert!(m.undo() && m.changed() && m.undo() && !m.undo());
        assert_eq!(m.map().to_bytes(), MAP);
        assert!(m.redo() && m.redo() && !m.redo());
        assert!(!m.changed(), "this is what was saved");
        assert_eq!(m.map().to_bytes(), two);
        // A refused edit leaves no step behind.
        m.undo();
        assert!(m.edit(&Command::Delete { keys: vec![0] }).is_err());
        assert_eq!(m.redo_name(), Some("Add block"));
        m.edit(&block()).unwrap();
        assert!(m.redo_name().is_none() && m.changed());
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn saving_does_not_overwrite_other_changes() {
        let f = folder("changed");
        let path = f.join("a.vmf");
        fs::write(&path, MAP).unwrap();
        let mut m = Session::open(&path).unwrap();
        fs::write(&path, "world { }").unwrap();
        assert_eq!(m.save(), Err(CHANGED.into()));
        assert_eq!(fs::read(&path).unwrap(), b"world { }");
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn a_failed_save_keeps_the_old_map() {
        let f = folder("failed");
        let path = f.join("a.vmf");
        fs::write(&path, MAP).unwrap();
        let mut m = Session::open(&path).unwrap();
        m.edit(&block()).unwrap();
        // A folder in the way makes the write fail.
        fs::create_dir(f.join("a.vmf.saving")).unwrap();
        assert!(m.save().is_err() && m.changed());
        assert_eq!(fs::read(&path).unwrap(), MAP);
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn other_files_are_refused() {
        let f = folder("other");
        for (name, text) in [
            ("a", "hello { \"x\" }"),
            ("b", "\"key\" \"value\""),
            ("c", ""),
        ] {
            fs::write(f.join(name), text).unwrap();
            assert!(Session::open(&f.join(name)).is_err(), "{name}");
        }
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn one_undo_removes_everything_a_script_made() {
        let mut m = Session::new_map();
        let before = m.map().to_bytes();
        let call = script::Call {
            at: vec![[0.0; 3]],
            ..Default::default()
        };
        let (_, code) = script::BUILT_IN[0];
        let done = scripts::run(
            false,
            code,
            m.map(),
            &call,
            &Default::default(),
            Path::new("none"),
        );
        let (done, report) = done.unwrap();
        assert_eq!(report.brushes, 21);
        m.put(&report.name, &done);
        assert_eq!(m.done(), ["Spiral stairs"]);
        let after = m.map().to_bytes();
        assert!(m.undo() && !m.undo());
        assert_eq!(m.map().to_bytes(), before);
        assert!(m.redo());
        assert_eq!(m.map().to_bytes(), after);
    }

    #[test]
    fn going_back_past_a_helper_keeps_what_was_there_before() {
        let mut m = Session::new_map();
        m.edit(&block()).unwrap();
        let mine = m.number();
        let bytes = m.map().to_bytes();
        for name in ["Walls", "Roof"] {
            let done = edit::apply(m.map(), &block()).unwrap();
            m.put_for_helper(name, &done);
        }
        assert!(m.helper_is_next(false) && !m.helper_is_next(true));
        m.edit(&block()).unwrap();
        assert!(!m.helper_is_next(false));
        let by: Vec<bool> = m.versions().iter().map(|v| v.1).collect();
        assert_eq!(by, [false, false, true, true, false]);
        assert!(m.undo_to(mine) && m.map().to_bytes() == bytes);
        assert!(m.helper_is_next(true));
        assert!(!m.undo_to(Session::new_map().number()), "another map");
        assert_eq!(m.number(), mine);
        assert!(m.redo() && m.redo() && m.redo() && !m.redo());
        assert_eq!(m.done().len(), 4);
    }
}
