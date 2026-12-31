//! New land in one go: hills, peaks, a valley, an island, a crater, or the shape of a picture.

use crate::land::{finish_piece, new_piece, noise, write_points};
use crate::shape::{number, solid, Flat, Ids, EDGE};
use scene::brush::Axis;
use scene::math::*;
use serde::{Deserialize, Serialize};
use vmf::Block;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Form {
    Flat,
    Hills,
    Peaks,
    Valley,
    Island,
    Crater,
    /// Light parts of a picture are high and dark parts low.
    Picture,
}

/// Brightness from 0 to 1, row by row from the top.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Shades {
    pub width: usize,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Land {
    /// The middle, where the ground is lowest.
    pub middle: Vec3,
    pub form: Form,
    pub width: f64,
    pub height: f64,
    /// From 0 to 1.
    pub rough: f64,
    /// Another number gives another shape of the same kind.
    #[serde(default)]
    pub seed: u32,
    /// Flat along the edges.
    pub edges: bool,
    /// The second texture where it is steep.
    pub steep: bool,
    pub material: String,
    #[serde(default)]
    pub picture: Option<Shades>,
    /// Puts sky, sun and a player start around it, so it can be played right away.
    #[serde(default)]
    pub ready: bool,
}

/// What the land is made of.
pub struct Made {
    pub ground: Vec<Block>,
    /// Sky around it and a floor under it, or the map would leak.
    pub shell: Vec<Block>,
    /// A level spot near the middle.
    pub start: Vec3,
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Land {
    /// How high the ground is, from 0 to about 1. `u` and `v` go from 0 to 1 over the land.
    fn shape(&self, u: f64, v: f64) -> f64 {
        let s = self.seed;
        let (x, y) = (u - 0.5, v - 0.5);
        let far = x.hypot(y) * 2.0;
        // Hills about as wide as a third of the land, with smaller ones on top.
        let soft = |f: f64, s: u32| {
            0.5 + 0.5
                * (noise(u * f, v * f, s) * 0.72 + noise(u * f * 2.1, v * f * 2.1, s + 7) * 0.28)
        };
        match self.form {
            Form::Flat => 0.0,
            // Low ground with hills in it, rather than high ground with holes in it.
            Form::Hills => smooth(soft(3.3, s) * 1.35 - 0.15).powf(1.4) * 1.1,
            Form::Peaks => {
                let ridge = |f: f64, s: u32| 1.0 - noise(u * f, v * f, s).abs();
                let r = ridge(2.6, s).powi(3) * 0.7 + ridge(5.7, s + 3).powi(2) * 0.3;
                ((r * (0.35 + 0.65 * soft(2.0, s + 11))).powf(1.5) * 1.6).min(1.15)
            }
            Form::Valley => {
                // The low part winds a little.
                let bend = noise(v * 2.3, 0.5, s) * 0.16 + noise(v * 5.1, 1.5, s + 2) * 0.04;
                let side = smooth(((x - bend).abs() - 0.07) / 0.3);
                side * (0.72 + 0.28 * soft(3.0, s + 5))
            }
            Form::Island => {
                let coast = noise(x.atan2(y) * 1.1 + 9.0, far * 1.5, s) * 0.2;
                smooth((0.86 - far + coast) / 0.62) * (0.5 + 0.5 * soft(3.2, s + 5))
            }
            Form::Crater => {
                let ring = 0.56 + noise(u * 3.0, v * 3.0, s) * 0.07;
                let wall = if far < ring {
                    smooth((far / ring - 0.35) / 0.65)
                } else {
                    1.0 - smooth((far - ring) / 0.36)
                };
                wall * (0.78 + 0.22 * soft(4.0, s + 5))
            }
            Form::Picture => self.picture.as_ref().map_or(0.0, |p| p.at(u, 1.0 - v)),
        }
    }

    /// How high the shape is, and the small bumps on it.
    fn high(&self, x: f64, y: f64) -> (f64, f64) {
        let half = self.width / 2.0;
        let (u, v) = (
            (x - self.middle[0] + half) / self.width,
            (y - self.middle[1] + half) / self.width,
        );
        let bumps = |size: f64, s: u32| noise(x / size, y / size, self.seed.wrapping_add(s));
        // Small bumps have a size of their own: players are not bigger on a bigger map.
        let bumps = bumps(150.0, 21) * 0.6 + bumps(70.0, 22) * 0.4;
        let rough = self.rough * bumps * (24.0 + self.height * 0.12);
        let mut keep = 1.0;
        if self.edges {
            let edge = u.min(v).min(1.0 - u).min(1.0 - v);
            keep = smooth(edge / 0.26);
        }
        (self.shape(u, v) * keep, rough * keep)
    }

    pub fn make(&self, ids: &mut Ids, line: &str) -> Result<Made, String> {
        const POWER: u32 = 3;
        const PARTS: usize = 1 << POWER;
        let fine = [self.width, self.height, self.rough]
            .iter()
            .chain(&self.middle)
            .all(|n| n.is_finite());
        if !fine || !(256.0..=16384.0).contains(&self.width) {
            return Err("New land can be 256 to 16384 wide.".into());
        }
        if self.picture.as_ref().is_some_and(|p| !p.good()) {
            return Err("That picture can't be used.".into());
        }
        // Points 32 apart feel smooth. Bigger land gets bigger pieces, or it takes too many.
        let piece = [256.0, 512.0, 1024.0, 2048.0]
            .into_iter()
            .find(|p| self.width / p <= 16.0)
            .unwrap_or(2048.0);
        let many = (self.width / piece).round().max(1.0) as usize;
        let piece = self.width / many as f64;
        let step = piece / PARTS as f64;
        let low = [0, 1].map(|n| self.middle[n] - self.width / 2.0);
        let base = self.middle[2];
        let place = |i: usize, j: usize| (low[0] + i as f64 * step, low[1] + j as f64 * step);
        let total = many * PARTS + 1;
        // Worked out once for the whole land, so pieces meet exactly.
        let spots = (0..total).flat_map(|j| (0..total).map(move |i| place(i, j)));
        let shape: Vec<(f64, f64)> = spots.map(|(x, y)| self.high(x, y)).collect();
        // The highest point is as high as asked, whatever the shape came out as.
        let top = shape.iter().map(|s| s.0).fold(0.0, f64::max);
        let grow = self.height / top.max(0.05);
        let high: Vec<Vec<f64>> = shape
            .chunks(total)
            .map(|row| row.iter().map(|(h, bump)| h * grow + bump).collect())
            .collect();
        let slope = |i: usize, j: usize| {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(total - 1));
            let (c, d) = (j.saturating_sub(1), (j + 1).min(total - 1));
            let x = (high[j][b] - high[j][a]) / ((b - a) as f64 * step);
            let y = (high[d][i] - high[c][i]) / ((d - c) as f64 * step);
            1.0 / (1.0 + x * x + y * y).sqrt()
        };
        let all = || high.iter().flatten().copied();
        let (least, most) = (
            all().fold(f64::MAX, f64::min),
            all().fold(f64::MIN, f64::max),
        );
        let (floor, sky) = (
            // Deep enough to dig without going through it.
            (base + least.min(0.0) - 1024.0).max(32.0 - EDGE),
            base + most + (self.width / 4.0).clamp(1024.0, 3072.0),
        );
        let ends = [
            self.middle[0] - self.width / 2.0,
            self.middle[0] + self.width / 2.0,
            self.middle[1] - self.width / 2.0,
            self.middle[1] + self.width / 2.0,
            base + most,
            base + least,
        ];
        let room = if self.ready { 32.0 } else { 0.0 };
        if ends.iter().any(|n| n.abs() + room > EDGE)
            || self.ready && (sky + 16.0 > EDGE || floor - 16.0 < -EDGE)
        {
            return Err("That would go past the edge of the map.".into());
        }

        let light = if self.width > 4096.0 { "32" } else { "16" };
        let mut ground = Vec::new();
        for (pj, pi) in (0..many).flat_map(|j| (0..many).map(move |i| (j, i))) {
            let (x, y) = place(pi * PARTS, pj * PARTS);
            let mut b = block(
                [x, y, base - 16.0],
                [x + piece, y + piece, base],
                "tools/toolsnodraw",
                ids,
                line,
            )?;
            let side = b.blocks_mut("side").next().ok_or(crate::GONE)?;
            side.set("material", &self.material);
            side.set("lightmapscale", light);
            for (key, dir) in [("uaxis", [1.0, 0.0, 0.0]), ("vaxis", [0.0, -1.0, 0.0])] {
                let axis = Axis {
                    dir,
                    shift: 0.0,
                    scale: 0.5,
                };
                crate::shape::write_axis(side, key, &axis);
            }
            let mut info = new_piece(POWER, [x, y, base], line);
            // Rows go north from the corner in the south west, see `Terrain::read`.
            let points: Vec<(Vec3, Vec3, f64)> = (0..=PARTS)
                .flat_map(|r| (0..=PARTS).map(move |c| (r, c)))
                .map(|(r, c)| {
                    let (i, j) = (pi * PARTS + c, pj * PARTS + r);
                    let (x, y) = place(i, j);
                    let blend = if self.steep {
                        smooth((0.93 - slope(i, j)) / 0.15)
                    } else {
                        0.0
                    };
                    ([x, y, base], [x, y, base + high[j][i]], blend)
                })
                .collect();
            write_points(&mut info, PARTS + 1, &points, [0.0, 0.0, 1.0], line);
            finish_piece(&mut info, line);
            side.push(info);
            ground.push(b);
        }

        let mut shell = Vec::new();
        if self.ready {
            let (w, e, s, n) = (ends[0], ends[1], ends[2], ends[3]);
            let (f, t) = (floor, sky);
            let sides = [
                ([w - 16.0, s - 16.0, t], [e + 16.0, n + 16.0, t + 16.0]),
                ([w - 16.0, s - 16.0, f], [w, n + 16.0, t]),
                ([e, s - 16.0, f], [e + 16.0, n + 16.0, t]),
                ([w, s - 16.0, f], [e, s, t]),
                ([w, n, f], [e, n + 16.0, t]),
            ];
            for (low, high) in sides {
                shell.push(block(low, high, "tools/toolsskybox", ids, line)?);
            }
            // Sky below as well: at a dug out edge you can look under the land.
            shell.push(block(
                [w - 16.0, s - 16.0, f - 16.0],
                [e + 16.0, n + 16.0, f],
                "tools/toolsskybox",
                ids,
                line,
            )?);
        }
        // Somewhere level that is not far from the middle.
        let mut best = (f64::MAX, 0, 0);
        for j in total / 4..=total * 3 / 4 {
            for i in total / 4..=total * 3 / 4 {
                let away = (i as f64 - total as f64 / 2.0).hypot(j as f64 - total as f64 / 2.0);
                let bad = (1.0 - slope(i, j)) * 40.0 + away / total as f64;
                if bad < best.0 {
                    best = (bad, i, j);
                }
            }
        }
        let (_, i, j) = best;
        // The ground around it can be a bit higher than the point itself.
        let beside = |a: usize, b: usize| high[b.min(total - 1)][a.min(total - 1)];
        let z = [
            (i, j),
            (i + 1, j),
            (i, j + 1),
            (i + 1, j + 1),
            (i.saturating_sub(1), j),
            (i, j.saturating_sub(1)),
        ]
        .map(|(a, b)| beside(a, b))
        .into_iter()
        .fold(f64::MIN, f64::max);
        let (x, y) = place(i, j);
        Ok(Made {
            ground,
            shell,
            start: [x, y, (base + z + 2.0).ceil()],
        })
    }
}

impl Shades {
    fn good(&self) -> bool {
        self.width >= 2
            && self.width <= 1025
            && self.values.len() == self.width * self.width
            && self.values.iter().all(|v| (0.0..=1.0).contains(v))
    }

    fn at(&self, u: f64, v: f64) -> f64 {
        let w = self.width;
        let spot = |n: f64| {
            let n = n.clamp(0.0, 1.0) * (w - 1) as f64;
            let i = (n as usize).min(w - 2);
            (i, n - i as f64)
        };
        let ((i, a), (j, b)) = (spot(u), spot(v));
        let one = |i: usize, j: usize| self.values[j * w + i];
        let row = |j: usize| one(i, j) * (1.0 - a) + one(i + 1, j) * a;
        row(j) * (1.0 - b) + row(j + 1) * b
    }
}

fn block(
    low: Vec3,
    high: Vec3,
    material: &str,
    ids: &mut Ids,
    line: &str,
) -> Result<Block, String> {
    // Top first.
    let ends = [
        (high, [0.0, 0.0, 1.0]),
        (low, [0.0, 0.0, -1.0]),
        (high, [0.0, 1.0, 0.0]),
        (low, [0.0, -1.0, 0.0]),
        (high, [1.0, 0.0, 0.0]),
        (low, [-1.0, 0.0, 0.0]),
    ];
    let flats: Vec<Flat> = ends.map(|(at, n)| Flat::new(at, n, material)).into();
    let block = solid(&flats, ids, line)?;
    block.ok_or(format!(
        "A piece {} wide is too small.",
        number(high[0] - low[0])
    ))
}
