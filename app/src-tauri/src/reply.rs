//! Sends big lists of numbers to the interface as raw bytes, which is far quicker than text.
//! Layout: length of the JSON, the JSON padded to 4 bytes, then the data.

use content::{
    look::{self, Look},
    model::Model,
    vtf::Texture,
    Content,
};
use picture::bake::Baked;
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

/// A few facts and one list of numbers.
pub fn numbers(head: &impl Serialize, list: &[f32]) -> Vec<u8> {
    join(head, &[floats(list)])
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

/// Light on every side and prop. The start of the JSON is `null` when newer light is on its way.
pub fn light(b: Option<&Baked>) -> Vec<u8> {
    let Some(b) = b else {
        return join(&(), &[]);
    };
    let lengths = [b.sheet.len(), b.faces.len(), b.props.len()];
    let head = json!({ "lamps": b.lamps, "step": b.step, "size": [b.width, b.height], "lengths": lengths });
    join(&head, &[ints(&b.sheet), ints(&b.faces), ints(&b.props)])
}

/// A small picture of a material for the asset shelf. `second` is for the other texture of terrain.
pub fn picture(content: &Content, name: &str, large: bool, second: bool) -> Vec<u8> {
    let find = if second { look::second } else { look::picture };
    let texture = find(content, name, LARGEST_TEXTURE);
    let Some(t) = texture else {
        return join(&(), &[]);
    };
    let small = t.small(if large { 512 } else { 128 });
    let shown = large.then(|| look::shown(&t));
    let head = json!({ "width": small.width, "height": small.height, "size": [t.width, t.height], "shown": shown });
    join(&head, &[small.data])
}

/// A fall: what each thing becomes, and where it is at every moment, 7 numbers each.
pub fn fall(d: &session::props::Dropped) -> Vec<u8> {
    let f = &d.fall;
    let head = json!({ "keys": f.keys, "moments": f.moments, "lost": f.lost, "stays": d.stays, "pushed": d.pushed, "heavy": d.heavy });
    join(&head, &[floats(&f.poses)])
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
    let Some(l) = Look::load(content, name, LARGEST_TEXTURE) else {
        return join(&(), &[]);
    };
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
    let (main, second) = (l.main.map(&mut describe), l.second.map(&mut describe));
    let head = json!({
        "map": main,
        "map2": second,
        "plain": l.plain,
        "translucent": l.translucent,
        "alphaTest": l.alpha_test,
        "twoSided": l.two_sided,
        "alpha": l.alpha,
        "color": l.color,
    });
    join(&head, &parts)
}
