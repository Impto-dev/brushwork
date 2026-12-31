//! A brush is stored as flat sides that cut space. This finds the corners of each side.

use crate::math::*;
use vmf::Block;

/// Larger than any map, so the first shape of a side always covers the brush.
const HUGE: f64 = 131_072.0;
/// How far from a side a point still counts as on it.
const NEAR: f64 = 0.01;

pub struct Side {
    pub material: String,
    pub normal: Vec3,
    /// Corners, anticlockwise seen from outside. Empty when the side touches nothing.
    pub corners: Vec<Vec3>,
    pub u: Axis,
    pub v: Axis,
}

/// One direction of a texture: which way it runs, where it starts and how big a pixel is.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Axis {
    pub dir: Vec3,
    pub shift: f64,
    pub scale: f64,
}

impl Axis {
    pub fn read(text: Option<String>) -> Axis {
        let n = numbers(&text.unwrap_or_default());
        let at = |i: usize| n.get(i).copied().unwrap_or(0.0);
        let scale = if at(4) == 0.0 { 1.0 } else { at(4) };
        Axis {
            dir: [at(0), at(1), at(2)],
            shift: at(3),
            scale,
        }
    }

    pub fn at(&self, p: Vec3) -> f64 {
        dot(p, self.dir) / self.scale + self.shift
    }
}

impl Side {
    /// Where a point falls on the texture, in texture pixels.
    pub fn uv(&self, p: Vec3) -> [f64; 2] {
        [self.u.at(p), self.v.at(p)]
    }
}

/// The side's direction and distance from the map's centre.
pub fn plane(side: &Block) -> Option<(Vec3, f64)> {
    let n = numbers(&side.get("plane")?);
    let p = |i: usize| -> Option<Vec3> { n.get(i * 3..i * 3 + 3)?.try_into().ok() };
    let (a, b, c) = (p(0)?, p(1)?, p(2)?);
    let normal = unit(cross(sub(a, b), sub(c, b)))?;
    Some((normal, dot(normal, a)))
}

/// Returns the sides in file order, each with the block it came from.
pub fn sides(solid: &Block) -> Vec<(&Block, Side)> {
    let all: Vec<_> = solid.blocks("side").map(|b| (b, plane(b))).collect();
    let mut out = Vec::new();
    for (i, (block, found)) in all.iter().enumerate() {
        let mut corners = Vec::new();
        let normal = found.map_or([0.0; 3], |f| f.0);
        if let Some((n, d)) = *found {
            corners = square(n, d);
            for (j, other) in all.iter().enumerate() {
                if let (true, Some((n, d))) = (i != j, other.1) {
                    corners = clip(&corners, n, d);
                }
            }
            if corners.len() < 3 {
                corners.clear();
            }
        }
        let material = block.get("material").unwrap_or_default();
        let side = Side {
            material: material.to_lowercase().replace('\\', "/"),
            normal,
            corners,
            u: Axis::read(block.get("uaxis")),
            v: Axis::read(block.get("vaxis")),
        };
        out.push((*block, side));
    }
    out
}

/// A huge square lying on the side.
fn square(n: Vec3, d: f64) -> Vec<Vec3> {
    let up = if n[2].abs() > 0.7 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = unit(cross(up, n)).unwrap_or([1.0, 0.0, 0.0]);
    let up = cross(n, right);
    let at = |r: f64, u: f64| add(mul(n, d), add(mul(right, r * HUGE), mul(up, u * HUGE)));
    vec![at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
}

/// Keeps the part of the shape behind the plane.
pub fn clip(shape: &[Vec3], n: Vec3, d: f64) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(shape.len() + 1);
    let mut push = |p: Vec3| {
        let same = |q: &Vec3| (0..3).all(|i| (p[i] - q[i]).abs() < NEAR);
        if !out.last().is_some_and(same) && !out.first().is_some_and(same) {
            out.push(p);
        }
    };
    for (i, a) in shape.iter().enumerate() {
        let b = &shape[(i + 1) % shape.len()];
        let (da, db) = (dot(n, *a) - d, dot(n, *b) - d);
        if da <= NEAR {
            push(*a);
        }
        if (da > NEAR && db < -NEAR) || (da < -NEAR && db > NEAR) {
            push(mix(*a, *b, da / (da - db)));
        }
    }
    out
}
