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
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::{fs, thread};
use vmf::Document;

/// Each brush keeps its own part to bump into, and a model has room for 96.
const MOST: usize = 90;
/// Larger ones are lit too roughly.
const LONG: f64 = 1024.0;
/// Each takes a few seconds to make.
const MOST_PROPS: usize = 24;
/// Models that are made side by side. Each keeps one part of the processor busy.
const AT_ONCE: usize = 3;

struct Solid {
    key: u32,
    low: Vec3,
    high: Vec3,
}

/// Parts of these brushes that are each small enough for one prop.
pub fn portions(map: &Document, keys: &[u32]) -> Result<Vec<Vec<u32>>, String> {
    let out = split(map, keys)?;
    if out.len() > MOST_PROPS {
        return Err("This is too much at once. Select a part of it.".into());
    }
    Ok(out)
}

fn split(map: &Document, keys: &[u32]) -> Result<Vec<Vec<u32>>, String> {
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
        let special =
            |m: &str| m.starts_with("tools/") && m != NOTHING && !m.starts_with("tools/toolsblack");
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
    portions(map, keys)?;
    many(
        map,
        &[(name.into(), keys.to_vec())],
        library,
        with,
        &|_, _| {},
    )
}

/// The same for several things at once, each with a name. `tell` hears how many models are done,
/// and of how many. However large a thing is, it becomes as many props as it needs.
pub fn many(
    map: &Document,
    things: &[(String, Vec<u32>)],
    library: &Library,
    with: &With,
    tell: &(dyn Fn(usize, usize) + Sync),
) -> Result<Swapped, String> {
    let mut jobs = Vec::new();
    for (name, keys) in things {
        let parts = split(map, keys)?;
        jobs.extend(parts.into_iter().map(|keys| (name, keys)));
    }
    // Made once, before several ask for it at the same time.
    let home = library.home()?;
    let folder = library.folder.join("from maps");
    let cards = library.cards();
    let mut taken: HashSet<String> = cards.into_iter().map(|c| c.name).collect();
    let mut list = Vec::new();
    for (name, keys) in jobs {
        // Another brush with the same texture is another model.
        let name = plain(name);
        let free = (1..).map(|n| format!("{name}_{n}")).find(|n| {
            !taken.contains(n)
                && !taken.contains(&plain(n))
                && !folder.join(format!("{n}.obj")).exists()
        });
        let name = free.ok_or("No name is left.")?;
        taken.insert(plain(&name));
        list.push((folder.join(format!("{name}.obj")), keys));
    }
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let cards: Mutex<Vec<(usize, Card)>> = Mutex::default();
    let wrong: Mutex<Option<String>> = Mutex::default();
    tell(0, list.len());
    thread::scope(|s| {
        for t in 0..AT_ONCE.min(list.len()) {
            let (list, next, done, cards, wrong) = (&list, &next, &done, &cards, &wrong);
            s.spawn(move || {
                let work = with.work.join(t.to_string());
                let with = With {
                    work: &work,
                    ..*with
                };
                while wrong.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some((file, keys)) = list.get(n) else {
                        break;
                    };
                    match one(map, keys, file, library, &with) {
                        Ok(card) => {
                            cards
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((n, card));
                            tell(done.fetch_add(1, Ordering::Relaxed) + 1, list.len());
                        }
                        Err(e) => {
                            let mut wrong = wrong.lock().unwrap_or_else(|e| e.into_inner());
                            wrong.get_or_insert(e);
                        }
                    }
                }
            });
        }
    });
    let mut cards = cards.into_inner().unwrap_or_else(|e| e.into_inner());
    cards.sort_by_key(|c| c.0);
    let cards: Vec<Card> = cards.into_iter().map(|c| c.1).collect();
    let wrong = wrong.into_inner().unwrap_or_else(|e| e.into_inner());
    let keys: Vec<u32> = things.iter().flat_map(|t| t.1.clone()).collect();
    match wrong.map_or_else(|| swap(map, &keys, &cards, &home), Err) {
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
    file: &Path,
    library: &Library,
    with: &With,
) -> Result<Card, String> {
    let (text, settings) = write(map, keys, with.content)?;
    let keep = |e: std::io::Error| format!("The model could not be kept. {e}");
    fs::create_dir_all(file.parent().unwrap_or(file))
        .and_then(|()| fs::write(file, text))
        .map_err(keep)?;
    let made = crate::read(file, with.work, with.stop).and_then(|shape| {
        let was = stamp(file).unwrap_or_default();
        library.bring(file, was, &shape, &settings, with)
    });
    made.inspect_err(|_| {
        let _ = fs::remove_file(file);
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
