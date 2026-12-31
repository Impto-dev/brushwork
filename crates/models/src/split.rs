//! Cuts a shape into parts without dents. The game can only bump into those, and only builds
//! blocks out of those.

use crate::mesh::Tri;
use rapier3d::math::Vec3 as Point;
use rapier3d::parry::transformation::try_convex_hull;
use scene::math::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The smallest shape without dents around some points.
#[derive(Debug, Clone)]
pub struct Hull {
    pub points: Vec<Vec3>,
    /// Counter-clockwise seen from outside.
    pub sides: Vec<[usize; 3]>,
    /// Which way each flat side faces, and how far along that it is.
    pub flats: Vec<(Vec3, f64)>,
    pub volume: f64,
}

/// More points than this say nothing new about the outside of a shape.
const ENOUGH: usize = 220;

impl Hull {
    pub fn around(points: impl Iterator<Item = Vec3>) -> Option<Hull> {
        let mut seen = HashMap::new();
        for p in points {
            seen.entry(p.map(|n| (n * 256.0).round() as i64))
                .or_insert(p);
        }
        let mut own: Vec<Vec3> = seen.into_values().collect();
        own.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if own.len() > ENOUGH {
            own = outermost(&own);
        }
        // Close to the middle, small numbers are more exact.
        let (low, high) = crate::mesh::bounds(own.iter().copied())?;
        let middle = mul(add(low, high), 0.5);
        let near: Vec<Point> = own
            .iter()
            .map(|p| {
                let p = sub(*p, middle).map(|n| n as f32);
                Point::new(p[0], p[1], p[2])
            })
            .collect();
        let (points, sides) = try_convex_hull(&near).ok()?;
        let points: Vec<Vec3> = points
            .iter()
            .map(|p| add([f64::from(p.x), f64::from(p.y), f64::from(p.z)], middle))
            .collect();
        let sides: Vec<[usize; 3]> = sides.iter().map(|s| s.map(|i| i as usize)).collect();
        let mut out = Hull {
            volume: 0.0,
            flats: Vec::new(),
            points,
            sides,
        };
        for s in &out.sides {
            let [a, b, c] = s.map(|i| out.points[i]);
            let wide = cross(sub(b, a), sub(c, a));
            out.volume += dot(sub(a, middle), wide) / 6.0;
            // Slivers point anywhere.
            let Some(n) = unit(wide).filter(|_| dot(wide, wide) > 1e-6) else {
                continue;
            };
            let d = dot(n, a);
            if !out
                .flats
                .iter()
                .any(|(m, e)| dot(*m, n) > 0.99999 && (e - d).abs() < 0.02)
            {
                out.flats.push((n, d));
            }
        }
        (out.volume > 1e-6 && out.flats.len() > 3).then_some(out)
    }

    /// How far inside this point is. 0 is on the outside.
    fn depth(&self, p: Vec3) -> f64 {
        let each = self.flats.iter().map(|(n, d)| d - dot(*n, p));
        each.fold(f64::MAX, f64::min).max(0.0)
    }
}

/// The points that stick out furthest in many directions.
fn outermost(all: &[Vec3]) -> Vec<Vec3> {
    let mut keep: Vec<usize> = (0..ENOUGH)
        .map(|i| {
            let z = 1.0 - (i as f64 + 0.5) * 2.0 / ENOUGH as f64;
            let (s, c) = (i as f64 * 2.399963).sin_cos();
            let flat = (1.0 - z * z).sqrt();
            let way = [flat * c, flat * s, z];
            let best =
                (0..all.len()).max_by(|a, b| dot(all[*a], way).total_cmp(&dot(all[*b], way)));
            best.unwrap_or(0)
        })
        .collect();
    keep.sort_unstable();
    keep.dedup();
    keep.into_iter().map(|i| all[i]).collect()
}

#[derive(Debug, Clone)]
pub struct Part {
    pub hull: Hull,
    pub tris: Vec<Tri>,
    /// How deep the deepest dent is that was filled up.
    pub dent: f64,
    /// Only air, such as the inside of a room.
    empty: bool,
}

/// Whether a point is inside a closed shape: seen from there, the shape is all around.
fn inside(shape: &[Tri], p: Vec3) -> bool {
    let each = shape.iter().map(|t| {
        let [a, b, c] = t.at.map(|q| sub(q, p));
        let [x, y, z] = [a, b, c].map(|v| dot(v, v).sqrt());
        let flat = x * y * z + dot(a, b) * z + dot(b, c) * x + dot(c, a) * y;
        dot(a, cross(b, c)).atan2(flat) * 2.0
    });
    each.sum::<f64>() / (4.0 * std::f64::consts::PI) > 0.5
}

impl Part {
    /// `whole` is what it was cut from.
    fn new(tris: Vec<Tri>, whole: &[Tri]) -> Option<Part> {
        let hull = Hull::around(tris.iter().flat_map(|t| t.at))?;
        let mut dent: f64 = 0.0;
        for t in &tris {
            let [a, b, c] = t.at;
            let middle = mul(add(add(a, b), c), 1.0 / 3.0);
            for p in [
                a,
                b,
                c,
                middle,
                mix(a, b, 0.5),
                mix(b, c, 0.5),
                mix(c, a, 0.5),
            ] {
                dent = dent.max(hull.depth(p));
            }
        }
        if dent < 0.25 {
            let corners = hull.points.iter().fold([0.0; 3], |a, p| add(a, *p));
            if !inside(whole, mul(corners, 1.0 / hull.points.len() as f64)) {
                return Some(Part {
                    hull,
                    tris,
                    dent: 0.0,
                    empty: true,
                });
            }
        }
        for t in &tris {
            let a = t.at[0];
            // A side that faces inwards is the wall of a hole, even if it lies on the outside.
            if let Some(n) = unit(t.cross()) {
                let on = |(m, d): &(Vec3, f64)| dot(*m, n) < -0.99 && (dot(*m, a) - d).abs() < 0.05;
                if hull.flats.iter().any(on) {
                    dent = dent.max(0.5);
                }
            }
        }
        Some(Part {
            hull,
            tris,
            dent,
            empty: false,
        })
    }
}

type Spot = [i64; 3];

fn spot(p: Vec3) -> Spot {
    p.map(|n| (n * 64.0).round() as i64)
}

/// Pieces that hang together, with whether each is closed.
fn islands(tris: &[Tri]) -> Vec<(Vec<Tri>, bool)> {
    let mut ids: HashMap<Spot, usize> = HashMap::new();
    let mut up: Vec<usize> = Vec::new();
    fn top(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let corners: Vec<[usize; 3]> = tris
        .iter()
        .map(|t| {
            t.at.map(|p| {
                *ids.entry(spot(p)).or_insert_with(|| {
                    up.push(up.len());
                    up.len() - 1
                })
            })
        })
        .collect();
    for c in &corners {
        let a = top(&mut up, c[0]);
        for i in [c[1], c[2]] {
            let b = top(&mut up, i);
            up[b] = a;
        }
    }
    type Edges = HashMap<(usize, usize), i32>;
    let mut groups: Vec<(Vec<Tri>, Edges)> = Vec::new();
    let mut known: HashMap<usize, usize> = HashMap::new();
    for (t, c) in tris.iter().zip(&corners) {
        let g = *known.entry(top(&mut up, c[0])).or_insert_with(|| {
            groups.push(Default::default());
            groups.len() - 1
        });
        for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
            if a != b {
                *groups[g].1.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        groups[g].0.push(t.clone());
    }
    groups
        .into_iter()
        .map(|(t, edges)| (t, edges.values().all(|n| *n == 0)))
        .collect()
}

fn volume(tris: &[Tri]) -> f64 {
    let from = tris.first().map_or([0.0; 3], |t| t.at[0]);
    tris.iter()
        .map(|t| dot(sub(t.at[0], from), t.cross()) / 6.0)
        .sum()
}

fn flipped(t: &Tri) -> Tri {
    let mut t = t.clone();
    t.at.swap(1, 2);
    t.uv.swap(1, 2);
    t.normal.swap(1, 2);
    t.normal = t.normal.map(|n| mul(n, -1.0));
    t
}

/// Closed shapes to cut up. Holes inside a shape come with it, and thin sheets get some depth.
fn solids(tris: &[Tri], thick: f64) -> Vec<Vec<Tri>> {
    let mut whole: Vec<Vec<Tri>> = Vec::new();
    let mut holes = Vec::new();
    for (t, closed) in islands(tris) {
        let size = volume(&t);
        if closed && size.abs() > 1e-6 {
            if size > 0.0 {
                whole.push(t);
            } else {
                holes.push(t);
            }
            continue;
        }
        let hull = Hull::around(t.iter().flat_map(|t| t.at));
        let outside = hull.as_ref().map_or(0.0, |h| {
            let area = |a: Vec3, b: Vec3, c: Vec3| {
                let n = cross(sub(b, a), sub(c, a));
                dot(n, n).sqrt()
            };
            let all: f64 = h
                .sides
                .iter()
                .map(|s| area(h.points[s[0]], h.points[s[1]], h.points[s[2]]))
                .sum();
            t.iter()
                .map(|t| area(t.at[0], t.at[1], t.at[2]))
                .sum::<f64>()
                / all
        });
        let full =
            Part::new(t.clone(), &t).is_some_and(|p| !p.empty && p.dent < 0.25 && outside > 0.7);
        // A box without a bottom is still a box. A single wall is a sheet.
        if full || t.len() > 3000 {
            whole.push(t);
        } else {
            whole.extend(sheets(&t, thick));
        }
    }
    for h in holes {
        let (low, high) = crate::mesh::bounds(h.iter().flat_map(|t| t.at)).unwrap_or_default();
        let around = |w: &&mut Vec<Tri>| {
            let b = crate::mesh::bounds(w.iter().flat_map(|t| t.at)).unwrap_or_default();
            (0..3).all(|i| b.0[i] <= low[i] + 0.01 && b.1[i] >= high[i] - 0.01)
        };
        match whole.iter_mut().find(around) {
            Some(w) => w.extend(h),
            // Nothing around it, so it is a shape that was made inside out.
            None => whole.push(h.iter().map(flipped).collect()),
        }
    }
    whole
}

/// Every flat piece of an open surface, made this thick towards its back.
fn sheets(tris: &[Tri], thick: f64) -> Vec<Vec<Tri>> {
    let mut flats: Vec<(Vec3, f64, Vec<Tri>)> = Vec::new();
    for t in tris {
        let Some(n) = unit(t.cross()) else {
            continue;
        };
        let d = dot(n, t.at[0]);
        let same = |f: &&mut (Vec3, f64, Vec<Tri>)| dot(f.0, n) > 0.999 && (f.1 - d).abs() < 0.1;
        match flats.iter_mut().find(same) {
            Some(f) => f.2.push(t.clone()),
            None => flats.push((n, d, vec![t.clone()])),
        }
    }
    let mut out = Vec::new();
    for (n, _, all) in flats {
        let back = mul(n, -thick);
        for (piece, _) in islands(&all) {
            let mut edges: HashMap<(Spot, Spot), (Vec3, Vec3)> = HashMap::new();
            for t in &piece {
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let (a, b) = (t.at[a], t.at[b]);
                    if edges.remove(&(spot(b), spot(a))).is_none() {
                        edges.insert((spot(a), spot(b)), (a, b));
                    }
                }
            }
            let mut solid = piece.clone();
            solid.extend(piece.iter().map(|t| flipped(&t.map(|p| add(p, back)))));
            let mut edges: Vec<_> = edges.into_iter().collect();
            edges.sort_by_key(|e| e.0);
            for (_, (a, b)) in edges {
                let (c, d) = (add(b, back), add(a, back));
                for at in [[a, d, b], [b, d, c]] {
                    solid.push(Tri {
                        at,
                        ..piece[0].clone()
                    });
                }
            }
            out.push(solid);
        }
    }
    out
}

fn cut(tris: &[Tri], n: Vec3, d: f64) -> [Vec<Tri>; 2] {
    /// This close to the cut counts as on it.
    const ON: f64 = 0.01;
    let mut out = [Vec::new(), Vec::new()];
    for t in tris {
        let away = t.at.map(|p| dot(n, p) - d);
        if away.iter().all(|a| *a <= ON) {
            // A side in the cut itself belongs to the part it closes off.
            let flat = away.iter().all(|a| *a >= -ON);
            out[usize::from(flat && dot(t.cross(), n) < 0.0)].push(t.clone());
            continue;
        }
        if away.iter().all(|a| *a >= -ON) {
            out[1].push(t.clone());
            continue;
        }
        for (side, half) in out.iter_mut().enumerate() {
            let sign = if side == 0 { -1.0 } else { 1.0 };
            let mut kept: Vec<(Vec3, Vec3, [f64; 2])> = Vec::with_capacity(4);
            for i in 0..3 {
                let j = (i + 1) % 3;
                let (a, b) = (away[i] * sign, away[j] * sign);
                if a >= 0.0 {
                    kept.push((t.at[i], t.normal[i], t.uv[i]));
                }
                if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
                    let k = a / (a - b);
                    let uv = [0, 1].map(|c| t.uv[i][c] + (t.uv[j][c] - t.uv[i][c]) * k);
                    kept.push((
                        mix(t.at[i], t.at[j], k),
                        mix(t.normal[i], t.normal[j], k),
                        uv,
                    ));
                }
            }
            for i in 2..kept.len() {
                let three = [kept[0], kept[i - 1], kept[i]];
                half.push(Tri {
                    at: three.map(|c| c.0),
                    normal: three.map(|c| c.1),
                    uv: three.map(|c| c.2),
                    paint: t.paint,
                });
            }
        }
    }
    out
}

/// The cut that leaves the least empty space in both halves.
fn best(part: &Part, whole: &[Tri]) -> Option<[Part; 2]> {
    let mut ways: Vec<(Vec3, f64, f64)> = Vec::new();
    for t in &part.tris {
        let wide = t.cross();
        let size = dot(wide, wide).sqrt();
        let Some(n) = unit(wide) else {
            continue;
        };
        let d = dot(n, t.at[0]);
        // Along the outside there is nothing to cut.
        if part
            .hull
            .flats
            .iter()
            .any(|(m, e)| dot(*m, n).abs() > 0.9999 && (dot(*m, n).signum() * e - d).abs() < 0.05)
        {
            continue;
        }
        let same = |w: &(Vec3, f64, f64)| {
            let k = dot(w.0, n);
            k.abs() > 0.9999 && (w.1 - d * k.signum()).abs() < 0.02
        };
        match ways.iter().position(same) {
            Some(i) => ways[i].2 += size,
            None if ways.len() < 400 => ways.push((n, d, size)),
            None => {}
        }
    }
    ways.sort_by(|a, b| b.2.total_cmp(&a.2));
    ways.truncate(if part.tris.len() > 600 { 14 } else { 40 });
    let (low, high) = crate::mesh::bounds(part.hull.points.iter().copied())?;
    for i in 0..3 {
        let n = [0, 1, 2].map(|k| f64::from(u8::from(k == i)));
        ways.push((n, (low[i] + high[i]) / 2.0, 0.0));
    }
    let mut found: Option<(f64, [Part; 2])> = None;
    for (n, d, size) in ways {
        let [a, b] = cut(&part.tris, n, d);
        let (Some(a), Some(b)) = (Part::new(a, whole), Part::new(b, whole)) else {
            continue;
        };
        // With equal space left, a cut that finishes a part is worth more, then an even one. Cuts
        // that follow no side of the shape are for round things.
        let space = |p: &Part| if p.empty { 0.0 } else { p.hull.volume };
        let clean = [&a, &b].iter().filter(|p| p.dent < 0.05).count() as f64;
        let even = a.hull.volume.min(b.hull.volume) / part.hull.volume;
        let score = (space(&a) + space(&b)) / part.hull.volume - clean * 0.02 - even * 0.01;
        let score = if size > 0.0 { score } else { score + 0.05 };
        if found.as_ref().is_none_or(|f| score < f.0) {
            found = Some((score, [a, b]));
        }
    }
    found.map(|f| f.1)
}

/// The shape around closed triangles, when it has no dents to speak of.
pub fn whole(tris: &[Tri]) -> Option<Hull> {
    let part = Part::new(tris.to_vec(), tris)?;
    (!part.empty && part.dent < 0.05).then_some(part.hull)
}

pub struct Limits {
    /// Dents up to this deep are filled up.
    pub dent: f64,
    pub parts: usize,
    /// Depth for sheets.
    pub thick: f64,
}

/// Cuts everything up, worst part first, until all dents are small or there are enough parts.
pub fn split(tris: &[Tri], limits: &Limits) -> Vec<Part> {
    let end = Instant::now() + Duration::from_secs(12);
    let mut wholes = solids(tris, limits.thick);
    if wholes.len() > limits.parts {
        // Too many loose pieces to keep each, so the small ones go together.
        let size =
            |t: &Vec<Tri>| Hull::around(t.iter().flat_map(|t| t.at)).map_or(0.0, |h| h.volume);
        wholes.sort_by_cached_key(|t| std::cmp::Reverse((size(t) * 1000.0) as u64));
        let rest = wholes.split_off(limits.parts.max(1) - 1);
        wholes.push(rest.into_iter().flatten().collect());
    }
    let parts = wholes.iter().enumerate();
    let mut all: Vec<(usize, Part)> = parts
        .filter_map(|(i, t)| {
            let mut part = Part::new(t.clone(), t)?;
            part.empty = false;
            Some((i, part))
        })
        .collect();
    let mut done = Vec::new();
    while let Some(at) = (0..all.len()).max_by(|a, b| all[*a].1.dent.total_cmp(&all[*b].1.dent)) {
        let (from, part) = all.swap_remove(at);
        let full = done.len() + all.len() + 1 >= limits.parts || Instant::now() > end;
        if part.dent <= limits.dent || full {
            done.push(part);
            continue;
        }
        match best(&part, &wholes[from]) {
            Some(two) => all.extend(two.into_iter().filter(|p| !p.empty).map(|p| (from, p))),
            None => done.push(part),
        }
    }
    done
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A box with its sides facing out.
    pub fn block(low: Vec3, high: Vec3) -> Vec<Tri> {
        let p = |i: usize| [0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] });
        let sides = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let tri = |a, b, c| {
            let at = [p(a), p(b), p(c)];
            let n = unit(cross(sub(at[1], at[0]), sub(at[2], at[0]))).unwrap();
            Tri {
                at,
                normal: [n; 3],
                uv: [[0.0; 2]; 3],
                paint: 0,
            }
        };
        sides
            .iter()
            .flat_map(|s| [tri(s[0], s[1], s[2]), tri(s[0], s[2], s[3])])
            .collect()
    }

    const EXACT: Limits = Limits {
        dent: 0.05,
        parts: 64,
        thick: 2.0,
    };

    fn total(parts: &[Part]) -> f64 {
        parts.iter().map(|p| p.hull.volume).sum()
    }

    #[test]
    fn a_block_stays_one_block() {
        let parts = split(&block([0.0; 3], [64.0, 32.0, 16.0]), &EXACT);
        assert_eq!(parts.len(), 1);
        assert!((total(&parts) - 64.0 * 32.0 * 16.0).abs() < 1.0);
        assert_eq!(parts[0].hull.flats.len(), 6);
    }

    #[test]
    fn a_closed_room_becomes_its_walls() {
        let mut room = block([0.0; 3], [256.0, 256.0, 128.0]);
        room.extend(block([16.0; 3], [240.0, 240.0, 112.0]).iter().map(flipped));
        let parts = split(&room, &EXACT);
        let want = 256.0 * 256.0 * 128.0 - 224.0 * 224.0 * 96.0;
        assert!(
            (total(&parts) - want).abs() < want * 0.001,
            "{} of {want}",
            total(&parts)
        );
        assert!(parts.len() <= 8, "{}", parts.len());
    }

    #[test]
    fn inside_out_blocks_and_open_boxes_work() {
        let inside_out: Vec<Tri> = block([0.0; 3], [8.0; 3]).iter().map(flipped).collect();
        assert_eq!(split(&inside_out, &EXACT).len(), 1);
        let open = &block([0.0; 3], [8.0; 3])[2..];
        let parts = split(open, &EXACT);
        assert_eq!(parts.len(), 1);
        assert!((total(&parts) - 512.0).abs() < 1.0);
    }

    #[test]
    fn a_single_wall_gets_some_depth() {
        let wall: Vec<Tri> = block([0.0; 3], [64.0, 32.0, 16.0])[2..4].to_vec();
        let parts = split(&wall, &EXACT);
        assert_eq!(parts.len(), 1);
        assert!((total(&parts) - 64.0 * 32.0 * 2.0).abs() < 1.0);
    }

    #[test]
    fn there_are_never_too_many_parts() {
        let stairs: Vec<Tri> = (0..40)
            .flat_map(|i| {
                let i = f64::from(i);
                block([i * 9.0, 0.0, 0.0], [i * 9.0 + 8.0, 64.0, i * 8.0 + 8.0])
            })
            .collect();
        assert_eq!(split(&stairs, &EXACT).len(), 40);
        let few = Limits { parts: 10, ..EXACT };
        assert!(split(&stairs, &few).len() <= 10);
    }
}
