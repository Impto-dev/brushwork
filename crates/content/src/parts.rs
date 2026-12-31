//! Parts of a texture, such as each window in a picture of a whole wall.

use crate::{vmt::Material, Content};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

/// A part, in pixels of the texture. The top left corner is 0 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub start: [f64; 2],
    pub size: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum From {
    /// Marked by the user.
    User,
    /// A `.rect` file that came with the texture.
    Game,
    /// Marked by us.
    Brushwork,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parts {
    pub from: Option<From>,
    pub list: Vec<Part>,
}

/// Textures of the game with the same layout share their marks.
#[derive(Deserialize)]
struct Ready {
    of: Vec<String>,
    parts: Vec<(String, f64, f64, f64, f64)>,
}

/// The parts of a material. The user's own marks go before all others.
pub fn find(content: &Content, own: &Path, material: &str) -> Parts {
    let name = tidy(material);
    // A damaged file must not get in the way of looking at a texture.
    if let Some(list) = read(own).unwrap_or_default().remove(&name) {
        let from = Some(From::User);
        return Parts { from, list };
    }
    if let Some(list) = hotspots(content, &name).filter(|l| !l.is_empty()) {
        let from = Some(From::Game);
        return Parts { from, list };
    }
    let list = ready(&name);
    let from = (!list.is_empty()).then_some(From::Brushwork);
    Parts { from, list }
}

/// Keeps the user's marks for a material. Nothing puts the ready-made ones back.
pub fn save(own: &Path, material: &str, list: Option<Vec<Part>>) -> Result<(), String> {
    let mut all = read(own).map_err(|e| format!("Your marked parts could not be read: {e}"))?;
    match list {
        Some(list) => all.insert(tidy(material), list.into_iter().filter(good).collect()),
        None => all.remove(&tidy(material)),
    };
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    let done = || {
        own.parent().map_or(Ok(()), fs::create_dir_all)?;
        // Never leaves half a file behind.
        let new = own.with_extension("new");
        fs::write(&new, text)?;
        fs::rename(&new, own)
    };
    done().map_err(|e: io::Error| format!("Your marked parts could not be saved: {e}"))
}

fn good(p: &Part) -> bool {
    let all = p.start.iter().chain(&p.size);
    all.clone().all(|n| n.is_finite() && *n >= 0.0) && p.size.iter().all(|n| *n >= 1.0)
}

fn tidy(material: &str) -> String {
    material.trim().to_lowercase().replace('\\', "/")
}

fn read(own: &Path) -> Result<BTreeMap<String, Vec<Part>>, String> {
    match fs::read(own) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn ready(name: &str) -> Vec<Part> {
    let all: Vec<Ready> = serde_json::from_str(include_str!("parts.json")).unwrap_or_default();
    let mine = all.into_iter().find(|r| r.of.iter().any(|n| n == name));
    let parts = mine.into_iter().flat_map(|r| r.parts);
    let part = |(name, left, top, right, bottom): (String, f64, f64, f64, f64)| Part {
        name,
        start: [left, top],
        size: [right - left, bottom - top],
    };
    parts.map(part).collect()
}

/// Some makers of textures add a file for Hammer's own way of doing this.
fn hotspots(content: &Content, name: &str) -> Option<Vec<Part>> {
    let m = Material::load(content, name)?;
    let file = tidy(m.get("%rectanglemap")?);
    let file = file.strip_suffix(".rect").unwrap_or(&file);
    let data = content.read(&format!("materials/{file}.rect"))?;
    Some(rectangles(&String::from_utf8_lossy(&data)))
}

fn rectangles(text: &str) -> Vec<Part> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || "\"{}".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let number = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok());
    let pair = |i: usize| Some([number(i + 1)?, number(i + 2)?]);
    // The size of the picture can be a multiple of the size these were drawn on.
    let is = |i: usize, name: &str| words[i].eq_ignore_ascii_case(name);
    let scale = (0..words.len())
        .find(|i| is(*i, "output_scale"))
        .and_then(|i| number(i + 1))
        .filter(|n| *n > 0.0)
        .unwrap_or(1.0);
    let mut low = None;
    let mut out = Vec::new();
    for i in 0..words.len() {
        if is(i, "min") {
            low = pair(i);
        } else if is(i, "max") {
            let (Some(a), Some(b)) = (low.take(), pair(i)) else {
                continue;
            };
            let part = Part {
                name: format!("Part {}", out.len() + 1),
                start: [0, 1].map(|i| a[i].min(b[i]) / scale),
                size: [0, 1].map(|i| (a[i] - b[i]).abs() / scale),
            };
            if good(&part) {
                out.push(part);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, start: [f64; 2], size: [f64; 2]) -> Part {
        let name = name.into();
        Part { name, start, size }
    }

    #[test]
    fn our_own_marks_are_whole_and_only_there_once() {
        let all: Vec<Ready> = serde_json::from_str(include_str!("parts.json")).unwrap();
        let mut names: Vec<&String> = all.iter().flat_map(|r| &r.of).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        for r in &all {
            for (name, left, top, right, bottom) in &r.parts {
                let fits = 0.0 <= *left && left < right && *right <= 512.0;
                assert!(fits && 0.0 <= *top && top < bottom, "{:?} {name}", r.of);
            }
        }
    }

    #[test]
    fn reads_files_for_hammer() {
        let text = "Rectangles\r\n{\r\n\trectangle\r\n\t{\r\n\t\t\"min\" \"0 0\"\r\n\t\t\"max\" \"64 32\"\r\n\t}\r\n\
            rectangle { min \"64 16\" max \"0 48\" rotate 1 } rectangle { min \"1\" max \"2 2\" } }";
        let first = part("Part 1", [0.0, 0.0], [64.0, 32.0]);
        let second = part("Part 2", [0.0, 16.0], [64.0, 32.0]);
        assert_eq!(rectangles(text), [first, second]);
        assert_eq!(
            rectangles("output_scale 2 min \"2 2\" max \"6 6\"")[0].size,
            [2.0; 2]
        );
        for odd in ["", "min", "max \"1", "{{{", "min max min"] {
            assert!(rectangles(odd).is_empty());
        }
    }

    #[test]
    fn the_users_marks_go_first_and_can_be_dropped() {
        let folder = std::env::temp_dir().join(format!("brushwork-parts-{}", std::process::id()));
        let own = folder.join("parts.json");
        let (content, name) = (
            Content::default(),
            "Building_Template\\building_template001h",
        );
        assert_eq!(find(&content, &own, name).from, Some(From::Brushwork));
        let bad = part("Bad", [0.0, 0.0], [0.0, 9.0]);
        let mine = part("Mine", [1.0, 2.0], [3.0, 4.0]);
        save(&own, name, Some(vec![mine.clone(), bad])).unwrap();
        let found = find(&content, &own, name);
        assert_eq!((found.from, found.list), (Some(From::User), vec![mine]));
        save(&own, name, None).unwrap();
        assert_eq!(find(&content, &own, name).list[0].name, "Door");
        // Damaged marks are never written over.
        fs::write(&own, "{").unwrap();
        assert!(save(&own, name, None).is_err());
        assert_eq!(find(&content, &own, name).from, Some(From::Brushwork));
        fs::remove_dir_all(folder).unwrap();
    }
}
