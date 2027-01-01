//! Things a map asks for by a name that is written inside a file: particles and soundscapes. The
//! game only knows the ones in its own list, and those in two small files that carry the name of
//! the map. So a map that gets another name needs new ones.

use crate::{bytes, tidy, Content, Layer, Origin, Place};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Particles,
    Soundscapes,
}
use Kind::{Particles, Soundscapes};

/// The files that have each name, in lower case.
type Index = HashMap<String, Vec<String>>;
/// What is needed, and the things in the map that need it.
pub type Needs = BTreeMap<String, BTreeSet<u32>>;

/// What a map needs for its particles and soundscapes.
#[derive(Debug, Default)]
pub struct Named {
    /// Files that have to be made and go inside the finished map.
    pub scripts: Vec<(String, Vec<u8>)>,
    pub particles: Needs,
    /// Without `materials/` and the ending.
    pub materials: Needs,
    /// As they are written, so there can be marks in front.
    pub sounds: Needs,
    /// Names that are in no file.
    pub missing: Needs,
}

/// The game looks for the soundscapes of a map here.
pub fn soundscapes(map: &str) -> String {
    format!("scripts/soundscapes_{map}.txt")
}

/// And for the list of its particle files here.
fn particles(map: &str) -> String {
    format!("maps/{map}_particles.txt")
}

/// Whether an archive has to list this file.
pub(crate) fn wanted(path: &str) -> bool {
    [Particles, Soundscapes].iter().any(|k| k.has(path))
}

impl Kind {
    fn folder(self) -> &'static str {
        match self {
            Particles => "particles",
            Soundscapes => "scripts",
        }
    }

    /// The list of what the game always loads.
    fn list(self) -> &'static str {
        match self {
            Particles => "particles/particles_manifest.txt",
            Soundscapes => "scripts/soundscapes_manifest.txt",
        }
    }

    fn has(self, path: &str) -> bool {
        let Some(rest) = path.strip_prefix(self.folder()) else {
            return false;
        };
        match self {
            _ if path == self.list() => true,
            Particles => rest.starts_with('/') && rest.ends_with(".pcf"),
            Soundscapes => rest.starts_with("/soundscapes") && rest.ends_with(".txt"),
        }
    }

    fn names(self, data: &[u8]) -> Vec<String> {
        match self {
            Particles => effects(data).unwrap_or_default(),
            Soundscapes => Scapes::read(data).names,
        }
    }

    fn index(self, layer: &Layer) -> Index {
        let mut out = Index::new();
        // Looking inside would mean unpacking the whole addon.
        if matches!(&layer.place, Place::Pack(p) if p.is_squeezed()) {
            return out;
        }
        for file in layer.names(self.folder()) {
            let path = format!("{}/{file}", self.folder());
            if !self.has(&path) || path == self.list() {
                continue;
            }
            for name in self.names(&layer.read(&path).unwrap_or_default()) {
                let files = out.entry(name.to_lowercase()).or_default();
                if !files.contains(&path) {
                    files.push(path.clone());
                }
            }
        }
        out
    }
}

/// What the archives have. They don't change, so they are looked through once.
#[derive(Default)]
pub(crate) struct Known([std::sync::OnceLock<Index>; 2]);

/// The words of one of the game's text files, without remarks. Brackets are words too.
fn words(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    let mut out = Vec::new();
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    while let Some(c) = rest.chars().next() {
        let (word, next) = if let Some(r) = rest.strip_prefix("//") {
            (None, r.find('\n').map_or("", |n| &r[n..]))
        } else if let Some(r) = rest.strip_prefix('"') {
            let (word, next) = r.split_once('"').unwrap_or((r, ""));
            (Some(word), next)
        } else if c == '{' || c == '}' {
            let (word, next) = rest.split_at(1);
            (Some(word), next)
        } else {
            let end = rest.find(|c: char| c.is_whitespace() || "{}\"".contains(c));
            let (word, next) = rest.split_at(end.unwrap_or(rest.len()));
            (Some(word), next)
        };
        out.extend(word.map(String::from));
        rest = next.trim_start();
    }
    out
}

#[derive(Default)]
struct Scapes {
    names: Vec<String>,
    /// Soundscapes that these play as a part of them.
    others: Vec<String>,
    sounds: Vec<String>,
}

impl Scapes {
    fn read(data: &[u8]) -> Scapes {
        let mut out = Scapes::default();
        let words = words(data);
        let mut open: Vec<String> = Vec::new();
        for (i, word) in words.iter().enumerate() {
            let low = word.to_lowercase().replace('\\', "/");
            let before = i.checked_sub(1).map_or("", |b| words[b].as_str());
            if word == "{" {
                if open.is_empty() && !before.is_empty() {
                    out.names.push(before.into());
                }
                open.push(before.to_lowercase());
            } else if word == "}" {
                open.pop();
            } else if [".wav", ".mp3", ".ogg"].iter().any(|e| low.ends_with(e)) {
                out.sounds.push(low);
            } else if open.last().is_some_and(|o| o == "playsoundscape")
                && before.eq_ignore_ascii_case("name")
            {
                out.others.push(low);
            }
        }
        out
    }
}

/// The files in one of the game's lists. A `!` in front asks to load one early.
fn listed(data: &[u8]) -> Vec<String> {
    let words = words(data);
    let files = words
        .windows(2)
        .filter(|w| w[0].eq_ignore_ascii_case("file"));
    files
        .filter_map(|w| tidy(w[1].trim_start_matches('!')))
        .collect()
}

/// The names of the effects in a particle file.
fn effects(d: &[u8]) -> Option<Vec<String>> {
    let head = bytes::text(d, 0)?;
    let version: u32 = head
        .split_once("encoding binary ")?
        .1
        .split(' ')
        .next()?
        .parse()
        .ok()?;
    let mut at = head.len() + 1;
    let short = |at: &mut usize| {
        *at += 2;
        bytes::u16(d, *at - 2).map(usize::from)
    };
    let long = |at: &mut usize| {
        *at += 4;
        bytes::size(d, *at - 4)
    };
    // The length in bytes, because odd letters are replaced in the text.
    let text = |at: &mut usize| {
        let rest = d.get(*at..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        *at += end + 1;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    };
    let count = match version {
        2 | 3 => short(&mut at)?,
        4 | 5 => long(&mut at)?,
        _ => return None,
    };
    let mut all = Vec::new();
    for _ in 0..count {
        all.push(text(&mut at)?);
    }
    let mut out = Vec::new();
    for _ in 0..long(&mut at)? {
        let number = |at: &mut usize| if version == 5 { long(at) } else { short(at) };
        let kind = all.get(number(&mut at)?)?;
        let name = if version < 4 {
            text(&mut at)?
        } else {
            all.get(number(&mut at)?)?.clone()
        };
        // Then a number of 16 bytes that tells it apart.
        at += 16;
        if kind == "DmeParticleSystemDefinition" {
            out.push(name);
        }
    }
    Some(out)
}

/// The materials in a particle file, without `materials/` and the ending.
fn pictures(d: &[u8]) -> BTreeSet<String> {
    let texts = d.split(|b| *b < b' ');
    let names = texts.filter_map(|t| {
        let t = std::str::from_utf8(t).ok()?.to_lowercase();
        let t = tidy(t.strip_suffix(".vmt")?)?;
        Some(t.strip_prefix("materials/").unwrap_or(&t).to_string())
    });
    names.collect()
}

/// Whether the map called `map` was made from the finished map `from`. A number or another word
/// may have been put behind its name.
fn related(map: &str, from: &str) -> bool {
    let from = from
        .to_lowercase()
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_");
    // A map's name is cut off here.
    let from = from.get(..48).unwrap_or(&from);
    !from.is_empty() && map.starts_with(from)
}

impl Content {
    /// The file to get a name from, and whether the game loads that one by itself.
    fn source(
        &self,
        kind: Kind,
        name: &str,
        map: &str,
        own: &[String],
        always: &[String],
    ) -> Option<(String, bool)> {
        let name = name.to_lowercase();
        let mut best: Option<((u8, usize), &Layer, String)> = None;
        for layer in &self.layers {
            let fresh;
            let index = match &layer.place {
                // Somebody can put files in a folder at any moment.
                Place::Folder(_) => {
                    fresh = kind.index(layer);
                    &fresh
                }
                Place::Pack(_) => layer.known.0[kind as usize].get_or_init(|| kind.index(layer)),
            };
            for path in index.get(&name).into_iter().flatten() {
                let rank = match &layer.origin {
                    _ if own.contains(path) => (0, 0),
                    // The one with the longest name fits best.
                    Origin::Map(n) if related(map, n) => (1, usize::MAX - n.len()),
                    _ if always.contains(path) => (2, 0),
                    Origin::Own | Origin::Model | Origin::Folder(_) | Origin::Map(_) => (3, 0),
                    Origin::Game => (4, 0),
                    Origin::Workshop(_) => (5, 0),
                    Origin::Download => (6, 0),
                    // The text of a soundscape goes into the map, and that may not be given away.
                    Origin::Mounted(_) if kind == Soundscapes => continue,
                    Origin::Mounted(_) => (7, 0),
                };
                // Another file with the same name can be in the way.
                let first = self
                    .holder(path)
                    .is_some_and(|h| std::ptr::eq(h, Arc::as_ptr(layer)));
                if first && best.as_ref().is_none_or(|b| rank < b.0) {
                    best = Some((rank, layer, path.clone()));
                }
            }
        }
        let ((rank, _), _, path) = best?;
        Some((path, rank == 2))
    }

    /// Finds the particles and soundscapes of a map. `map` is what the finished map is called.
    /// `settings` are those of the things in it, with the number of the thing.
    pub fn named<'a>(
        &self,
        map: &str,
        settings: impl IntoIterator<Item = (&'a str, &'a str, u32)>,
    ) -> Named {
        let mut asked = [Needs::new(), Needs::new()];
        for (key, value, thing) in settings {
            let kind = match key.to_lowercase().as_str() {
                "effect_name" => Particles,
                "soundscape" => Soundscapes,
                _ => continue,
            };
            let value = value.trim().to_lowercase();
            if !value.is_empty() {
                asked[kind as usize].entry(value).or_default().insert(thing);
            }
        }
        let mut out = Named::default();
        let [effects, scapes] = asked;
        self.find_particles(map, effects, &mut out);
        self.find_soundscapes(map, scapes, &mut out);
        out
    }

    fn always(&self, kind: Kind) -> Vec<String> {
        listed(&self.read(kind.list()).unwrap_or_default())
    }

    fn find_particles(&self, map: &str, asked: Needs, out: &mut Named) {
        let always = self.always(Particles);
        let path = particles(map);
        let mut files = listed(&self.read(&path).unwrap_or_default());
        files.retain(|f| self.has(f));
        for f in files.iter().filter(|f| !always.contains(f)) {
            out.particles.entry(f.clone()).or_default();
        }
        let own = files.clone();
        for (name, things) in asked {
            match self.source(Particles, &name, map, &own, &always) {
                Some((_, true)) => {}
                Some((file, false)) => {
                    if !files.contains(&file) {
                        files.push(file.clone());
                    }
                    out.particles.entry(file).or_default().extend(things);
                }
                None => out.missing.entry(name).or_default().extend(things),
            }
        }
        if files.is_empty() {
            return;
        }
        for (file, things) in &out.particles {
            for m in pictures(&self.read(file).unwrap_or_default()) {
                // A file can have effects the map doesn't use, so a lost one says little.
                if self.has(&format!("materials/{m}.vmt")) {
                    out.materials.entry(m).or_default().extend(things);
                }
            }
        }
        let lines: String = files
            .iter()
            .map(|f| format!("\t\"file\"\t\"{f}\"\r\n"))
            .collect();
        let text = format!("particles_manifest\r\n{{\r\n{lines}}}\r\n");
        out.scripts.push((path, text.into_bytes()));
    }

    fn find_soundscapes(&self, map: &str, asked: Needs, out: &mut Named) {
        let always = self.always(Soundscapes);
        let path = soundscapes(map);
        // One that came inside another map only counts when it is used.
        let mine = !matches!(self.origin(&path), None | Some(Origin::Map(_)));
        let own = Vec::from_iter(mine.then(|| path.clone()));
        let mut files: Vec<(String, BTreeSet<u32>)> = Vec::new();
        let mut text = Vec::new();
        let mut next: Vec<(String, BTreeSet<u32>)> = asked.into_iter().collect();
        let mut done = BTreeSet::new();
        let mut take = |file: String, things: BTreeSet<u32>, next: &mut Vec<_>| {
            if let Some(f) = files.iter_mut().find(|f| f.0 == file) {
                f.1.extend(things);
                return;
            }
            let data = self.read(&file).unwrap_or_default();
            let inside = Scapes::read(&data);
            next.extend(inside.others.into_iter().map(|o| (o, things.clone())));
            if !text.is_empty() {
                text.extend(b"\r\n");
            }
            text.extend(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data));
            files.push((file, things));
        };
        for file in own.clone() {
            take(file, BTreeSet::new(), &mut next);
        }
        while let Some((name, things)) = next.pop() {
            if !done.insert((name.clone(), things.clone())) {
                continue;
            }
            match self.source(Soundscapes, &name, map, &own, &always) {
                Some((_, true)) => {}
                Some((file, false)) => take(file, things, &mut next),
                None => out.missing.entry(name).or_default().extend(things),
            }
        }
        for (file, things) in files {
            for s in Scapes::read(&self.read(&file).unwrap_or_default()).sounds {
                out.sounds.entry(s).or_default().extend(&things);
            }
        }
        if !text.is_empty() {
            out.scripts.push((path, text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A particle file as the game's own are, or as newer games write them.
    fn pcf(version: u32, names: &[&str]) -> Vec<u8> {
        let mut d = format!("<!-- dmx encoding binary {version} format pcf 1 -->\n\0").into_bytes();
        let mut all = vec!["DmElement", "DmeParticleSystemDefinition"];
        if version > 3 {
            all.extend(names);
            d.extend((all.len() as u32).to_le_bytes());
        } else {
            d.extend((all.len() as u16).to_le_bytes());
        }
        for t in &all {
            d.extend(t.as_bytes());
            d.push(0);
        }
        d.extend((names.len() as u32 + 1).to_le_bytes());
        let number = |d: &mut Vec<u8>, n: usize| match version {
            5 => d.extend((n as u32).to_le_bytes()),
            _ => d.extend((n as u16).to_le_bytes()),
        };
        for (i, name) in ["DmElement"].iter().chain(names).enumerate() {
            number(&mut d, i.min(1));
            if version > 3 {
                number(&mut d, if i == 0 { 0 } else { i + 1 });
            } else {
                d.extend(name.as_bytes());
                d.push(0);
            }
            d.extend([7; 16]);
        }
        d.extend(b"\x01\0\0\0\x05effects\\Spark.vmt\0");
        d
    }

    fn world(name: &str, files: &[(&str, &[u8])]) -> (std::path::PathBuf, Content) {
        let f = std::env::temp_dir().join(format!("brushwork-named-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&f);
        for (path, data) in files {
            let to = f.join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, data).unwrap();
        }
        let mut c = Content::default();
        c.folder(f.join("own"), Origin::Own);
        c.folder(f.join("game"), Origin::Game);
        for map in ["gm_house", "gm_other"] {
            c.folder(f.join(map), Origin::Map(map.into()));
        }
        c.folder(f.join("tf"), Origin::Mounted("tf".into()));
        (f, c)
    }

    fn text(n: &Named, path: &str) -> String {
        let found = n.scripts.iter().find(|s| s.0 == path);
        String::from_utf8(found.unwrap_or_else(|| panic!("{path}")).1.clone()).unwrap()
    }

    #[test]
    fn particle_files_are_read() {
        for version in [2, 3, 4, 5] {
            let d = pcf(version, &["Smoke", "fire_big"]);
            assert_eq!(effects(&d).unwrap(), ["Smoke", "fire_big"], "{version}");
            assert_eq!(Vec::from_iter(pictures(&d)), ["effects/spark"]);
            // Damage never makes it stop.
            for end in 0..d.len() {
                effects(&d[..end]);
            }
        }
    }

    #[test]
    fn particles_get_a_list_with_the_name_of_the_map() {
        let (f, c) = world(
            "particles",
            &[
                (
                    "game/particles/particles_manifest.txt",
                    b"x { \"file\" \"!particles/fire.pcf\" }",
                ),
                ("game/particles/fire.pcf", &pcf(2, &["fire"])),
                ("game/particles/extra.pcf", &pcf(2, &["steam"])),
                ("gm_other/particles/b.pcf", &pcf(2, &["fire", "smoke"])),
                ("gm_house/particles/a.pcf", &pcf(5, &["Smoke"])),
                ("gm_house/materials/effects/spark.vmt", b""),
            ],
        );
        let all = [("effect_name", "SMOKE", 4), ("effect_name", "fire", 5)];
        let n = c.named("gm_house_2", all);
        assert_eq!(Vec::from_iter(n.particles.keys()), ["particles/a.pcf"]);
        assert_eq!(n.materials["effects/spark"], BTreeSet::from([4]));
        let list = text(&n, "maps/gm_house_2_particles.txt");
        assert_eq!(listed(list.as_bytes()), ["particles/a.pcf"]);
        // Nothing to add for what the game always loads.
        assert!(c.named("gm_x", [all[1]]).scripts.is_empty());
        // The game has it, but has to be told.
        let n = c.named(
            "gm_x",
            [("effect_name", "steam", 1), ("effect_name", "no", 2)],
        );
        assert_eq!(Vec::from_iter(n.particles.keys()), ["particles/extra.pcf"]);
        assert_eq!(n.missing["no"], BTreeSet::from([2]));
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn soundscapes_follow_the_map_to_its_new_name() {
        let (f, c) = world(
            "soundscapes",
            &[
                ("game/scripts/soundscapes_manifest.txt", b"x { file scripts/soundscapes_hl.txt }"),
                ("game/scripts/soundscapes_hl.txt", b"hl.wind { }"),
                (
                    "gm_house/scripts/soundscapes_gm_house.txt",
                    b"// \"no.wav\"\n\"House.In\"\n{\n \"playlooping\" { \"wave\" \"*Amb\\Hum.wav\" }\n playsoundscape { name other.rain } }",
                ),
                ("gm_other/scripts/soundscapes_gm_other.txt", b"other.rain { playrandom { rndwave { wave rain.mp3 } } }"),
                ("tf/scripts/soundscapes_tf.txt", b"tf.well { }"),
            ],
        );
        let n = c.named(
            "new",
            [("soundscape", "house.in", 3), ("soundscape", "hl.wind", 4)],
        );
        assert_eq!(
            Vec::from_iter(n.sounds.keys()),
            ["*amb/hum.wav", "rain.mp3"]
        );
        assert_eq!(n.sounds["rain.mp3"], BTreeSet::from([3]));
        let made = text(&n, "scripts/soundscapes_new.txt");
        assert_eq!(
            Scapes::read(made.as_bytes()).names,
            ["House.In", "other.rain"]
        );
        assert!(n.missing.is_empty());
        // Nothing is added to a map that only uses the game's own.
        assert!(c
            .named("gm_house", [("soundscape", "hl.wind", 4)])
            .scripts
            .is_empty());
        // The text of another game stays out.
        let n = c.named("new", [("soundscape", "tf.well", 1)]);
        assert!(n.scripts.is_empty() && n.missing.contains_key("tf.well"));
        fs::remove_dir_all(f).unwrap();
    }
}
