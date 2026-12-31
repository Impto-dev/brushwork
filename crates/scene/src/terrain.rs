//! Terrain (Source calls it a displacement): a four-cornered side bent into a grid of points.

use crate::brush::Side;
use crate::math::*;
use vmf::Block;

pub struct Point {
    pub position: Vec3,
    /// Where it was before bending. Textures are placed by this.
    pub flat: Vec3,
    pub normal: Vec3,
    /// 0 shows the first texture, 1 the second.
    pub blend: f64,
}

pub struct Terrain {
    /// Points along one edge.
    pub width: usize,
    pub points: Vec<Point>,
}

impl Terrain {
    pub fn read(info: &Block, side: &Side) -> Option<Terrain> {
        let power: u32 = info.get("power")?.trim().parse().ok()?;
        if !(1..=4).contains(&power) || side.corners.len() != 4 {
            return None;
        }
        let width = (1usize << power) + 1;
        // Source lists the corners clockwise, from the one nearest the start position.
        let mut corners = side.corners.clone();
        corners.reverse();
        let start = vec3(&info.get("startposition")?)?;
        let far = |p: &Vec3| dot(sub(*p, start), sub(*p, start));
        let first = (0..4).min_by(|a, b| far(&corners[*a]).total_cmp(&far(&corners[*b])))?;
        corners.rotate_left(first);

        let rows = |name: &str| -> Vec<Vec<f64>> {
            let block = info.blocks(name).next();
            let row = |i| {
                block
                    .and_then(|b| b.get(&format!("row{i}")))
                    .unwrap_or_default()
            };
            (0..width).map(|i| numbers(&row(i))).collect()
        };
        let (normals, distances) = (rows("normals"), rows("distances"));
        let (offsets, alphas) = (rows("offsets"), rows("alphas"));
        let one = |from: &[Vec<f64>], r: usize, c: usize| from[r].get(c).copied().unwrap_or(0.0);
        let three = |from: &[Vec<f64>], r: usize, c: usize| -> Vec3 {
            [0, 1, 2].map(|i| one(from, r, c * 3 + i))
        };
        let lift = info
            .get("elevation")
            .and_then(|e| e.trim().parse().ok())
            .unwrap_or(0.0);

        let mut points = Vec::with_capacity(width * width);
        for r in 0..width {
            let along = r as f64 / (width - 1) as f64;
            let left = mix(corners[0], corners[1], along);
            let right = mix(corners[3], corners[2], along);
            for c in 0..width {
                let flat = mix(left, right, c as f64 / (width - 1) as f64);
                let bend = mul(three(&normals, r, c), one(&distances, r, c));
                let bend = add(bend, add(three(&offsets, r, c), mul(side.normal, lift)));
                points.push(Point {
                    position: add(flat, bend),
                    flat,
                    normal: [0.0; 3],
                    blend: (one(&alphas, r, c) / 255.0).clamp(0.0, 1.0),
                });
            }
        }
        let mut t = Terrain { width, points };
        for [a, b, c] in t.triangles() {
            let p = |i: usize| t.points[i].position;
            let n = cross(sub(p(b), p(a)), sub(p(c), p(a)));
            for i in [a, b, c] {
                t.points[i].normal = add(t.points[i].normal, n);
            }
        }
        for p in &mut t.points {
            p.normal = unit(p.normal).unwrap_or(side.normal);
        }
        Some(t)
    }

    /// Anticlockwise seen from outside. Diagonals swap from square to square, as in the game.
    pub fn triangles(&self) -> Vec<[usize; 3]> {
        triangles(self.width)
    }
}

/// See [`Terrain::triangles`]. Each square gives two, row by row.
pub fn triangles(w: usize) -> Vec<[usize; 3]> {
    let mut out = Vec::with_capacity((w - 1) * (w - 1) * 2);
    for r in 0..w - 1 {
        for c in 0..w - 1 {
            let i = r * w + c;
            let (a, b, d, e) = (i, i + 1, i + w, i + w + 1);
            if i % 2 == 1 {
                out.extend([[a, b, d], [b, e, d]]);
            } else {
                out.extend([[a, e, d], [a, b, e]]);
            }
        }
    }
    out
}
