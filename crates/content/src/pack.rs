//! Game archives: Valve's VPK, Garry's Mod's GMA (Workshop addons), and the zip inside a compiled map.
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
    /// Set for files in a zip.
    zipped: Option<Zipped>,
}

struct Zipped {
    squeezed: bool,
    whole: u32,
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

/// Most scripts and so on are left out to save memory.
fn wanted(path: &str) -> bool {
    ["materials/", "models/", "sound/"]
        .iter()
        .any(|f| path.starts_with(f))
        || crate::named::wanted(path)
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
        Ok(Pack {
            path: path.into(),
            unpack_to: None,
            files: growing(plain_head(path), gma_files)?,
        })
    }

    /// An old Workshop addon (`_legacy.bin`): a GMA squeezed with LZMA.
    pub fn squeezed_gma(path: &Path, cache: &Path) -> io::Result<Pack> {
        Ok(Pack {
            path: path.into(),
            unpack_to: Some(cache.into()),
            files: growing(squeezed_head(path), gma_files)?,
        })
    }

    /// A zip in part of a file, such as the one compiled maps carry their own textures in.
    pub fn zip(path: &Path, start: u64, len: u64) -> io::Result<Pack> {
        Ok(Pack {
            path: path.into(),
            unpack_to: None,
            files: zip_files(&mut File::open(path)?, start, len)?,
        })
    }

    /// Workshop addons are in a folder named after their number.
    pub fn folder_name(&self) -> String {
        let folder = self.path.parent().and_then(Path::file_name);
        folder.unwrap_or_default().to_string_lossy().into()
    }

    pub fn size(&self, path: &str) -> Option<u64> {
        let e = self.files.get(path)?;
        let len = e.zipped.as_ref().map_or(e.len, |z| z.whole);
        Some(e.preload.len() as u64 + u64::from(len))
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
        if let Some(z) = &e.zipped {
            return unzip(&source, e, z);
        }
        let mut data = e.preload.clone();
        if e.len > 0 {
            let mut f = File::open(source).ok()?;
            f.seek(SeekFrom::Start(e.offset)).ok()?;
            f.take(e.len.into()).read_to_end(&mut data).ok()?;
        }
        (data.len() == e.preload.len() + e.len as usize).then_some(data)
    }
}

const DAMAGED: &str = "the files inside this map are damaged";
/// How maps squeeze files. Most don't.
const LZMA: u16 = 14;

fn zip_files(f: &mut File, start: u64, len: u64) -> io::Result<HashMap<String, Entry>> {
    let mut part = |from: u64, len: u64| {
        let mut data = Vec::new();
        f.seek(SeekFrom::Start(start + from))?;
        f.take(len).read_to_end(&mut data)?;
        Ok::<_, io::Error>(data)
    };
    // The end of a zip says where its list is. Only a short remark can come after it.
    let tail_len = len.min(22 + 0xffff);
    let tail = part(len - tail_len, tail_len)?;
    let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06");
    let end = end.ok_or_else(|| bad(DAMAGED))?;
    let word = |at| bytes::u32(&tail, end + at).map(u64::from);
    let (Some(size), Some(from)) = (word(12), word(16)) else {
        return Err(bad(DAMAGED));
    };
    if from + size > len {
        return Err(bad(DAMAGED));
    }
    zip_list(&part(from, size)?, start, len).ok_or_else(|| bad(DAMAGED))
}

fn zip_list(d: &[u8], start: u64, all: u64) -> Option<HashMap<String, Entry>> {
    let mut files = HashMap::new();
    let mut at = 0;
    while at < d.len() {
        if d.get(at..at + 4)? != b"PK\x01\x02" {
            return None;
        }
        let way = bytes::u16(d, at + 10)?;
        let (len, whole) = (bytes::u32(d, at + 20)?, bytes::u32(d, at + 24)?);
        let name_len = bytes::u16(d, at + 28)? as usize;
        let more = bytes::u16(d, at + 30)? as usize + bytes::u16(d, at + 32)? as usize;
        let offset = u64::from(bytes::u32(d, at + 42)?);
        let name = String::from_utf8_lossy(d.get(at + 46..at + 46 + name_len)?);
        at += 46 + name_len + more;
        let Some(path) = crate::tidy(&name) else {
            continue;
        };
        // The compiler makes a copy of each shiny material for this one map. Those are no use.
        let own = path.starts_with("materials/maps/");
        let fits = len <= MAX_FILE && whole <= MAX_FILE && offset + u64::from(len) <= all;
        if wanted(&path) && !own && fits && (way == 0 || way == LZMA) {
            let entry = Entry {
                archive: HERE,
                offset: start + offset,
                len,
                preload: Vec::new(),
                zipped: Some(Zipped {
                    squeezed: way == LZMA,
                    whole,
                }),
            };
            files.insert(path, entry);
        }
    }
    Some(files)
}

fn unzip(source: &Path, e: &Entry, z: &Zipped) -> Option<Vec<u8>> {
    let mut f = File::open(source).ok()?;
    f.seek(SeekFrom::Start(e.offset)).ok()?;
    let mut head = [0; 30];
    f.read_exact(&mut head).ok()?;
    if !head.starts_with(b"PK\x03\x04") {
        return None;
    }
    let skip = i64::from(bytes::u16(&head, 26)?) + i64::from(bytes::u16(&head, 28)?);
    f.seek(SeekFrom::Current(skip)).ok()?;
    let mut data = Vec::new();
    f.take(e.len.into()).read_to_end(&mut data).ok()?;
    if z.squeezed {
        // The size is in the list of the zip. LZMA wants it after its five settings.
        let mut all = data.get(4..9)?.to_vec();
        all.extend(u64::from(z.whole).to_le_bytes());
        all.extend(data.get(9..)?);
        // A damaged file may not grow past the size it promised.
        let options = Options {
            memlimit: Some(MAX_FILE as usize),
            ..Default::default()
        };
        let mut out = Vec::new();
        lzma_rs::lzma_decompress_with_options(&mut &all[..], &mut out, &options).ok()?;
        data = out;
    }
    (data.len() == z.whole as usize).then_some(data)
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
                        zipped: None,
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

fn plain_head(path: &Path) -> impl Fn(u64) -> io::Result<(Vec<u8>, bool)> + '_ {
    move |limit| {
        let mut data = Vec::new();
        File::open(path)?.take(limit).read_to_end(&mut data)?;
        let all = (data.len() as u64) < limit;
        Ok((data, all))
    }
}

/// Unpacks only the start of the file. The list is nearly always in it.
fn squeezed_head(path: &Path) -> impl Fn(u64) -> io::Result<(Vec<u8>, bool)> + '_ {
    move |limit| {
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
    }
}

/// A compiled map, in a file of its own or inside an addon.
#[derive(Debug, Clone, PartialEq)]
pub struct Inside {
    /// Without its folder and ending.
    pub name: String,
    pub file: PathBuf,
    pub start: u64,
    pub len: u64,
}

fn is_old(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
}

/// What the maps in an addon are called. Nothing is unpacked for this.
pub fn map_names(addon: &Path) -> io::Result<Vec<String>> {
    let list = if is_old(addon) {
        growing(squeezed_head(addon), gma_list)?
    } else {
        growing(plain_head(addon), gma_list)?
    };
    let names = list.iter().filter_map(|(path, ..)| map_name(path));
    Ok(names.map(String::from).collect())
}

fn map_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix("maps/")?.strip_suffix(".bsp")?;
    (!name.is_empty() && !name.contains(['/', '\\', ':'])).then_some(name)
}

/// The maps in an addon. An old addon is unpacked into `cache` first.
pub fn maps(addon: &Path, cache: &Path) -> io::Result<Vec<Inside>> {
    if map_names(addon)?.is_empty() {
        return Ok(Vec::new());
    }
    let file = if is_old(addon) {
        unpack(addon, cache)?
    } else {
        addon.into()
    };
    let list = growing(plain_head(&file), gma_list)?;
    let maps = list.iter().filter_map(|(path, start, len)| {
        Some(Inside {
            name: map_name(path)?.into(),
            file: file.clone(),
            start: *start,
            len: *len,
        })
    });
    Ok(maps.collect())
}

/// Writes a smaller addon with only the files of `addon` that Brushwork can use, so without its
/// maps. `to` gets it in parts. Nothing is written when there are none, and then it says `false`.
pub fn without_maps(addon: &Path, mut to: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<bool> {
    let mut list = growing(plain_head(addon), gma_list)?;
    // The sizes of an addon have room for more than can be read back.
    list.retain(|(path, _, len)| wanted(path) && *len <= MAX_FILE.into());
    if list.is_empty() {
        return Ok(false);
    }
    // Version, numbers of the maker and the time, then an empty list, name, text and maker.
    let mut head = b"GMAD\x03".to_vec();
    head.extend([0; 16 + 4]);
    head.extend(1u32.to_le_bytes());
    for (i, (path, _, len)) in list.iter().enumerate() {
        head.extend((i as u32 + 1).to_le_bytes());
        head.extend(path.as_bytes());
        head.push(0);
        head.extend(len.to_le_bytes());
        head.extend([0; 4]);
    }
    head.extend([0; 4]);
    to(&head)?;
    let mut f = File::open(addon)?;
    let mut part = vec![0; 1 << 20];
    for (_, start, len) in list {
        f.seek(SeekFrom::Start(start))?;
        let mut left = len;
        while left > 0 {
            let n = left.min(part.len() as u64) as usize;
            f.read_exact(&mut part[..n])?;
            to(&part[..n])?;
            left -= n as u64;
        }
    }
    Ok(true)
}

/// The list's length is not known, so more of the file is read until the list is whole.
/// `head` returns the start of the addon, and whether that was all of it.
fn growing<T>(
    head: impl Fn(u64) -> io::Result<(Vec<u8>, bool)>,
    read: impl Fn(&[u8]) -> Option<T>,
) -> io::Result<T> {
    let mut limit = 256 << 10;
    loop {
        let (data, all) = head(limit)?;
        if !data.starts_with(b"GMAD") {
            return Err(bad("this is not a Garry's Mod addon"));
        }
        if let Some(files) = read(&data) {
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

/// Every file in an addon: its name, where it starts and how long it is.
fn gma_list(d: &[u8]) -> Option<Vec<(String, u64, u64)>> {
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
        list.push((path, offset, len));
        offset = offset.checked_add(len)?;
    }
    list.iter_mut().for_each(|f| f.1 += at as u64);
    Some(list)
}

fn gma_files(d: &[u8]) -> Option<HashMap<String, Entry>> {
    let entry = |(path, offset, len): (String, u64, u64)| {
        let entry = Entry {
            archive: HERE,
            offset,
            len: len as u32,
            preload: Vec::new(),
            zipped: None,
        };
        (path, entry)
    };
    let mut list = gma_list(d)?;
    list.retain(|(path, _, len)| wanted(path) && *len <= MAX_FILE.into());
    Some(list.into_iter().map(entry).collect())
}
