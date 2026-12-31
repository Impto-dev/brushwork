//! Sends big lists of numbers to the interface as raw bytes, which is far quicker than text.
//! Layout: length of the JSON, the JSON padded to 4 bytes, then the data.

use content::{model::Model, vmt::Material, vtf::Texture, Content};
use scene::Scene;
use serde::Serialize;
use serde_json::json;

/// Textures larger than this are shown at the next size down, to save graphics memory.
const LARGEST_TEXTURE: usize = 1024;

fn join(head: &impl Serialize, parts: &[Vec<u8>]) -> Vec<u8> {
    let mut json = serde_json::to_vec(head).expect("plain data always becomes JSON");
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut out = (json.len() as u32).to_le_bytes().to_vec();
    out.extend(json);
    parts.iter().for_each(|p| out.extend(p));
    out
}

fn floats(n: &[f32]) -> Vec<u8> {
    n.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn ints(n: &[u32]) -> Vec<u8> {
    n.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// A scene with a few extra facts next to it.
pub fn scene(s: &Scene, about: serde_json::Value) -> Vec<u8> {
    let lengths = [
        s.vertices.len(),
        s.indices.len(),
        s.faces.len(),
        s.edges.len(),
    ];
    let head = json!({ "scene": s, "lengths": lengths, "about": about });
    let parts = [
        floats(&s.vertices),
        ints(&s.indices),
        ints(&s.faces),
        floats(&s.edges),
    ];
    join(&head, &parts)
}

/// A small picture of a material for the asset shelf.
pub fn picture(content: &Content, name: &str) -> Vec<u8> {
    let texture = Material::load(content, name).and_then(|m| {
        let keys = ["$basetexture", "%tooltexture", "$iris", "$normalmap"];
        keys.iter().find_map(|k| texture(content, &m, k))
    });
    let Some(t) = texture else {
        return join(&(), &[]);
    };
    let small = t.small(128);
    let head = json!({ "width": small.width, "height": small.height, "size": [t.width, t.height] });
    join(&head, &[small.data])
}

fn texture(content: &Content, m: &Material, key: &str) -> Option<Texture> {
    let name = m.get(key)?;
    let name = name.strip_suffix(".vtf").unwrap_or(name);
    let data = content.read(&format!("materials/{name}.vtf"))?;
    Texture::parse(&data, LARGEST_TEXTURE)
}

/// The start of the JSON is `null` when the game has no such model.
pub fn model(m: Option<&Model>) -> Vec<u8> {
    let Some(m) = m else {
        return join(&(), &[]);
    };
    let head = json!({ "meshes": m.meshes, "still": m.still, "moves": m.moves, "lengths": [m.vertices.len(), m.indices.len()] });
    join(&head, &[floats(&m.vertices), ints(&m.indices)])
}

pub fn material(content: &Content, name: &str) -> Vec<u8> {
    let Some(m) = Material::load(content, name) else {
        return join(&(), &[]);
    };
    let texture = |key: &str| texture(content, &m, key);
    // Some materials have no main texture, only one for an effect or for the old editor.
    let first = ["$basetexture", "%tooltexture", "$iris"];
    // Water and mirrors get their look from the scene around them, so they show as one colour.
    let plain: Option<([f32; 3], f32)> = match m.shader.as_str() {
        s if s.starts_with("water") => Some(([0.25, 0.5, 0.58], 0.7)),
        s if s.contains("reflective") => Some(([0.72, 0.78, 0.82], 1.0)),
        _ => None,
    };
    let main = match plain {
        Some(_) => None,
        None => first.iter().find_map(|k| texture(k)),
    };
    let alpha = m.number("$alpha").unwrap_or(1.0).clamp(0.0, 1.0);
    let color = m.color("$color2").or(m.color("$color"));
    let (color, alpha) = plain.unwrap_or((color.unwrap_or([1.0; 3]), alpha));
    let second = texture("$basetexture2").filter(|_| m.shader.contains("worldvertextransition"));

    let mut parts = Vec::new();
    let mut at = 0;
    let mut describe = |t: Texture| {
        let mut mips = Vec::new();
        for mip in t.mips {
            mips.push(json!([mip.width, mip.height, at, mip.data.len()]));
            // Kept on 4-byte steps so the interface can read numbers in place.
            let mut data = mip.data;
            data.resize(data.len().next_multiple_of(4), 0);
            at += data.len();
            parts.push(data);
        }
        json!({ "width": t.width, "height": t.height, "format": t.format, "mips": mips })
    };
    let (main, second) = (main.map(&mut describe), second.map(&mut describe));
    let head = json!({
        "map": main,
        "map2": second,
        "plain": plain.is_some(),
        "translucent": m.on("$translucent") || m.on("$additive"),
        "alphaTest": m.on("$alphatest"),
        "twoSided": m.on("$nocull"),
        "alpha": alpha,
        "color": color,
    });
    join(&head, &parts)
}
