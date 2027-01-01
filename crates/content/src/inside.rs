//! Changes the files inside a finished map. They are in a plain zip archive that is one of the
//! parts of the `.bsp` file.

use std::collections::HashSet;

const PART: usize = 8 + 40 * 16;
const HEADER: usize = 8 + 64 * 16;

struct Entry {
    /// The central listing of this file, without its place.
    list: Vec<u8>,
    name: String,
    /// Header and data.
    whole: Vec<u8>,
}

fn u16_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?).into())
}
fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

const BROKEN: &str = "The finished map could not be read.";

/// The files, and where the archive with them starts and how long it is.
fn entries(map: &[u8]) -> Result<(Vec<Entry>, usize, usize), String> {
    if !map.starts_with(b"VBSP") || map.len() < HEADER {
        return Err(BROKEN.into());
    }
    let place = u32_at(map, PART).zip(u32_at(map, PART + 4));
    let (at, len) = place.ok_or(BROKEN)?;
    let zip = map.get(at..at + len).ok_or(BROKEN)?;
    let all = if len == 0 {
        Vec::new()
    } else {
        read(zip).ok_or(BROKEN)?
    };
    Ok((all, at, len))
}

/// The files with a name that `wanted` likes. Squeezed ones are left out.
pub fn take(map: &[u8], wanted: impl Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    let plain = |e: &Entry| u16_at(&e.list, 10) == Some(0) && wanted(&e.name);
    let all = entries(map)?.0.into_iter().filter(plain);
    let data = |w: &[u8]| {
        let head = 30 + u16_at(w, 26)? + u16_at(w, 28)?;
        w.get(head..).map(<[u8]>::to_vec)
    };
    Ok(all
        .filter_map(|e| data(&e.whole).map(|d| (e.name, d)))
        .collect())
}

/// Leaves out the files in `without` and puts in the ones in `with`. Returns the new map.
pub fn change(
    map: &[u8],
    without: &HashSet<String>,
    with: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, String> {
    let (mut entries, at, len) = entries(map)?;
    let new: HashSet<&String> = with.iter().map(|(n, _)| n).collect();
    entries.retain(|e| !without.contains(&e.name) && !new.contains(&e.name));
    entries.extend(with.iter().map(|(name, data)| entry(name, data)));
    let zip = write(&entries);

    let mut out = map.to_vec();
    // Other parts may come after it. Then the old place is wiped and the new one goes at the end.
    let last = (0..64).all(|i| {
        let start = u32_at(map, 8 + i * 16).unwrap_or(0);
        let size = u32_at(map, 12 + i * 16).unwrap_or(0);
        i == 40 || size == 0 || start + size <= at
    });
    let start = if last && at >= HEADER {
        out.truncate(at);
        at
    } else {
        out[at..at + len].fill(0);
        out.resize(out.len().next_multiple_of(4), 0);
        out.len()
    };
    out.extend(&zip);
    let too_big = |_| "The map is too big.".to_string();
    let place = u32::try_from(start).map_err(too_big)?;
    let size = u32::try_from(zip.len()).map_err(too_big)?;
    out[PART..PART + 4].copy_from_slice(&place.to_le_bytes());
    out[PART + 4..PART + 8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

fn read(zip: &[u8]) -> Option<Vec<Entry>> {
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (count, mut at) = (u16_at(zip, end + 10)?, u32_at(zip, end + 16)?);
    let mut out = Vec::new();
    for _ in 0..count {
        if zip.get(at..at + 4)? != b"PK\x01\x02" {
            return None;
        }
        let size = u32_at(zip, at + 20)?;
        let name = u16_at(zip, at + 28)?;
        let more = name + u16_at(zip, at + 30)? + u16_at(zip, at + 32)?;
        let here = u32_at(zip, at + 42)?;
        if zip.get(here..here + 4)? != b"PK\x03\x04" {
            return None;
        }
        let head = 30 + u16_at(zip, here + 26)? + u16_at(zip, here + 28)?;
        let text = String::from_utf8_lossy(zip.get(at + 46..at + 46 + name)?);
        out.push(Entry {
            name: text.to_lowercase().replace('\\', "/"),
            list: zip.get(at..at + 46 + more)?.to_vec(),
            whole: zip.get(here..here + head + size)?.to_vec(),
        });
        at += 46 + more;
    }
    Some(out)
}

/// A new file, not squeezed: the game reads it like that.
fn entry(name: &str, data: &[u8]) -> Entry {
    let size = (data.len() as u32).to_le_bytes();
    let long = (name.len() as u16).to_le_bytes();
    // Version, flags, method, time and date: all plain.
    let mut same = vec![10, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
    same.extend(crc(data).to_le_bytes());
    same.extend(size);
    same.extend(size);
    same.extend(long);
    let mut whole = b"PK\x03\x04".to_vec();
    whole.extend(&same);
    whole.extend([0, 0]);
    whole.extend(name.as_bytes());
    whole.extend(data);
    let mut list = b"PK\x01\x02\x14\x00".to_vec();
    list.extend(&same);
    list.extend([0; 16]);
    list.extend(name.as_bytes());
    Entry {
        list,
        name: name.into(),
        whole,
    }
}

fn write(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut list = Vec::new();
    for e in entries {
        let at = list.len() + 42;
        list.extend(&e.list);
        list[at..at + 4].copy_from_slice(&(out.len() as u32).to_le_bytes());
        out.extend(&e.whole);
    }
    let (start, count) = (out.len() as u32, (entries.len() as u16).to_le_bytes());
    out.extend(&list);
    out.extend(b"PK\x05\x06\x00\x00\x00\x00");
    out.extend(count);
    out.extend(count);
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, b| {
        (0..8).fold(c ^ u32::from(*b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg())
        })
    })
}
