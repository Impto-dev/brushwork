//! Shaping and painting terrain. All pieces under the brush are read as one sheet of joined
//! points, so pieces that touch keep touching.

use crate::shape::{number, spaced};
use scene::brush::{sides, Side};
use scene::math::*;
use scene::terrain::Terrain;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use vmf::{Block, Document};

/// What the terrain brush does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    Raise,
    Lower,
    Smooth,
    /// Levels to the height where the stroke began.
    Flatten,
    Rough,
    /// Paints the first of the two textures.
    First,
    Second,
}

/// A brush stroke over terrain.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stroke {
    pub how: How,
    /// Where the brush was, step by step. More in one place does more.
    pub dabs: Vec<Vec3>,
    /// The way the ground faces where the stroke began.
    pub normal: Vec3,
    /// How wide the brush is.
    pub size: f64,
    /// From 0 to 1.
    pub strength: f64,
    /// Points on the outer edge stay where they are.
    #[serde(default)]
    pub edges: bool,
}

/// A path, road or riverbed over terrain.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Path {
    /// The line bends through these.
    pub points: Vec<Vec3>,
    /// How far each point is above the ground.
    #[serde(default)]
    pub lifts: Vec<f64>,
    pub normal: Vec3,
    pub width: f64,
    /// How far the ground beside it bends along.
    pub soft: f64,
    /// How deep it is dug in.
    #[serde(default)]
    pub dig: f64,
    /// Makes the ground level from side to side.
    pub level: bool,
    /// Puts the second texture on it.
    pub paint: bool,
}

/// One piece of terrain and which points of the sheet it uses.
struct Piece {
    key: u32,
    side: usize,
    width: usize,
    flat: Vec<Vec3>,
    nodes: Vec<usize>,
}

struct Node {
    at: Vec3,
    /// The way "up" is for the ground here.
    up: Vec3,
    /// 0 shows the first texture, 1 the second.
    blend: f64,
    near: Vec<usize>,
    edge: bool,
    changed: bool,
}

pub struct Sheet {
    pieces: Vec<Piece>,
    nodes: Vec<Node>,
}

/// How high one dab goes, as part of the size of the brush.
pub const DAB: f64 = 0.045;

const NO_LAND: &str = "There is no terrain here. Make new land first.";

/// Ground and ceilings go straight up and down, so a slope doesn't slide sideways.
fn up(normal: Vec3) -> Vec3 {
    if normal[2].abs() > 0.3 {
        [0.0, 0.0, normal[2].signum()]
    } else {
        normal
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance measured along the ground.
fn across(a: Vec3, b: Vec3, up: Vec3) -> f64 {
    let d = sub(a, b);
    let d = sub(d, mul(up, dot(d, up)));
    dot(d, d).sqrt()
}

/// Two directions along a surface.
fn beside(up: Vec3) -> (Vec3, Vec3) {
    let other = if up[2].abs() > 0.7 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let u = unit(cross(up, other)).unwrap_or([0.0, 1.0, 0.0]);
    (u, cross(up, u))
}

impl Sheet {
    /// `wanted` gets the key and the terrain side of every piece in the world.
    pub fn read(map: &Document, wanted: impl Fn(u32, &Side) -> bool) -> Sheet {
        let mut s = Sheet {
            pieces: Vec::new(),
            nodes: Vec::new(),
        };
        let mut known: HashMap<[i64; 3], usize> = HashMap::new();
        for solid in map.blocks("world").flat_map(|w| w.blocks("solid")) {
            let bent = |b: &Block| b.blocks("dispinfo").next().is_some();
            if !solid.blocks("side").any(bent) {
                continue;
            }
            for (number, (block, side)) in sides(solid).iter().enumerate() {
                let Some(info) = block.blocks("dispinfo").next() else {
                    continue;
                };
                if !wanted(solid.key(), side) {
                    continue;
                }
                let Some(t) = Terrain::read(info, side) else {
                    continue;
                };
                let nodes = t.points.iter().map(|p| {
                    // Off the middle, so rounding can't split two points that are the same.
                    let place = p.position.map(|n| (n * 4.0 + 0.137).round() as i64);
                    *known.entry(place).or_insert_with(|| {
                        s.nodes.push(Node {
                            at: p.position,
                            up: up(side.normal),
                            blend: p.blend,
                            near: Vec::new(),
                            edge: false,
                            changed: false,
                        });
                        s.nodes.len() - 1
                    })
                });
                let nodes = nodes.collect();
                s.pieces.push(Piece {
                    key: solid.key(),
                    side: number,
                    width: t.width,
                    flat: t.points.iter().map(|p| p.flat).collect(),
                    nodes,
                });
            }
        }
        s.join();
        s
    }

    /// Finds which points are neighbours, and which are on the outside.
    fn join(&mut self) {
        let mut used: HashMap<(usize, usize), usize> = HashMap::new();
        for p in &self.pieces {
            let w = p.width;
            for i in 0..w * w {
                let (r, c) = (i / w, i % w);
                for (j, inner) in [
                    (i + 1, r > 0 && r < w - 1 && c + 1 < w),
                    (i + w, c > 0 && c < w - 1 && r + 1 < w),
                ] {
                    if (j == i + 1 && c + 1 == w) || j >= w * w {
                        continue;
                    }
                    let (a, b) = (p.nodes[i], p.nodes[j]);
                    // A line inside a piece has ground on both sides.
                    *used.entry((a.min(b), a.max(b))).or_default() += if inner { 2 } else { 1 };
                }
            }
        }
        for ((a, b), times) in used {
            self.nodes[a].near.push(b);
            self.nodes[b].near.push(a);
            if times == 1 {
                self.nodes[a].edge = true;
                self.nodes[b].edge = true;
            }
        }
        // The order in a hash map is different each time, and adding up in another order rounds
        // differently.
        self.nodes.iter_mut().for_each(|n| n.near.sort_unstable());
    }

    fn raise(&mut self, i: usize, by: f64) {
        let n = &mut self.nodes[i];
        if by.abs() > 1e-6 {
            n.at = add(n.at, mul(n.up, by));
            n.changed = true;
        }
    }

    fn blend(&mut self, i: usize, to: f64) {
        let n = &mut self.nodes[i];
        let to = to.clamp(0.0, 1.0);
        n.changed |= (n.blend - to).abs() > 1e-6;
        n.blend = to;
    }

    fn height(&self, i: usize) -> f64 {
        dot(self.nodes[i].at, self.nodes[i].up)
    }

    fn brush(&mut self, s: &Stroke) {
        let radius = s.size / 2.0;
        let facing = up(s.normal);
        // A brush on a hill must not reach the cave under it.
        let first: Vec<Vec3> = self.nodes.iter().map(|n| n.at).collect();
        let ours: Vec<usize> = (0..self.nodes.len())
            .filter(|i| {
                let n = &self.nodes[*i];
                dot(n.up, facing) > 0.5 && !(s.edges && n.edge)
            })
            .collect();
        // Which points are near a dab, so a long stroke stays quick.
        let (u, v) = beside(facing);
        let cell = |p: Vec3| [u, v].map(|a| (dot(p, a) / radius).floor() as i64);
        let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
        for i in &ours {
            cells.entry(cell(first[*i])).or_default().push(*i);
        }
        let level = dot(s.dabs[0], facing);
        let step = s.size * s.strength * DAB;
        for dab in &s.dabs {
            let mut now: Vec<(usize, f64)> = Vec::new();
            let [a, b] = cell(*dab);
            let around = (a - 1..=a + 1).flat_map(|a| (b - 1..=b + 1).map(move |b| [a, b]));
            for i in around.filter_map(|c| cells.get(&c)).flatten() {
                let n = &self.nodes[*i];
                let d = across(first[*i], *dab, facing) / radius;
                if d >= 1.0 || dot(sub(first[*i], *dab), facing).abs() > s.size * 2.0 {
                    continue;
                }
                let w = (1.0 - d * d).powi(2);
                let h = dot(n.at, n.up);
                let value = match s.how {
                    How::Raise => step * w,
                    How::Lower => -step * w,
                    How::Rough => {
                        let [x, y, z] = mul(first[*i], 1.0 / (s.size / 7.0).clamp(24.0, 160.0));
                        step * w * 1.6 * noise(x + z * 0.31, y + z * 0.77, 5)
                    }
                    How::Flatten => (level - h) * w * s.strength * 0.5,
                    How::Smooth => {
                        let sum: f64 = n.near.iter().map(|j| self.height(*j)).sum();
                        let mean = sum / (n.near.len().max(1)) as f64;
                        (mean - h) * w * (s.strength * 1.2).min(1.0)
                    }
                    How::First => -w * s.strength * 0.5,
                    How::Second => w * s.strength * 0.5,
                };
                now.push((*i, value));
            }
            for (i, value) in now {
                if matches!(s.how, How::First | How::Second) {
                    self.blend(i, self.nodes[i].blend + value);
                } else {
                    self.raise(i, value);
                }
            }
        }
    }

    fn path(&mut self, p: &Path) {
        let facing = up(p.normal);
        let line = curve(p);
        let ours: Vec<usize> = (0..self.nodes.len())
            .filter(|i| dot(self.nodes[*i].up, facing) > 0.5)
            .collect();
        let half = p.width / 2.0;
        // The height of the ground under the line, evened out so the path has no bumps.
        let ground: Vec<f64> = line
            .iter()
            .map(|(at, _)| {
                let mut best = [(f64::MAX, 0.0); 4];
                for i in &ours {
                    let d = across(self.nodes[*i].at, *at, facing);
                    if d < best[3].0 {
                        best[3] = (d, self.height(*i));
                        best.sort_by(|a, b| a.0.total_cmp(&b.0));
                    }
                }
                let all = best.iter().filter(|b| b.0 < f64::MAX);
                let (sum, of) = all.fold((0.0, 0.0), |(s, o), (d, h)| {
                    let w = 1.0 / (d + 1.0);
                    (s + h * w, o + w)
                });
                sum / of.max(1e-9)
            })
            .collect();
        let far = ((p.width + p.soft) / STEP).ceil() as usize;
        let even = |i: usize| {
            // The same number on both sides, or the ends would tilt.
            let k = far.min(i).min(line.len() - 1 - i);
            let part = &ground[i - k..=i + k];
            part.iter().sum::<f64>() / part.len() as f64
        };
        let even: Vec<f64> = (0..line.len()).map(even).collect();
        let first: Vec<Vec3> = self.nodes.iter().map(|n| n.at).collect();
        for i in ours {
            let n = &self.nodes[i];
            let mut best = (f64::MAX, 0.0, 0.0);
            for (k, pair) in line.windows(2).enumerate() {
                let along = sub(pair[1].0, pair[0].0);
                let along = sub(along, mul(facing, dot(along, facing)));
                let long = dot(along, along).max(1e-9);
                let t = (dot(sub(first[i], pair[0].0), along) / long).clamp(0.0, 1.0);
                let d = across(first[i], add(pair[0].0, mul(along, t)), facing);
                if d < best.0 {
                    let part = |a: f64, b: f64| a + (b - a) * t;
                    best = (d, part(even[k], even[k + 1]), part(pair[0].1, pair[1].1));
                }
            }
            let (d, ground, lift) = best;
            let w = 1.0 - smooth((d - half) / p.soft.max(1.0));
            if w <= 0.0 {
                continue;
            }
            let h = dot(n.at, n.up);
            let to = if p.level { ground } else { h } + lift - p.dig;
            let blend = 1.0 - smooth((d - half * 0.8) / (half * 0.5).max(16.0));
            let old = n.blend;
            self.raise(i, (to - h) * w);
            if p.paint && blend > 0.0 {
                self.blend(i, old.max(blend));
            }
        }
    }

    /// Paints everything by how steep it is and how low it lies.
    fn paint_all(&mut self, steep: bool, low: bool) {
        let mut normals = vec![[0.0; 3]; self.nodes.len()];
        for p in &self.pieces {
            for t in scene::terrain::triangles(p.width) {
                let [a, b, c] = t.map(|i| p.nodes[i]);
                let [pa, pb, pc] = [a, b, c].map(|i| self.nodes[i].at);
                let n = cross(sub(pb, pa), sub(pc, pa));
                [a, b, c]
                    .into_iter()
                    .for_each(|i| normals[i] = add(normals[i], n));
            }
        }
        let heights: Vec<f64> = (0..self.nodes.len()).map(|i| self.height(i)).collect();
        let least = heights.iter().copied().fold(f64::MAX, f64::min);
        let most = heights.iter().copied().fold(f64::MIN, f64::max);
        for i in 0..self.nodes.len() {
            let level = unit(normals[i]).map_or(1.0, |n| dot(n, self.nodes[i].up));
            let mut blend: f64 = 0.0;
            if steep {
                blend = blend.max(smooth((0.93 - level) / 0.15));
            }
            if low {
                let part = (heights[i] - least) / (most - least).max(1.0);
                blend = blend.max(1.0 - smooth((part - 0.12) / 0.15));
            }
            self.blend(i, blend);
        }
    }

    /// Writes what changed. Gives back the pieces that did.
    fn write(&self, map: &mut Document) -> Result<Vec<u32>, String> {
        let mut out = HashSet::new();
        for p in &self.pieces {
            if !p.nodes.iter().any(|n| self.nodes[*n].changed) {
                continue;
            }
            let points: Vec<(Vec3, Vec3, f64)> = p
                .flat
                .iter()
                .zip(&p.nodes)
                .map(|(flat, n)| (*flat, self.nodes[*n].at, self.nodes[*n].blend))
                .collect();
            if points.iter().any(|(_, at, _)| {
                at.iter()
                    .any(|n| !n.is_finite() || n.abs() > crate::shape::EDGE)
            }) {
                return Err("That would go past the edge of the map.".into());
            }
            let line = map.line();
            let solid = map.find_mut(p.key).ok_or(crate::GONE)?;
            let side = solid.blocks_mut("side").nth(p.side).ok_or(crate::GONE)?;
            let up = self.nodes[p.nodes[0]].up;
            let info = side.blocks_mut("dispinfo").next().ok_or(crate::GONE)?;
            write_points(info, p.width, &points, up, line);
            out.insert(p.key);
        }
        Ok(out.into_iter().collect())
    }
}

/// Fills in the lists of one piece: where each point is, bent and flat, and its blend.
pub fn write_points(
    info: &mut Block,
    width: usize,
    points: &[(Vec3, Vec3, f64)],
    up: Vec3,
    line: &str,
) {
    // Everything goes in the distances, so what else moved the points must go.
    if info.get("elevation").is_some() {
        info.set("elevation", "0");
    }
    let bend = |(flat, at, _): &(Vec3, Vec3, f64)| {
        let d = sub(*at, *flat);
        let far = (dot(d, d).sqrt() * 1000.0).round() / 1000.0;
        match unit(d).filter(|_| far > 0.0) {
            Some(n) => (n, far),
            None => (up, 0.0),
        }
    };
    let each = |f: &dyn Fn(&(Vec3, Vec3, f64)) -> String| -> Vec<String> {
        let rows = points.chunks(width);
        rows.map(|r| r.iter().map(f).collect::<Vec<_>>().join(" "))
            .collect()
    };
    let slopes = |r: usize| -> Vec<f64> {
        let all = scene::terrain::triangles(width);
        let row = &all[r * (width - 1) * 2..(r + 1) * (width - 1) * 2];
        let slope = |t: &[usize; 3]| {
            let [a, b, c] = t.map(|i| points[i].1);
            unit(cross(sub(b, a), sub(c, a))).map_or(1.0, |n| dot(n, up).max(n[2]))
        };
        row.iter().map(slope).collect()
    };
    // Hammer notes for every triangle whether players can walk on it (1) and build on it (8).
    let tag = |s: f64| if s >= 0.8 { "9" } else { "1" }.to_string();
    let tag = |s: f64| if s >= 0.7 { tag(s) } else { "0".into() };
    let tags = (0..width - 1).map(|r| slopes(r).into_iter().map(tag).collect::<Vec<_>>().join(" "));
    let lists = [
        ("normals", each(&|p| spaced(bend(p).0))),
        ("distances", each(&|p| number(bend(p).1))),
        ("offsets", each(&|_| "0 0 0".into())),
        (
            "alphas",
            each(&|p| number((p.2 * 255.0 * 10.0).round() / 10.0)),
        ),
        ("triangle_tags", tags.collect()),
    ];
    for (name, rows) in lists {
        if info.blocks(name).next().is_none() {
            info.push(Block::new(name, 4, line));
        }
        let block = info.blocks_mut(name).next().expect("it was just added");
        for (i, row) in rows.iter().enumerate() {
            block.set(&format!("row{i}"), row);
        }
    }
}

/// The start of a new piece. Points still have to be written.
pub fn new_piece(power: u32, start: Vec3, line: &str) -> Block {
    let mut info = Block::new("dispinfo", 3, line);
    info.set("power", &power.to_string());
    info.set("startposition", &format!("[{}]", spaced(start)));
    info.set("elevation", "0");
    info.set("subdiv", "0");
    info
}

/// Hammer writes this at the end of every piece.
pub fn finish_piece(info: &mut Block, line: &str) {
    let mut allowed = Block::new("allowed_verts", 4, line);
    allowed.set("10", &["-1"; 10].join(" "));
    info.push(allowed);
}

/// Bumps from -1 to 1 that are the same every time.
pub fn noise(x: f64, y: f64, seed: u32) -> f64 {
    let at = |i: f64, j: f64| {
        let mut h = (i as i64 as u32).wrapping_mul(0x9E37_79B1)
            ^ (j as i64 as u32).wrapping_mul(0x85EB_CA6B)
            ^ seed.wrapping_mul(0xC2B2_AE35);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        f64::from(h ^ (h >> 15)) / f64::from(u32::MAX) * 2.0 - 1.0
    };
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (smooth(x - i), smooth(y - j));
    let top = at(i, j) * (1.0 - u) + at(i + 1.0, j) * u;
    let low = at(i, j + 1.0) * (1.0 - u) + at(i + 1.0, j + 1.0) * u;
    top * (1.0 - v) + low * v
}

/// Distance between two spots of a path.
const STEP: f64 = 24.0;

/// A line that bends through every point, with how high it is above the ground.
fn curve(p: &Path) -> Vec<(Vec3, f64)> {
    let lift = |i: usize| p.lifts.get(i).copied().unwrap_or(0.0);
    let last = p.points.len() - 1;
    let mut out = Vec::new();
    for i in 0..last {
        let at = |k: isize| p.points[(i as isize + k).clamp(0, last as isize) as usize];
        let (a, b, c, d) = (at(-1), at(0), at(1), at(2));
        let long = dot(sub(c, b), sub(c, b)).sqrt();
        let steps = (long / STEP).ceil().clamp(1.0, 400.0);
        for s in 0..steps as usize {
            let t = s as f64 / steps;
            let one = |n: usize| {
                let (a, b, c, d) = (a[n], b[n], c[n], d[n]);
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            out.push((
                [0, 1, 2].map(one),
                lift(i) + (lift(i + 1) - lift(i)) * smooth(t),
            ));
        }
    }
    out.push((p.points[last], lift(last)));
    out
}

/// Whether a side comes within `reach` of any of the points, seen from above.
fn near(side: &Side, points: &[Vec3], reach: f64) -> bool {
    let up = up(side.normal);
    let flat = |p: Vec3| sub(p, mul(up, dot(p, up)));
    let ends = |all: &mut dyn Iterator<Item = Vec3>| {
        all.fold(([f64::MAX; 3], [f64::MIN; 3]), |(l, h), p| {
            (
                [0, 1, 2].map(|n| l[n].min(p[n])),
                [0, 1, 2].map(|n| h[n].max(p[n])),
            )
        })
    };
    let (low, high) = ends(&mut side.corners.iter().map(|c| flat(*c)));
    let (from, to) = ends(&mut points.iter().map(|p| flat(*p)));
    (0..3).all(|n| from[n] - reach <= high[n] && to[n] + reach >= low[n])
}

fn good(points: &[Vec3]) -> bool {
    points
        .iter()
        .flatten()
        .all(|n| n.is_finite() && n.abs() < 1e6)
}

pub fn sculpt(map: &mut Document, s: &Stroke) -> Result<Vec<u32>, String> {
    if s.dabs.is_empty() || !good(&s.dabs) || !good(&[s.normal]) {
        return Err("The brush needs a place to work.".into());
    }
    let s = Stroke {
        size: s.size.clamp(8.0, 8192.0),
        strength: s.strength.clamp(0.0, 1.0),
        ..s.clone()
    };
    // Pieces just outside the brush are read too: smoothing looks at them.
    let mut sheet = Sheet::read(map, |_, side| near(side, &s.dabs, s.size));
    if sheet.pieces.is_empty() {
        return Err(NO_LAND.into());
    }
    sheet.brush(&s);
    sheet.write(map)
}

pub fn path(map: &mut Document, p: &Path) -> Result<Vec<u32>, String> {
    if p.points.len() < 2 || !good(&p.points) || !good(&[p.normal]) {
        return Err("A path needs at least two points.".into());
    }
    if p.points.len() > 200 || p.lifts.iter().any(|l| !l.is_finite()) {
        return Err("This path has too many points.".into());
    }
    let p = Path {
        width: p.width.clamp(16.0, 2048.0),
        soft: p.soft.clamp(0.0, 4096.0),
        ..p.clone()
    };
    // The line bends a bit outside of its points.
    let line: Vec<Vec3> = curve(&p).iter().map(|c| c.0).collect();
    let mut sheet = Sheet::read(map, |_, side| near(side, &line, p.width + p.soft));
    if sheet.pieces.is_empty() {
        return Err(NO_LAND.into());
    }
    sheet.path(&p);
    sheet.write(map)
}

pub fn paint(map: &mut Document, keys: &[u32], steep: bool, low: bool) -> Result<Vec<u32>, String> {
    let keys: HashSet<u32> = keys.iter().copied().collect();
    let mut sheet = Sheet::read(map, |key, side| {
        keys.contains(&key) || keys.is_empty() && side.normal[2] > 0.3
    });
    if sheet.pieces.is_empty() {
        return Err(NO_LAND.into());
    }
    sheet.paint_all(steep, low);
    sheet.write(map)
}

/// Turns flat sides into terrain, still flat.
pub fn bend(solid: &mut Block, side: usize, line: &str) -> Result<(), String> {
    const POWER: u32 = 3;
    const WIDTH: usize = (1 << POWER) + 1;
    let all = sides(solid);
    let (block, found) = all.get(side).ok_or(crate::GONE)?;
    if block.blocks("dispinfo").next().is_some() {
        return Err("This is terrain already.".into());
    }
    if found.corners.len() != 4 {
        return Err("Only sides with four corners can become terrain.".into());
    }
    let info = new_piece(POWER, found.corners[0], line);
    let normal = found.normal;
    let t = Terrain::read(&info, found).ok_or("This side can't become terrain.")?;
    let points: Vec<(Vec3, Vec3, f64)> = t.points.iter().map(|p| (p.flat, p.flat, 0.0)).collect();
    let mut info = info;
    write_points(&mut info, WIDTH, &points, up(normal), line);
    finish_piece(&mut info, line);
    let side = solid.blocks_mut("side").nth(side).ok_or(crate::GONE)?;
    side.push(info);
    Ok(())
}
