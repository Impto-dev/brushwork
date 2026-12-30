//! Opening and saving a map without ever losing work.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use vmf::Document;

pub struct MapFile {
    pub path: PathBuf,
    pub doc: Document,
    /// What the file held when we last read or wrote it.
    on_disk: Vec<u8>,
}

/// Saving would overwrite someone else's work.
pub const CHANGED: &str =
    "This map was changed by another program since you opened it. Use Save as to keep both.";

impl MapFile {
    pub fn open(path: &Path) -> Result<MapFile, String> {
        let on_disk = fs::read(path).map_err(|e| format!("The map could not be read. {e}"))?;
        let doc = Document::parse(&on_disk)
            .map_err(|e| format!("This file is damaged or is not a map. Problem on {e}."))?;
        if doc.blocks("world").next().is_none() {
            return Err("This file is not a map. It has no world section.".into());
        }
        Ok(MapFile {
            path: path.into(),
            doc,
            on_disk,
        })
    }

    pub fn save(&mut self) -> Result<(), String> {
        // If the file was deleted, saving simply brings it back.
        if fs::read(&self.path).is_ok_and(|now| now != self.on_disk) {
            return Err(CHANGED.into());
        }
        self.write(self.path.clone())
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        self.write(path.into())
    }

    /// Writes a new file next to the old one, then swaps them. A crash or a full disk
    /// half way through leaves the old map as it was.
    fn write(&mut self, path: PathBuf) -> Result<(), String> {
        let data = self.doc.to_bytes();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let part = path.with_file_name(format!("{name}.saving"));
        let swap = || {
            let mut f = File::create(&part)?;
            f.write_all(&data)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&part, &path)
        };
        if let Err(e) = swap() {
            let _ = fs::remove_file(&part);
            return Err(format!("The map was not saved. {e}"));
        }
        self.path = path;
        self.on_disk = data;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &[u8] = b"world\r\n{\r\n\t\"id\" \"1\" // mine\r\n}\r\n";

    fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("gme-{name}-{}", std::process::id()));
        fs::create_dir_all(&f).unwrap();
        f
    }

    #[test]
    fn saving_keeps_every_byte() {
        let f = folder("save");
        fs::write(f.join("a.vmf"), MAP).unwrap();
        let mut m = MapFile::open(&f.join("a.vmf")).unwrap();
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
    fn saving_does_not_overwrite_other_changes() {
        let f = folder("changed");
        let path = f.join("a.vmf");
        fs::write(&path, MAP).unwrap();
        let mut m = MapFile::open(&path).unwrap();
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
        let mut m = MapFile::open(&path).unwrap();
        // A folder in the way makes the write fail.
        fs::create_dir(f.join("a.vmf.saving")).unwrap();
        assert!(m.save().is_err());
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
            assert!(MapFile::open(&f.join(name)).is_err(), "{name}");
        }
        fs::remove_dir_all(f).unwrap();
    }
}
