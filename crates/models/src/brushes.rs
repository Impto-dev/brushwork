//! Brushes of the map as a model, to make room in the map.
//!
//! They are written as a file like any other, so the model can be opened in Blender later.

use crate::library::{stamp, Card, Library, With};
use crate::make::{plain, Settings, NOTHING, SOUNDS};
use content::vmt::Material;
use content::{look, Content};
use edit::{Batch, Command, NewEntity};
use scene::brush;
use scene::math::*;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::fs;
use vmf::Document;

/// Each brush keeps its own part to bump into, and a model has room for 96.
const MOST: usize = 90;
/// Larger ones are lit too roughly.
const LONG: f64 = 1024.0;
/// Each takes a few seconds to make.
const MOST_PROPS: usize = 24;

struct Solid {
    key: u32,
    low: Vec3,
    high: Vec3,
}

/// Parts of these brushes that are each small enough for one prop.
pub fn portions(map: &Document, keys: &[u32]) -> Result<Vec<Vec<u32>>, String> {
    let mut all = Vec::new();
    for key in keys {
        let block = map.find(*key).ok_or("That is not in the map any more.")?;
        if !block.name().eq_ignore_ascii_case("solid") {
            return Err("Only brushes can become a prop this way.".into());
        }
        let sides = brush::sides(block);
        if sides
            .iter()
            .any(|(b, _)| b.blocks("dispinfo").next().is_some())
        {
            return Err("Terrain can't become a prop this way.".into());
        }
        let special = |m: &str| m.starts_with("tools/") && m != NOTHING && m != "tools/toolsblack";
        if sides.iter().any(|(_, s)| special(&s.material)) {
            return Err(
                "Some of these are for the game only, such as clips. They must stay brushes."
                    .into(),
            );
        }
        let points = sides.iter().flat_map(|(_, s)| s.corners.iter().copied());
        let (low, high) = crate::mesh::bounds(points).ok_or("One of these brushes is broken.")?;
        all.push(Solid {
            key: *key,
            low,
            high,
        });
    }
    if all.is_empty() {
        return Err("Select brushes first.".into());
    }
    let mut out = Vec::new();
    halve(all, &mut out);
    if out.len() > MOST_PROPS {
        return Err("This is too much at once. Select a part of it.".into());
    }
    Ok(out)
}

fn halve(mut all: Vec<Solid>, out: &mut Vec<Vec<u32>>) {
    // Between the middles: one long brush can't be helped, and must not break up the rest.
    let middle = |s: &Solid, i: usize| (s.low[i] + s.high[i]) / 2.0;
    let apart = |i: usize| {
        let low = all.iter().map(|s| middle(s, i)).fold(f64::MAX, f64::min);
        let high = all.iter().map(|s| middle(s, i)).fold(f64::MIN, f64::max);
        high - low
    };
    let long = (0..3).max_by(|a, b| apart(*a).total_cmp(&apart(*b)));
    let long = long.unwrap_or(0);
    if all.len() < 2 || (all.len() <= MOST && apart(long) <= LONG) {
        return out.push(all.iter().map(|s| s.key).collect());
    }
    all.sort_by(|a, b| middle(a, long).total_cmp(&middle(b, long)));
    let rest = all.split_off(all.len() / 2);
    halve(all, out);
    halve(rest, out);
}

/// A model file with these brushes, in map units where they are in the map, and how to make it.
pub fn write(
    map: &Document,
    keys: &[u32],
    content: &Content,
) -> Result<(String, Settings), String> {
    let mut text = String::from("# Made by Brushwork from brushes of a map\n");
    let mut sizes: HashMap<String, [f64; 2]> = HashMap::new();
    let mut wide: BTreeMap<String, f64> = BTreeMap::new();
    let (mut points, mut spots) = (0, 0);
    for (n, key) in keys.iter().enumerate() {
        let block = map.find(*key).ok_or("That is not in the map any more.")?;
        let _ = writeln!(text, "o Brush {}", n + 1);
        for (_, side) in brush::sides(block) {
            if side.corners.len() < 3 {
                continue;
            }
            let material = &side.material;
            let size = *sizes.entry(material.clone()).or_insert_with(|| {
                let found = look::picture(content, material, 4096);
                found.map_or([512.0; 2], |p| [p.width as f64, p.height as f64])
            });
            let _ = writeln!(text, "usemtl {material}");
            for p in &side.corners {
                // This kind of file has Y up.
                let _ = writeln!(text, "v {:.4} {:.4} {:.4}", p[0], p[2], -p[1]);
                let uv = side.uv(*p);
                let _ = writeln!(
                    text,
                    "vt {:.6} {:.6}",
                    uv[0] / size[0],
                    1.0 - uv[1] / size[1]
                );
            }
            text += "f";
            for i in 1..=side.corners.len() {
                let _ = write!(text, " {}/{}", points + i, spots + i);
            }
            text += "\n";
            points += side.corners.len();
            spots += side.corners.len();
            *wide.entry(material.clone()).or_default() += side.corners.len() as f64;
        }
    }
    let most = wide
        .iter()
        .filter(|(m, _)| *m != NOTHING)
        .max_by(|a, b| a.1.total_cmp(b.1));
    let sound = most
        .and_then(|(m, _)| {
            Material::load(content, m)?
                .get("$surfaceprop")
                .map(str::to_lowercase)
        })
        .filter(|s| SOUNDS.contains(&s.as_str()));
    let settings = Settings {
        unit: 1.0,
        sound: sound.unwrap_or("default".into()),
        swaps: wide.keys().map(|m| (m.clone(), m.clone())).collect(),
        ..Settings::default()
    };
    Ok((text, settings))
}

/// The map with props where the brushes were.
pub struct Swapped {
    pub map: edit::Applied,
    pub cards: Vec<Card>,
}

impl Swapped {
    /// Takes the models out of the library again.
    pub fn forget(&self, library: &Library) {
        undo(library, &self.cards);
    }
}

fn undo(library: &Library, cards: &[Card]) {
    for c in cards {
        library.remove(&c.name);
        let _ = fs::remove_file(&c.file);
    }
}

/// Makes the models and swaps them for the brushes. After an error nothing is left behind.
pub fn props(
    map: &Document,
    keys: &[u32],
    name: &str,
    library: &Library,
    with: &With,
) -> Result<Swapped, String> {
    let mut cards = Vec::new();
    let done = portions(map, keys)
        .and_then(|all| {
            for keys in all {
                cards.push(one(map, &keys, name, library, with)?);
            }
            Ok(())
        })
        .and_then(|()| swap(map, keys, &cards, &library.home()?));
    match done {
        Ok(map) => Ok(Swapped { map, cards }),
        Err(e) => {
            undo(library, &cards);
            Err(e)
        }
    }
}

fn one(
    map: &Document,
    keys: &[u32],
    name: &str,
    library: &Library,
    with: &With,
) -> Result<Card, String> {
    let (text, settings) = write(map, keys, with.content)?;
    let folder = library.folder.join("from maps");
    let name = plain(name);
    // Another brush with the same texture is another model.
    let file = (1..)
        .map(|n| folder.join(format!("{name}_{n}.obj")))
        .find(|f| !f.exists())
        .ok_or("No name is left.")?;
    let keep = |e: std::io::Error| format!("The model could not be kept. {e}");
    fs::create_dir_all(&folder)
        .and_then(|()| fs::write(&file, text))
        .map_err(keep)?;
    let made = crate::read(&file, with.work, with.stop).and_then(|shape| {
        let was = stamp(&file).unwrap_or_default();
        library.bring(&file, was, &shape, &settings, with)
    });
    made.inspect_err(|_| {
        let _ = fs::remove_file(&file);
    })
}

fn swap(map: &Document, keys: &[u32], cards: &[Card], home: &str) -> Result<edit::Applied, String> {
    let mut batch = Batch::new(map);
    batch.run(&Command::Delete {
        keys: keys.to_vec(),
    })?;
    let list = cards.iter().map(|c| NewEntity {
        class: "prop_static".into(),
        origin: c.base,
        values: [
            ("model", format!("models/{home}/{}.mdl", c.name)),
            ("angles", "0 0 0".into()),
            ("skin", "0".into()),
            ("solid", "6".into()),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .to_vec(),
    });
    let new = batch.run(&Command::AddEntities {
        list: list.collect(),
    })?;
    let mut done = batch.finish();
    done.select = Some(new);
    Ok(done)
}
