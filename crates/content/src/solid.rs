//! What a prop is made of when things bump into it. The game keeps that in PHY files, as a few
//! simple shapes without dents.

use crate::{bytes, model::Model, Content};

/// Corners of each part. Every part is the smallest shape without dents around its corners.
#[derive(Debug, Clone, PartialEq)]
pub struct Solid {
    pub parts: Vec<Vec<[f32; 3]>>,
}

/// These files measure in metres.
const INCHES: f32 = 1.0 / 0.0254;
const NODE: usize = 28;
const MOST_PARTS: usize = 1024;

impl Solid {
    /// The shape from the game, or one around everything you see when there is none.
    pub fn load(content: &Content, path: &str, model: &Model) -> Option<Solid> {
        let path = path.to_lowercase();
        let stem = path.strip_suffix(".mdl")?;
        let read = content.read(&format!("{stem}.phy"));
        let Some(solid) = read.and_then(|d| parse(&d)) else {
            return around(model);
        };
        // Some models were turned a quarter when they were made, and their shape was not.
        let turn = |p: &Vec<[f32; 3]>| p.iter().map(|[x, y, z]| [*y, -x, *z]).collect();
        let turned = Solid {
            parts: solid.parts.iter().map(turn).collect(),
        };
        let seen = size(
            model
                .vertices
                .as_chunks::<8>()
                .0
                .iter()
                .map(|v| [v[0], v[1], v[2]]),
        );
        let off = |s: &Solid| -> f32 {
            let own = size(s.parts.iter().flatten().copied());
            let gap = |i: usize| (own.0[i] - seen.0[i]).abs() + (own.1[i] - seen.1[i]).abs();
            (0..3).map(gap).sum()
        };
        let better = off(&turned) + 1.0 < off(&solid);
        Some(if better { turned } else { solid })
    }
}

fn size(points: impl Iterator<Item = [f32; 3]>) -> ([f32; 3], [f32; 3]) {
    points.fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), p| {
        let low = std::array::from_fn(|i| p[i].min(low[i]));
        (low, std::array::from_fn(|i| p[i].max(high[i])))
    })
}

fn around(model: &Model) -> Option<Solid> {
    let points: Vec<[f32; 3]> = model
        .vertices
        .as_chunks::<8>()
        .0
        .iter()
        .map(|v| [v[0], v[1], v[2]])
        .collect();
    (points.len() > 3).then(|| Solid {
        parts: vec![points],
    })
}

fn parse(d: &[u8]) -> Option<Solid> {
    let head = bytes::size(d, 0)?;
    // Dolls have a shape for each bone, in the space of that bone. Those stay out of it.
    if bytes::u32(d, 8)? != 1 {
        return None;
    }
    let start = head.checked_add(4)?;
    let surface = if d.get(start..start + 4)? == b"VPHY" {
        start + 28
    } else {
        start
    };
    let mut parts = Vec::new();
    let mut open = vec![surface.checked_add(bytes::size(d, surface + 32)?)?];
    while let Some(node) = open.pop() {
        if parts.len() + open.len() > MOST_PARTS {
            return None;
        }
        match bytes::size(d, node)? {
            0 => parts.push(part(d, node, bytes::u32(d, node + 4)? as i32)?),
            right => open.extend([node.checked_add(right)?, node.checked_add(NODE)?]),
        }
    }
    parts.retain(|p| p.len() > 3);
    (!parts.is_empty()).then_some(Solid { parts })
}

/// One simple shape. `away` can be negative: the shapes come before the list of them.
fn part(d: &[u8], node: usize, away: i32) -> Option<Vec<[f32; 3]>> {
    let at = node.checked_add_signed(away as isize)?;
    let points = at.checked_add(bytes::size(d, at)?)?;
    let mut used: Vec<u16> = Vec::new();
    for t in 0..usize::from(bytes::u16(d, at + 12)?) {
        for corner in 1..4 {
            used.push(bytes::u16(d, at + 16 + t * 16 + corner * 4)?);
        }
    }
    used.sort_unstable();
    used.dedup();
    let point = |i: &u16| {
        let p = points + usize::from(*i) * 16;
        let [x, y, z] = [
            bytes::f32(d, p)?,
            bytes::f32(d, p + 4)?,
            bytes::f32(d, p + 8)?,
        ];
        // Their Y points down and their Z is our Y.
        let p = [x, z, -y].map(|n| n * INCHES);
        p.iter().all(|n| n.is_finite()).then_some(p)
    };
    used.iter().map(point).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One part with four corners.
    fn file() -> Vec<u8> {
        let mut d = Vec::new();
        let mut int = |n: i32| d.extend(n.to_le_bytes());
        [16, 0, 1, 0, 0].into_iter().for_each(&mut int);
        int(i32::from_le_bytes(*b"VPHY"));
        [0; 6].into_iter().for_each(&mut int);
        // The surface, with the shapes first and then the list.
        [0; 8].into_iter().for_each(&mut int);
        [48 + 16 + 64 + 64, 0, 0, 0].into_iter().for_each(&mut int);
        [16 + 64, 0, 0, 4].into_iter().for_each(&mut int);
        for t in [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]] {
            int(0);
            t.into_iter().for_each(&mut int);
        }
        for p in [
            [0.0; 3],
            [0.0254, 0.0, 0.0],
            [0.0, -0.0508, 0.0],
            [0.0, 0.0, 0.0762f32],
        ] {
            p.into_iter()
                .for_each(|n: f32| int(i32::from_le_bytes(n.to_le_bytes())));
            int(0);
        }
        [0, -(16 + 64 + 64), 0, 0, 0, 0, 0]
            .into_iter()
            .for_each(&mut int);
        d
    }

    #[test]
    fn reads_the_parts_the_right_way_up() {
        let s = parse(&file()).unwrap();
        let near = |a: &[f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3);
        assert_eq!((s.parts.len(), s.parts[0].len()), (1, 4));
        for p in [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 2.0], [0.0, 3.0, 0.0]] {
            assert!(s.parts[0].iter().any(|q| near(q, p)), "{p:?}");
        }
    }

    #[test]
    fn damaged_files_give_nothing() {
        let whole = file();
        for n in 0..whole.len() {
            let _ = parse(&whole[..n]);
            let mut bad = whole.clone();
            bad[n] = 0xff;
            let _ = parse(&bad);
        }
    }
}
