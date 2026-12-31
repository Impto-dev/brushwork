//! Keeps a copy of unsaved work, so a crash loses seconds and not hours.
//! Each running editor has its own folder and holds a lock in it. A folder nobody holds
//! was left behind by an editor that did not close properly.

use serde::{Deserialize, Serialize};
use session::{stamp, write_safely, Session};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub struct Recovery {
    root: PathBuf,
    own: PathBuf,
    /// Held until the editor closes. The system lets go of it even after a crash.
    lock: Option<File>,
    kept: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Info {
    path: Option<PathBuf>,
    disk: Option<(u64, u64)>,
}

#[derive(Serialize)]
pub struct Found {
    pub folder: PathBuf,
    /// The map it belongs to.
    pub path: Option<PathBuf>,
    /// Milliseconds since 1970.
    pub time: u64,
}

impl Recovery {
    pub fn new(root: PathBuf) -> Recovery {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let time = time.map_or(0, |t| t.as_millis());
        let own = root.join(format!("{time}-{}", std::process::id()));
        Recovery {
            root,
            own,
            lock: None,
            kept: None,
        }
    }

    /// Writes the copy if there is something new to keep. Cheap to call often.
    pub fn keep(&mut self, session: &Session) -> std::io::Result<()> {
        if !session.changed() {
            self.clear();
            return Ok(());
        }
        if self.kept == Some(session.number()) {
            return Ok(());
        }
        if self.lock.is_none() {
            fs::create_dir_all(&self.own)?;
            let f = File::create(self.own.join("lock"))?;
            f.lock()?;
            self.lock = Some(f);
        }
        let disk = session.path.as_deref().and_then(stamp);
        let info = Info {
            path: session.path.clone(),
            disk,
        };
        write_safely(&self.own.join("info.json"), &serde_json::to_vec(&info)?)?;
        write_safely(&self.own.join("map.vmf"), &session.map().to_bytes())?;
        self.kept = Some(session.number());
        Ok(())
    }

    /// The work was saved or given up on purpose.
    pub fn clear(&mut self) {
        self.kept = None;
        if self.lock.take().is_some() {
            let _ = fs::remove_dir_all(&self.own);
        }
    }

    /// Work left behind by editors that are no longer running, newest first.
    pub fn found(&self) -> Vec<Found> {
        let folders = fs::read_dir(&self.root).into_iter().flatten().flatten();
        let mut out: Vec<Found> = folders
            .filter_map(|e| {
                let folder = e.path();
                let (_, time) = stamp(&folder.join("map.vmf"))?;
                abandoned(&folder).then(|| {
                    let path = info(&folder).and_then(|i| i.path);
                    Found { folder, path, time }
                })
            })
            .collect();
        out.sort_by_key(|f| std::cmp::Reverse(f.time));
        out
    }

    fn check(&self, folder: &Path) -> Result<(), String> {
        let ours = folder.parent() == Some(&self.root) && abandoned(folder);
        ours.then_some(()).ok_or("That copy is gone.".into())
    }

    pub fn restore(&self, folder: &Path) -> Result<Session, String> {
        self.check(folder)?;
        let data = fs::read(folder.join("map.vmf")).map_err(|e| e.to_string())?;
        let info = info(folder);
        let disk = info.as_ref().and_then(|i| i.disk);
        Session::recover(&data, info.and_then(|i| i.path), disk)
    }

    pub fn forget(&self, folder: &Path) -> Result<(), String> {
        self.check(folder)?;
        fs::remove_dir_all(folder).map_err(|e| e.to_string())
    }
}

fn info(folder: &Path) -> Option<Info> {
    serde_json::from_slice(&fs::read(folder.join("info.json")).ok()?).ok()
}

fn abandoned(folder: &Path) -> bool {
    File::open(folder.join("lock")).is_ok_and(|f| f.try_lock().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use edit::Command;

    #[test]
    fn unsaved_work_comes_back() {
        let root = std::env::temp_dir().join(format!("gme-recovery-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("a.vmf");
        fs::write(&file, "world\n{\n}\n").unwrap();
        let mut s = Session::open(&file).unwrap();
        let copies = root.join("copies");
        let mut r = Recovery::new(copies.clone());
        r.keep(&s).unwrap();
        assert!(!copies.exists(), "nothing to keep yet");
        s.edit(&Command::AddBlock {
            low: [0.0; 3],
            high: [8.0; 3],
            material: "a".into(),
        })
        .unwrap();
        r.keep(&s).unwrap();
        let next = Recovery::new(copies.clone());
        assert!(next.found().is_empty(), "the first editor is still running");
        // The first editor crashes: its lock goes, its copy stays.
        r.lock = None;
        let found = next.found();
        assert_eq!((found.len(), found[0].path.as_ref()), (1, Some(&file)));
        let mut back = next.restore(&found[0].folder).unwrap();
        assert!(back.changed());
        assert_eq!(back.map().to_bytes(), s.map().to_bytes());
        back.save().unwrap();
        // The file is newer than the copy now, so saving the copy must not replace it.
        let mut old = next.restore(&found[0].folder).unwrap();
        fs::write(&file, "world\n{\n\t\"new\" \"1\"\n}\n").unwrap();
        assert!(old.save().is_err());
        assert!(next.restore(&root).is_err() && next.forget(&root).is_err());
        next.forget(&found[0].folder).unwrap();
        assert!(next.found().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
