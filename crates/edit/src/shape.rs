//! Making and checking brushes. A brush must be a closed shape with no dents.

use scene::brush::{plane, sides, Axis};
use scene::math::*;
use vmf::{Block, Document};

/// Source maps end here.
pub const EDGE: f64 = 16384.0;
/// Thinner shapes get lost when the map is compiled.
const THINNEST: f64 = 0.1;
/// Thinner than this is a rounding error, not a piece of brush.
const NOTHING: f64 = 0.03;
/// Hammer++ stores exact corners here. They are wrong once a brush changes.
const CORNERS: &str = "vertices_plus";

/// Short, exact numbers: `16`, not `16.000000`.
pub fn number(n: f64) -> String {
    let s = format!("{n:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.into()
    }
}

pub fn spaced(v: Vec3) -> String {
    v.map(number).join(" ")
}

/// One flat side of a new brush. The shape is everything behind all of them.
#[derive(Debug, Clone)]
pub struct Flat {
    /// Three points, clockwise seen from outside, as Source wants.
    pub points: [Vec3; 3],
    pub material: String,
    pub u: Axis,
    pub v: Axis,
    pub light: String,
}

impl Flat {
    /// A side through `at` that faces `normal`, with the texture laid flat on the grid.
    pub fn new(at: Vec3, normal: Vec3, material: &str) -> Flat {
        let (right, up) = across(normal);
        // For whole-number results, keep the points on whole numbers when the side is square.
        let points = [
            at,
            add(at, mul(up, 64.0)),
            add(add(at, mul(up, 64.0)), mul(right, 64.0)),
        ];
        let (u, v) = world_axes(normal);
        Flat {
            points,
            material: material.into(),
            u,
            v,
            light: "16".into(),
        }
    }

    pub fn read(side: &Block) -> Option<Flat> {
        let n = scene::math::numbers(&side.get("plane")?);
        let p = |i: usize| -> Option<Vec3> { n.get(i * 3..i * 3 + 3)?.try_into().ok() };
        Some(Flat {
            points: [p(0)?, p(1)?, p(2)?],
            material: side.get("material")?,
            u: Axis::read(side.get("uaxis")),
            v: Axis::read(side.get("vaxis")),
            light: side.get("lightmapscale").unwrap_or("16".into()),
        })
    }

    pub fn normal(&self) -> Option<Vec3> {
        let [a, b, c] = self.points;
        unit(cross(sub(a, b), sub(c, b)))
    }

    pub fn flipped(&self) -> Flat {
        let [a, b, c] = self.points;
        Flat {
            points: [c, b, a],
            ..self.clone()
        }
    }

    pub fn write(&self, side: &mut Block) {
        side.set("plane", &points(self.points));
        side.set("material", &self.material);
        write_axis(side, "uaxis", &self.u);
        write_axis(side, "vaxis", &self.v);
    }
}

pub fn points(p: [Vec3; 3]) -> String {
    p.map(|p| format!("({})", spaced(p))).join(" ")
}

pub fn write_axis(side: &mut Block, key: &str, a: &Axis) {
    let text = format!(
        "[{} {}] {}",
        spaced(a.dir),
        number(a.shift),
        number(a.scale)
    );
    side.set(key, &text);
}

/// Two directions lying in the side. `right`, `up` and the normal make a right-handed set.
pub fn across(normal: Vec3) -> (Vec3, Vec3) {
    let up = if normal[2].abs() > 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = unit(cross(up, normal)).unwrap_or([1.0, 0.0, 0.0]);
    (right, cross(normal, right))
}

/// Textures laid straight along the map's axes, the way Hammer does by default.
pub fn world_axes(normal: Vec3) -> (Axis, Axis) {
    let axis = |dir| Axis {
        dir,
        shift: 0.0,
        scale: 0.25,
    };
    let [x, y, z] = normal.map(f64::abs);
    let (u, v) = if z >= x && z >= y {
        ([1.0, 0.0, 0.0], [0.0, -1.0, 0.0])
    } else if x >= y {
        ([0.0, 1.0, 0.0], [0.0, 0.0, -1.0])
    } else {
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0])
    };
    (axis(u), axis(v))
}

/// Gives new things numbers that are not used in the map yet.
pub struct Ids(u32);

impl Ids {
    pub fn new(map: &Document) -> Ids {
        Ids(map.last_id())
    }

    pub fn next(&mut self) -> String {
        self.0 += 1;
        self.0.to_string()
    }

    /// A copy needs its own numbers, inside and out.
    pub fn renew(&mut self, block: &mut Block) {
        if block.get("id").is_some() {
            block.set("id", &self.next());
        }
        for name in ["solid", "side"] {
            for b in block.blocks_mut(name) {
                self.renew(b);
            }
        }
        for h in block.blocks_mut("hidden") {
            self.renew(h);
        }
    }
}

/// Builds a brush from its sides, leaving out any that do not touch the shape.
/// `None` when nothing solid is left, and an error when what is left is not a usable brush.
pub fn solid(flats: &[Flat], ids: &mut Ids, line: &str) -> Result<Option<Block>, String> {
    let make = |flats: &[&Flat], ids: &mut Ids| {
        let mut solid = Block::new("solid", 1, line);
        solid.set("id", &ids.next());
        for f in flats {
            let mut side = Block::new("side", 2, line);
            side.set("id", &ids.next());
            f.write(&mut side);
            side.set("rotation", "0");
            side.set("lightmapscale", &f.light);
            side.set("smoothing_groups", "0");
            solid.push(side);
        }
        solid
    };
    let mut kept: Vec<&Flat> = Vec::new();
    for f in flats {
        let Some(n) = f.normal() else {
            continue;
        };
        // The same side twice would leave the shape open.
        let same = |k: &&Flat| {
            k.normal().is_some_and(|m| dot(m, n) > 0.99999)
                && dot(n, sub(k.points[0], f.points[0])).abs() < 0.01
        };
        if !kept.iter().any(same) {
            kept.push(f);
        }
    }
    // Only for looking at, so its numbers do not count.
    let trial = make(&kept, &mut Ids(0));
    let used = sides(&trial)
        .into_iter()
        .map(|(_, s)| area(&s.corners) > 0.01);
    let used: Vec<bool> = used.collect();
    let mut at = used.iter();
    kept.retain(|_| *at.next().unwrap());
    let trial = make(&kept, &mut Ids(0));
    let all = sides(&trial);
    let flat = |s: &scene::brush::Side| {
        let points = all.iter().flat_map(|(_, s)| &s.corners);
        let depth = points.map(|p| dot(s.normal, sub(s.corners[0], *p)));
        depth.fold(0.0, f64::max) < NOTHING
    };
    if all.len() < 4 || all.iter().any(|(_, s)| s.corners.is_empty() || flat(s)) {
        return Ok(None);
    }
    check(&trial)?;
    Ok(Some(make(&kept, ids)))
}

fn area(corners: &[Vec3]) -> f64 {
    let mut sum = [0.0; 3];
    for i in 2..corners.len() {
        let (a, b) = (sub(corners[i - 1], corners[0]), sub(corners[i], corners[0]));
        sum = add(sum, cross(a, b));
    }
    dot(sum, sum).sqrt() / 2.0
}

/// The sides of the smallest shape without dents that holds all the points.
pub fn around(points: &[Vec3], material: &str) -> Result<Vec<Flat>, String> {
    const MOST: usize = 64;
    /// Points this close to a side lie on it.
    const ON: f64 = 0.02;
    let mut own: Vec<Vec3> = Vec::new();
    for p in points {
        if !p.iter().all(|n| n.is_finite()) {
            return Err("One of the points is not a number.".into());
        }
        if own.iter().all(|o| dot(sub(*o, *p), sub(*o, *p)) > ON * ON) {
            own.push(*p);
        }
    }
    if own.len() > MOST {
        return Err(format!("One shape can have at most {MOST} corners."));
    }
    let mut found: Vec<(Vec<usize>, Flat)> = Vec::new();
    for a in 0..own.len() {
        for b in a + 1..own.len() {
            for c in b + 1..own.len() {
                let three = [a, b, c];
                if found
                    .iter()
                    .any(|(on, _)| three.iter().all(|i| on.contains(i)))
                {
                    continue;
                }
                let Some(n) = unit(cross(sub(own[b], own[a]), sub(own[c], own[a]))) else {
                    continue;
                };
                let away = |p: &Vec3| dot(n, sub(*p, own[a]));
                let highest = own.iter().map(away).fold(0.0, f64::max);
                let lowest = own.iter().map(away).fold(0.0, f64::min);
                if highest > ON && lowest < -ON {
                    continue;
                }
                if highest <= ON && lowest >= -ON {
                    return Err("All corners lie in one flat sheet.".into());
                }
                let n = if highest > ON { mul(n, -1.0) } else { n };
                let on: Vec<usize> = (0..own.len())
                    .filter(|i| away(&own[*i]).abs() <= ON)
                    .collect();
                // The widest three points describe the side best.
                let mut best = (0.0, [own[a], own[b], own[c]]);
                for (i, p) in on.iter().enumerate() {
                    for (j, q) in on.iter().enumerate().skip(i + 1) {
                        for r in &on[j + 1..] {
                            let three = [own[*p], own[*q], own[*r]];
                            let wide = area(&three);
                            if wide > best.0 {
                                best = (wide, three);
                            }
                        }
                    }
                }
                let mut flat = Flat::new(own[a], n, material);
                flat.points = best.1;
                if flat.normal().is_none_or(|m| dot(m, n) < 0.0) {
                    flat = flat.flipped();
                }
                found.push((on, flat));
            }
        }
    }
    Ok(found.into_iter().map(|(_, f)| f).collect())
}

/// Says what is wrong with a brush, reading it exactly as it is written in the file.
pub fn check(solid: &Block) -> Result<(), &'static str> {
    let all = sides(solid);
    if all.len() < 4 || all.iter().any(|(_, s)| s.corners.len() < 3) {
        return Err("That would fold the brush flat or leave it open.");
    }
    let corners = || all.iter().flat_map(|(_, s)| &s.corners);
    if corners().flatten().any(|n| n.abs() > EDGE + 0.01) {
        return Err("That would go past the edge of the map.");
    }
    for (i, (_, side)) in all.iter().enumerate() {
        let depth = corners().map(|p| dot(side.normal, sub(side.corners[0], *p)));
        if depth.fold(0.0, f64::max) < THINNEST {
            return Err("That would make the brush too thin.");
        }
        let twin = |s: &scene::brush::Side| {
            dot(s.normal, side.normal) > 0.99999
                && dot(side.normal, sub(s.corners[0], side.corners[0])).abs() < 0.01
        };
        if all[i + 1..].iter().any(|(_, s)| twin(s)) {
            return Err("That would put two sides in the same place.");
        }
    }
    // In a closed shape every edge joins exactly two sides.
    let key = |p: Vec3| p.map(|n| (n * 8.0).round() as i64);
    let near = |a: Vec3, b: Vec3| {
        let (a, b) = (key(a), key(b));
        (0..3).all(|i| (a[i] - b[i]).abs() <= 1)
    };
    let edges: Vec<(Vec3, Vec3)> = all
        .iter()
        .flat_map(|(_, s)| {
            let n = s.corners.len();
            (0..n).map(move |i| (s.corners[i], s.corners[(i + 1) % n]))
        })
        .collect();
    let joined = |e: &(Vec3, Vec3)| {
        edges
            .iter()
            .filter(|f| near(e.0, f.1) && near(e.1, f.0))
            .count()
            == 1
    };
    if !edges.iter().all(joined) {
        return Err("That would leave a gap in the brush.");
    }
    Ok(())
}

/// Terrain is tied to its brush's corners, so only simple moves are safe.
pub fn has_terrain(solid: &Block) -> bool {
    solid
        .blocks("side")
        .any(|s| s.blocks("dispinfo").next().is_some())
}

/// Call after moving any side.
pub fn forget_corners(solid: &mut Block) {
    for side in solid.blocks_mut("side") {
        side.children
            .retain(|n| !matches!(n, vmf::Node::Block(b) if b.name() == CORNERS));
    }
}

pub fn flats(solid: &Block) -> Result<Vec<Flat>, String> {
    let all: Option<Vec<Flat>> = solid.blocks("side").map(Flat::read).collect();
    all.filter(|a| a.iter().all(|f| f.normal().is_some()))
        .ok_or("This brush is already damaged.".into())
}

/// Splits a brush in two. Gives the part in front of the cut and the part behind it.
pub fn split(
    flats: &[Flat],
    cut: &Flat,
    ids: &mut Ids,
    line: &str,
) -> Result<(Option<Block>, Option<Block>), String> {
    let with = |f: Flat| [flats, &[f]].concat();
    let front = solid(&with(cut.flipped()), ids, line)?;
    Ok((front, solid(&with(cut.clone()), ids, line)?))
}

/// Corners of one side and the way it faces.
pub fn face(solid: &Block, side: usize) -> Result<(Vec<Vec3>, Vec3), String> {
    let block = solid.blocks("side").nth(side).ok_or("That side is gone.")?;
    let (normal, _) = plane(block).ok_or("This brush is already damaged.")?;
    let corners = sides(solid).swap_remove(side).1.corners;
    if corners.len() < 3 {
        return Err("This brush is already damaged.".into());
    }
    Ok((corners, normal))
}
