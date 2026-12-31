//! Game archives: Valve's VPK and Garry's Mod's GMA (Workshop addons).
//! Only the file lists are read up front. Files are read when they are needed.

use crate::bytes;
use lzma_rs::decompress::{Options, Stream};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

struct Entry {
    /// VPK archive number, or `HERE` for data in the listed file itself.
    archive: u16,
    offset: u64,
    len: u32,
    /// VPK can keep the first bytes of a file in the directory.
    preload: Vec<u8>,
}

const HERE: u16 = 0x7fff;
/// Nothing the editor reads is near this big, so a larger size means a damaged file.
const MAX_FILE: u32 = 256 << 20;

pub struct Pack {
    path: PathBuf,
    /// Old Workshop addons are squeezed with LZMA. Used ones are unpacked into this folder.
    unpack_to: Option<PathBuf>,
    files: HashMap<String, Entry>,
}

/// Scripts and so on are left out to save memory.
fn wanted(path: &str) -> bool {
    ["materials/", "models/", "sound/"]
        .iter()
        .any(|f| path.starts_with(f))
}

fn bad(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

impl Pack {
    pub fn vpk(path: &Path) -> io::Result<Pack> {
        let data = fs::read(path)?;
        let files = vpk_files(&data).ok_or_else(|| bad("this VPK file is damaged"))?;
        Ok(Pack {
            path: path.into(),
            unpack_to: None,
            files,
        })
    }

    pub fn gma(path: &Path) -> io::Result<Pack> {
        let head = |limit| {
            let mut data = Vec::new();
            File::open(path)?.take(limit).read_to_end(&mut data)?;
            let all = (data.len() as u64) < limit;
            Ok((data, all))
        };
        Ok(Pack {
            path: path.into(),
            unpack_to: None,
            files: gma_files_growing(head)?,
        })
    }

    /// An old Workshop addon (`_legacy.bin`): a GMA squeezed with LZMA.
    pub fn squeezed_gma(path: &Path, cache: &Path) -> io::Result<Pack> {
        // Unpacks only the start of the file. The list is nearly always in it.
        let head = |limit: u64| {
            let mut squeezed = Vec::new();
            File::open(path)?.take(limit).read_to_end(&mut squeezed)?;
            let options = Options {
                allow_incomplete: true,
                ..Default::default()
            };
            let mut stream = Stream::new_with_options(&options, Vec::new());
            // It refuses bytes after the end of the data, which some addons have. A damaged
            // file still fails, because its list will not be whole.
            let _ = stream.write_all(&squeezed);
            let data = stream.finish().map_err(|e| bad(&format!("{e:?}")))?;
            Ok((data, (squeezed.len() as u64) < limit))
        };
        Ok(Pack {
            path: path.into(),
            unpack_to: Some(cache.into()),
            files: gma_files_growing(head)?,
        })
    }

    /// Workshop addons are in a folder named after their number.
    pub fn folder_name(&self) -> String {
        let folder = self.path.parent().and_then(Path::file_name);
        folder.unwrap_or_default().to_string_lossy().into()
    }

    pub fn size(&self, path: &str) -> Option<u64> {
        let e = self.files.get(path)?;
        Some(e.preload.len() as u64 + u64::from(e.len))
    }

    /// The name inside an addon.
    pub fn title(&self) -> Option<String> {
        let mut data = Vec::new();
        let file = File::open(&self.path).ok()?;
        if self.is_squeezed() {
            file.take(64 << 10).read_to_end(&mut data).ok()?;
            let options = Options {
                allow_incomplete: true,
                ..Default::default()
            };
            let mut stream = Stream::new_with_options(&options, Vec::new());
            let _ = stream.write_all(&data);
            data = stream.finish().ok()?;
        } else {
            file.take(64 << 10).read_to_end(&mut data).ok()?;
        }
        let mut at = gma_names(&data)?;
        word(&data, &mut at).filter(|t| data.starts_with(b"GMAD") && !t.trim().is_empty())
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Part of a game, not an addon.
    pub fn from_game(&self) -> bool {
        self.path.extension().is_some_and(|e| e == "vpk")
    }

    pub fn is_squeezed(&self) -> bool {
        self.unpack_to.is_some()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// `path` must be tidied with [`crate::tidy`] first.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let e = self.files.get(path)?;
        let source = if e.archive != HERE {
            let name = self.path.file_name()?.to_str()?;
            let stem = name.strip_suffix("_dir.vpk")?;
            self.path
                .with_file_name(format!("{stem}_{:03}.vpk", e.archive))
        } else if let Some(folder) = &self.unpack_to {
            unpack(&self.path, folder).ok()?
        } else {
            self.path.clone()
        };
        let mut data = e.preload.clone();
        if e.len > 0 {
            let mut f = File::open(source).ok()?;
            f.seek(SeekFrom::Start(e.offset)).ok()?;
            f.take(e.len.into()).read_to_end(&mut data).ok()?;
        }
        (data.len() == e.preload.len() + e.len as usize).then_some(data)
    }
}

/// Unpacks an old addon once and returns where it is.
fn unpack(path: &Path, folder: &Path) -> io::Result<PathBuf> {
    // Two textures can ask for the same addon at once.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("addon");
    let out = folder.join(format!("{stem}-{}.gma", fs::metadata(path)?.len()));
    if !out.exists() {
        fs::create_dir_all(folder)?;
        let part = out.with_extension("part");
        let mut to = BufWriter::new(File::create(&part)?);
        lzma_rs::lzma_decompress(&mut BufReader::new(File::open(path)?), &mut to)
            .map_err(|e| bad(&format!("{e:?}")))?;
        to.flush()?;
        drop(to);
        fs::rename(part, &out)?;
    }
    Ok(out)
}

fn vpk_files(d: &[u8]) -> Option<HashMap<String, Entry>> {
    if bytes::u32(d, 0)? != 0x55aa_1234 {
        return None;
    }
    let start = match bytes::u32(d, 4)? {
        1 => 12,
        2 => 28,
        _ => return None,
    };
    let data_start = start as u64 + u64::from(bytes::u32(d, 8)?);
    let mut at = start;
    let mut files = HashMap::new();
    loop {
        let ext = word(d, &mut at)?;
        if ext.is_empty() {
            return Some(files);
        }
        loop {
            let folder = word(d, &mut at)?;
            if folder.is_empty() {
                break;
            }
            loop {
                let name = word(d, &mut at)?;
                if name.is_empty() {
                    break;
                }
                let preload = bytes::u16(d, at + 4)? as usize;
                let archive = bytes::u16(d, at + 6)?;
                let offset = u64::from(bytes::u32(d, at + 8)?);
                let len = bytes::u32(d, at + 12)?;
                let preload = d.get(at + 18..at + 18 + preload)?.to_vec();
                at += 18 + preload.len();
                let path = format!("{folder}/{name}.{ext}").to_lowercase();
                if wanted(&path) && len <= MAX_FILE {
                    let offset = offset + if archive == HERE { data_start } else { 0 };
                    let entry = Entry {
                        archive,
                        offset,
                        len,
                        preload,
                    };
                    files.insert(path, entry);
                }
            }
        }
    }
}

/// Reads text up to its zero byte and moves past it.
fn word(d: &[u8], at: &mut usize) -> Option<String> {
    let len = d.get(*at..)?.iter().position(|b| *b == 0)?;
    let s = String::from_utf8_lossy(&d[*at..*at + len]).into_owned();
    *at += len + 1;
    Some(s)
}

/// The list's length is not known, so more of the file is read until the list is whole.
/// `head` returns the start of the addon, and whether that was all of it.
fn gma_files_growing(
    head: impl Fn(u64) -> io::Result<(Vec<u8>, bool)>,
) -> io::Result<HashMap<String, Entry>> {
    let mut limit = 256 << 10;
    loop {
        let (data, all) = head(limit)?;
        if !data.starts_with(b"GMAD") {
            return Err(bad("this is not a Garry's Mod addon"));
        }
        if let Some(files) = gma_files(&data) {
            return Ok(files);
        }
        if all || limit > 64 << 20 {
            return Err(bad("this addon is damaged"));
        }
        limit *= 8;
    }
}

/// Where the name, description and author of an addon start.
fn gma_names(d: &[u8]) -> Option<usize> {
    let mut at = 5 + 16;
    if bytes::u8(d, 4)? > 1 {
        while !word(d, &mut at)?.is_empty() {}
    }
    Some(at)
}

fn gma_files(d: &[u8]) -> Option<HashMap<String, Entry>> {
    let mut at = gma_names(d)?;
    for _name_description_author in 0..3 {
        word(d, &mut at)?;
    }
    at += 4;
    let mut list = Vec::new();
    let mut offset = 0u64;
    loop {
        let number = bytes::u32(d, at)?;
        at += 4;
        if number == 0 {
            break;
        }
        let path = word(d, &mut at)?.to_lowercase();
        let len = u64::from(bytes::u32(d, at)?) | u64::from(bytes::u32(d, at + 4)?) << 32;
        at += 12;
        if wanted(&path) && len <= MAX_FILE.into() {
            list.push((path, offset, len as u32));
        }
        offset = offset.checked_add(len)?;
    }
    let start = at as u64;
    let entry = |(path, offset, len)| {
        let entry = Entry {
            archive: HERE,
            offset: start + offset,
            len,
            preload: Vec::new(),
        };
        (path, entry)
    };
    Some(list.into_iter().map(entry).collect())
}
