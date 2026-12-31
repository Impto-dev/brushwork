//! What a map uses, and whose it is.

use content::{model, vmt::Material, Content, Origin};
use scene::Scene;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use vmf::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Whose {
    /// Yours, or at least loose in your game folder.
    Own,
    /// From the `addons` folder. It is not on the Workshop under a number we know.
    Folder,
    /// Someone's Workshop addon, which players can add themselves.
    Workshop,
    /// From a server you joined.
    Server,
    /// Another game. Its files may not be given away.
    Game,
}

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub id: String,
    pub whose: Whose,
    pub name: String,
    /// The Workshop number.
    pub number: Option<String>,
    /// Such as "2 models, 1 texture".
    pub what: String,
    pub files: Vec<String>,
    pub size: u64,
    /// The things in the map that need it.
    pub keys: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Missing {
    pub name: String,
    pub keys: Vec<u32>,
}

#[derive(Debug, Default, Serialize)]
pub struct Uses {
    pub groups: Vec<Group>,
    /// Asked for by the map, but nowhere to be found.
    pub missing: Vec<Missing>,
}

/// Settings that hold the name of a material without an ending.
const MATERIALS: [&str; 8] = [
    "material",
    "texture",
    "texturename",
    "ropematerial",
    "detailmaterial",
    "overlaymaterial",
    "spritename",
    "smokematerial",
];
/// Marks in front of a sound that say how to play it.
const MARKS: &str = "*#@><^)(}$!?&~`+%";
const SOUNDS: [&str; 3] = [".wav", ".mp3", ".ogg"];

struct Finder<'a> {
    content: &'a Content,
    files: BTreeMap<String, BTreeSet<u32>>,
    missing: BTreeMap<String, BTreeSet<u32>>,
    /// What each model and material needs, so each is read once.
    seen: HashMap<String, Vec<String>>,
}

impl Finder<'_> {
    fn add(&mut self, what: String, keys: &[u32], needs: impl Fn(&Content) -> Vec<String>) {
        let content = self.content;
        let files = self
            .seen
            .entry(what.clone())
            .or_insert_with(|| needs(content));
        if files.is_empty() {
            self.missing.entry(what).or_default().extend(keys);
        }
        for f in files.iter().filter_map(|f| content::tidy(f)) {
            self.files.entry(f).or_default().extend(keys);
        }
    }

    fn material(&mut self, name: &str, keys: &[u32]) {
        let name = name.to_lowercase().replace('\\', "/");
        let name = name.strip_prefix("materials/").unwrap_or(&name);
        let name = name.strip_suffix(".vmt").unwrap_or(name).to_string();
        self.add(format!("materials/{name}.vmt"), keys, |c| {
            Material::files(c, &name)
        });
    }

    fn file(&mut self, name: String, keys: &[u32]) {
        let path = name.clone();
        self.add(name, keys, |c| {
            c.has(&path).then(|| path.clone()).into_iter().collect()
        });
    }

    fn sound(&mut self, name: &str, keys: &[u32]) {
        let name = name.trim_start_matches(|c| MARKS.contains(c));
        let name = name.strip_prefix("sound/").unwrap_or(name);
        self.file(format!("sound/{name}"), keys);
    }

    /// Looks at a setting of an entity.
    fn setting(&mut self, key: &str, value: &str, keys: &[u32]) {
        let value = value.trim().to_lowercase().replace('\\', "/");
        let ends = |e: &str| value.ends_with(e);
        if ends(".mdl") {
            self.add(value.clone(), keys, |c| model::files(c, &value));
        } else if SOUNDS.iter().any(|e| ends(e)) {
            self.sound(&value, keys);
        } else if let Some(name) = value.strip_suffix(".vmt").or(value.strip_suffix(".spr")) {
            self.material(name, keys);
        } else if ends(".raw") {
            self.file(value, keys);
        } else if MATERIALS.contains(&key.to_lowercase().as_str()) && !value.is_empty() {
            // A few kinds use these names for something else.
            if self.content.has(&format!("materials/{value}.vmt")) {
                self.material(&value, keys);
            }
        }
    }
}

/// `name` is what the finished map is called.
pub fn find(map: &Document, scene: &Scene, content: &Content, name: &str) -> Uses {
    let mut f = Finder {
        content,
        files: BTreeMap::new(),
        missing: BTreeMap::new(),
        seen: HashMap::new(),
    };
    let mut keys: Vec<Vec<u32>> = vec![Vec::new(); scene.materials.len()];
    for i in scene.items.iter().filter(|i| !i.hidden) {
        let top = i.parent.map_or(i.key, |p| scene.items[p].key);
        for m in &i.materials {
            keys[*m].push(top);
        }
        for (k, v) in &i.values {
            f.setting(k, v, &[top]);
        }
        for part in i.outputs.iter().flat_map(|(_, v)| v.split([',', '\u{1b}'])) {
            if SOUNDS.iter().any(|e| part.trim().ends_with(e)) {
                f.sound(&part.trim().to_lowercase(), &[top]);
            }
        }
    }
    for (material, keys) in scene.materials.iter().zip(&keys) {
        if !keys.is_empty() && !material.is_empty() {
            f.material(material, keys);
        }
    }
    for (k, v) in map.blocks("world").flat_map(|w| w.pairs()) {
        if k.eq_ignore_ascii_case("skyname") {
            // A sky can lack its underside, so only whole skies that are nowhere count as missing.
            for side in ["ft", "bk", "lf", "rt", "up", "dn"] {
                let path = format!("skybox/{}{side}", v.trim().to_lowercase());
                if content.has(&format!("materials/{path}.vmt")) {
                    f.material(&path, &[]);
                }
            }
        } else {
            f.setting(&k, &v, &[]);
        }
    }
    let list = soundscapes(name);
    if let Some(data) = content.read(&list) {
        for word in String::from_utf8_lossy(&data).split('"') {
            if SOUNDS.iter().any(|e| word.to_lowercase().ends_with(e)) {
                f.sound(&word.to_lowercase().replace('\\', "/"), &[]);
            }
        }
        f.file(list, &[]);
    }
    let missing = f.missing.iter().map(|(name, keys)| Missing {
        name: name.clone(),
        keys: keys.iter().copied().collect(),
    });
    Uses {
        missing: missing.collect(),
        groups: groups(content, &f.files),
    }
}

/// The game looks for the soundscapes of a map here.
pub fn soundscapes(name: &str) -> String {
    format!("scripts/soundscapes_{name}.txt")
}

/// Name, Workshop number and files.
type Listed<'a> = (String, Option<String>, Vec<&'a String>);

fn groups(content: &Content, files: &BTreeMap<String, BTreeSet<u32>>) -> Vec<Group> {
    let mut all: BTreeMap<(Whose, String), Listed> = BTreeMap::new();
    for file in files.keys() {
        let Some(origin) = content.origin(file) else {
            continue;
        };
        let (whose, id, number) = match origin {
            Origin::Game => continue,
            Origin::Own => {
                let kind = match file.split('/').next() {
                    Some("materials") => "textures",
                    Some("models") => "models",
                    Some("sound") => "sounds",
                    _ => "other files",
                };
                (Whose::Own, kind.to_string(), None)
            }
            Origin::Folder(n) => (Whose::Folder, n.clone(), None),
            Origin::Workshop(n) => (Whose::Workshop, n.clone(), Some(n.clone())),
            Origin::Mounted(n) => (Whose::Game, n.clone(), None),
            Origin::Download => (Whose::Server, "server".to_string(), None),
        };
        let group = all.entry((whose, id.clone())).or_insert_with(|| {
            let name = match whose {
                Whose::Own => format!("Your {id}"),
                Whose::Folder => id.clone(),
                Whose::Workshop => content
                    .addon_title(&id)
                    .unwrap_or_else(|| format!("Workshop addon {id}")),
                Whose::Server => "From a server you joined".into(),
                Whose::Game => game(&id),
            };
            (name, number, Vec::new())
        });
        group.2.push(file);
    }
    let whole = all.into_iter().map(|((whose, id), (name, number, list))| {
        let keys: BTreeSet<u32> = list.iter().flat_map(|f| &files[*f]).copied().collect();
        Group {
            id: format!("{whose:?}:{id}").to_lowercase(),
            whose,
            name,
            number,
            what: count(&list),
            size: list.iter().filter_map(|f| content.size(f)).sum(),
            files: list.into_iter().cloned().collect(),
            keys: keys.into_iter().collect(),
        }
    });
    whole.collect()
}

fn game(folder: &str) -> String {
    match folder {
        "cstrike" => "Counter-Strike: Source".into(),
        "tf" => "Team Fortress 2".into(),
        "ep2" => "Half-Life 2: Episode Two".into(),
        "episodic" => "Half-Life 2: Episode One".into(),
        "hl2" => "Half-Life 2".into(),
        "hl2mp" => "Half-Life 2: Deathmatch".into(),
        "dod" => "Day of Defeat: Source".into(),
        "portal" => "Portal".into(),
        "left4dead2" => "Left 4 Dead 2".into(),
        other => other.into(),
    }
}

fn count(files: &[&String]) -> String {
    let n = |ending: &str| files.iter().filter(|f| f.ends_with(ending)).count();
    let sounds = files.iter().filter(|f| f.starts_with("sound/")).count();
    let named = [
        (n(".mdl"), "model", "models"),
        (n(".vmt"), "texture", "textures"),
        (sounds, "sound", "sounds"),
    ];
    let parts: Vec<String> = named
        .iter()
        .filter(|p| p.0 > 0)
        .map(|(n, one, more)| format!("{n} {}", if *n == 1 { one } else { more }))
        .collect();
    if parts.is_empty() {
        let n = files.len();
        return format!("{n} {}", if n == 1 { "file" } else { "files" });
    }
    parts.join(", ")
}
