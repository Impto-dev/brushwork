//! Material files (VMT). Only what the 3D view can show is kept.

use crate::Content;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Material {
    pub shader: String,
    keys: HashMap<String, String>,
}

impl Material {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys.get(key).map(String::as_str)
    }

    pub fn on(&self, key: &str) -> bool {
        self.get(key).is_some_and(|v| v.trim().parse() == Ok(1.0))
    }

    pub fn number(&self, key: &str) -> Option<f32> {
        self.get(key)?.trim().parse().ok()
    }

    /// `[1 0.5 0]`, `{255 128 0}` or one number, as 0 to 1.
    pub fn color(&self, key: &str) -> Option<[f32; 3]> {
        let v = self.get(key)?;
        let scale = if v.contains('{') { 255.0 } else { 1.0 };
        let n: Vec<f32> = v
            .split(|c: char| c.is_whitespace() || "[]{}".contains(c))
            .filter_map(|w| w.parse().ok())
            .collect();
        match n[..] {
            [a] => Some([a / scale; 3]),
            [r, g, b, ..] => Some([r / scale, g / scale, b / scale]),
            _ => None,
        }
    }

    /// Reads a material by its map name, such as `concrete/concretefloor001a`.
    pub fn load(content: &Content, name: &str) -> Option<Material> {
        Self::load_at(content, &format!("materials/{name}.vmt"), 0)
    }

    /// Every file this material needs, with where it is: other materials and textures.
    pub fn files(content: &Content, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut next = vec![format!("materials/{name}.vmt")];
        while let Some(path) = next.pop().filter(|_| out.len() < 200) {
            if out.contains(&path) {
                continue;
            }
            let Some(data) = content.read(&path) else {
                continue;
            };
            out.push(path);
            let (m, changes) = parse(&data);
            for value in m.keys.values().chain(changes.values()) {
                let value = value.to_lowercase().replace('\\', "/");
                let texture = value.strip_suffix(".vtf").unwrap_or(&value);
                let texture = format!("materials/{texture}.vtf");
                if !value.is_empty() && !out.contains(&texture) && content.has(&texture) {
                    out.push(texture);
                }
            }
            let named = |key: &str| {
                let name = m.get(key)?.to_lowercase().replace('\\', "/");
                Some(format!(
                    "{}.vmt",
                    name.strip_suffix(".vmt").unwrap_or(&name)
                ))
            };
            // Water looks different from below.
            let below = named("$bottommaterial");
            next.extend(below.map(|b| format!("materials/{}", b.trim_start_matches("materials/"))));
            next.extend(named("include"));
        }
        out
    }

    fn load_at(content: &Content, path: &str, depth: usize) -> Option<Material> {
        let (m, changes) = parse(&content.read(path)?);
        // A patch is another material with some values changed.
        if m.shader == "patch" && depth < 8 {
            let include = m.get("include")?;
            let include = include.strip_suffix(".vmt").unwrap_or(include);
            let mut base = Self::load_at(content, &format!("{include}.vmt"), depth + 1)?;
            base.keys.extend(changes);
            return Some(base);
        }
        Some(m)
    }
}

/// Returns the material and, for patches, the values inside `insert` and `replace`.
/// Many material files in the wild have small mistakes, so this never fails.
fn parse(data: &[u8]) -> (Material, HashMap<String, String>) {
    let text = String::from_utf8_lossy(data);
    let mut m = Material::default();
    let mut changes = HashMap::new();
    let mut inside: Vec<String> = Vec::new();
    let mut key: Option<String> = None;
    for word in words(&text) {
        match word {
            "{" => inside.push(key.take().unwrap_or_default()),
            "}" => {
                inside.pop();
                key = None;
            }
            w if inside.is_empty() && m.shader.is_empty() => {
                m.shader = w.to_lowercase();
                key = Some(String::new());
            }
            w => {
                let Some(k) = key.take() else {
                    key = Some(w.to_lowercase());
                    continue;
                };
                match inside[..] {
                    [_] => {
                        m.keys.insert(k, w.to_string());
                    }
                    [_, ref block] if block == "insert" || block == "replace" => {
                        changes.insert(k, w.to_string());
                    }
                    // Blocks for one kind of graphics card, such as `>=dx90`.
                    [_, ref block] if block.contains("dx") || block.contains("hdr") => {
                        m.keys.entry(k).or_insert_with(|| w.to_string());
                    }
                    _ => {}
                }
            }
        }
    }
    (m, changes)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.trim_start_matches('\u{feff}');
    std::iter::from_fn(move || loop {
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            continue;
        }
        let (word, after) = match first {
            '{' | '}' => rest.split_at(1),
            '"' => {
                // A quote that is never closed ends with its line.
                let end = rest[1..].find(['"', '\n']).map_or(rest.len(), |n| n + 1);
                let after = (end + 1).min(rest.len());
                (rest[1..end].trim_end_matches('\r'), &rest[after..])
            }
            _ => rest.split_at(
                rest.find(|c: char| c.is_whitespace() || "{}\"".contains(c))
                    .unwrap_or(rest.len()),
            ),
        };
        rest = after;
        return Some(word);
    })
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
/// Whether a setting with this name holds a material.
pub fn is_setting(key: &str) -> bool {
    MATERIALS.contains(&key.to_lowercase().as_str())
}

/// The materials of the sky with this name.
pub fn sky(name: &str) -> [String; 6] {
    let name = name.trim().to_lowercase();
    ["ft", "bk", "lf", "rt", "up", "dn"].map(|side| format!("skybox/{name}{side}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_untidy_materials() {
        let (m, _) = parse(
            b"\"LightmappedGeneric\"\r\n{\r\n$BaseTexture \"Brick\\Wall\" // note\r\n\"$translucent\" 1\r\n\
              \"$color\" \"{255 0 51}\"\r\n\">=dx90\" { $basetexture other $detail d }\r\n\"Proxies\" { \"a\" { $alpha 0 } }\r\n",
        );
        assert_eq!(m.shader, "lightmappedgeneric");
        assert_eq!(m.get("$basetexture"), Some("Brick\\Wall"));
        assert_eq!(m.get("$detail"), Some("d"));
        assert!(m.on("$translucent"));
        assert_eq!(m.color("$color"), Some([1.0, 0.0, 0.2]));
        assert_eq!(m.get("$alpha"), None);
    }

    #[test]
    fn odd_input_does_not_crash() {
        for s in [
            "",
            "}",
            "{",
            "a {",
            "\"",
            "{ } } a b",
            "x { \"$k",
            "\u{feff}a{\"b\"\"c\"}",
        ] {
            parse(s.as_bytes());
        }
    }
}
