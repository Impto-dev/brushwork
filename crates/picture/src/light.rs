//! A quick guess at the light in the map: every lamp, with shadows, and a little everywhere
//! for light that bounces. Average brightness in a plain room is close to what the game's
//! compiler makes, for lamps that fade, that don't, and that name a half distance.

use crate::draw::{threads, Camera, Canvas, NOTHING};
use scene::{math::*, Item, Scene};
use std::thread;

enum Kind {
    Lamp,
    /// Direction, and how wide the bright part and all of it are, as cosines.
    Spot(Vec3, f64, f64),
    Sun(Vec3),
}

pub struct Light {
    kind: Kind,
    at: Vec3,
    /// 1 shows a texture as it is.
    color: [f64; 3],
    /// Light from the sky, for the sun.
    sky: [f64; 3],
    /// How it fades: constant, with distance, with distance squared.
    fade: [f64; 3],
}

/// Red, green, blue and strength, as the compiler reads them.
fn color(text: &str) -> [f64; 3] {
    let n = numbers(text);
    let at = |i: usize| n.get(i).copied().unwrap_or(255.0).max(0.0);
    let strength = if n.len() > 3 { at(3) } else { 255.0 };
    [0, 1, 2].map(|i| (at(i) / 255.0).powf(2.2) * strength / 255.0)
}

impl Light {
    /// `off` also reads lamps that start switched off.
    pub fn read(i: &Item, off: bool) -> Option<Light> {
        let get = |key: &str| {
            let found = i.values.iter().find(|(k, _)| k.eq_ignore_ascii_case(key));
            found.map(|(_, v)| v.as_str())
        };
        let number = |key: &str| get(key).and_then(|v| v.trim().parse::<f64>().ok());
        let class = i.label.to_lowercase();
        // Some start switched off.
        let dark = number("spawnflags").unwrap_or(0.0) as i64 & 1 == 1 && !i.name.is_empty();
        if dark && !off {
            return None;
        }
        let way = || {
            let pitch = number("pitch").filter(|p| *p != 0.0).unwrap_or(i.angles[0]);
            let (pitch, yaw) = (pitch.to_radians(), i.angles[1].to_radians());
            [
                yaw.cos() * pitch.cos(),
                yaw.sin() * pitch.cos(),
                pitch.sin(),
            ]
        };
        let kind = match class.as_str() {
            "light" | "light_dynamic" => Kind::Lamp,
            "light_spot" => {
                let wide = |key: &str, or: f64| number(key).unwrap_or(or).to_radians().cos();
                Kind::Spot(way(), wide("_inner_cone", 30.0), wide("_cone", 45.0))
            }
            "light_environment" => Kind::Sun(way()),
            _ => return None,
        };
        let mut fade = ["_constant_attn", "_linear_attn", "_quadratic_attn"]
            .map(|k| number(k).unwrap_or(0.0).max(0.0));
        let half = number("_fifty_percent_distance").filter(|d| *d > 0.0);
        if let Some(half) = half {
            fade = [1.0, 0.0, 1.0 / (half * half)];
        } else {
            if fade == [0.0; 3] {
                // A lamp that says nothing shines just as strong at any distance.
                fade[0] = 1.0;
            }
            // The strength is what arrives at 100 units.
            let near = fade[0] + fade[1] * 100.0 + fade[2] * 10_000.0;
            fade = fade.map(|f| f / near);
        }
        Some(Light {
            kind,
            at: i.origin?,
            color: color(get("_light").unwrap_or("255 255 255 200")),
            sky: get("_ambient").map(color).unwrap_or_default(),
            fade,
        })
    }
}

/// Boxes in boxes, to find quickly what is in the way of a line.
pub struct Blockers {
    nodes: Vec<Node>,
    shapes: Vec<Shape>,
}

/// A triangle light cannot go through.
pub struct Shape {
    points: [Vec3; 3],
    item: u32,
    kind: Side,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    /// Part of a brush, which is solid behind it.
    Brush,
    Prop,
    /// Where the map ends and the sun comes from.
    Sky,
}

impl Shape {
    /// `normal` points away from what is solid.
    pub fn new(mut points: [Vec3; 3], normal: Vec3, item: u32, kind: Side) -> Shape {
        if dot(facing(points), normal) < 0.0 {
            points.swap(1, 2);
        }
        Shape { points, item, kind }
    }
}

struct Node {
    low: Vec3,
    high: Vec3,
    /// The first shape and how many, or the second child and 0. The first child comes right after.
    first: usize,
    count: usize,
}

impl Blockers {
    pub fn new(mut shapes: Vec<Shape>) -> Blockers {
        let mut nodes = Vec::new();
        let count = shapes.len();
        if count > 0 {
            split(&mut shapes, 0, &mut nodes);
        }
        Blockers { nodes, shapes }
    }

    /// Whether something is in the way. A thing does not get in its own way.
    fn blocked(&self, from: Vec3, to: Vec3, me: u32) -> bool {
        let ray = sub(to, from);
        let mut found = false;
        self.along(from, ray, |shapes| {
            let hit = |s: &Shape| s.item != me && crosses(&s.points, from, ray).is_some();
            found = shapes.iter().any(hit);
            !found
        });
        found
    }

    /// Whether the sky is the first thing in this direction. A map with a hole has none there.
    fn open(&self, from: Vec3, way: Vec3, me: u32) -> bool {
        let ray = mul(way, FAR);
        let (mut near, mut open) = (1.0, true);
        self.along(from, ray, |shapes| {
            for s in shapes.iter().filter(|s| s.item != me) {
                if let Some(at) = crosses(&s.points, from, ray).filter(|at| *at < near) {
                    (near, open) = (at, s.kind == Side::Sky);
                }
            }
            true
        });
        open
    }

    /// Whether a point is inside a brush: the first thing in any direction is then the back of
    /// a side.
    pub fn buried(&self, from: Vec3, way: Vec3, me: u32) -> bool {
        let ray = mul(way, FAR);
        let (mut near, mut back) = (1.0, false);
        self.along(from, ray, |shapes| {
            for s in shapes
                .iter()
                .filter(|s| s.kind != Side::Prop && s.item != me)
            {
                if let Some(at) = crosses(&s.points, from, ray).filter(|at| *at < near) {
                    (near, back) = (at, dot(facing(s.points), ray) > 0.0);
                }
            }
            true
        });
        back
    }

    /// Shows `see` the shapes near a line, until that has seen enough.
    fn along(&self, from: Vec3, ray: Vec3, mut see: impl FnMut(&[Shape]) -> bool) {
        let over = ray.map(|n| 1.0 / if n.abs() < 1e-9 { 1e-9 } else { n });
        let mut next = vec![0];
        while let Some(i) = next.pop() {
            let Some(node) = self.nodes.get(i) else {
                continue;
            };
            let (mut start, mut end) = (0.0f64, 1.0f64);
            for n in 0..3 {
                let (a, b) = (
                    (node.low[n] - from[n]) * over[n],
                    (node.high[n] - from[n]) * over[n],
                );
                start = start.max(a.min(b));
                end = end.min(a.max(b));
            }
            if start > end {
                continue;
            }
            if node.count == 0 {
                next.extend([i + 1, node.first]);
                continue;
            }
            let shapes = &self.shapes[node.first..node.first + node.count];
            if !see(shapes) {
                return;
            }
        }
    }
}

fn split(shapes: &mut [Shape], first: usize, nodes: &mut Vec<Node>) {
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in shapes.iter().flat_map(|s| s.points) {
        for n in 0..3 {
            low[n] = low[n].min(p[n] - 0.01);
            high[n] = high[n].max(p[n] + 0.01);
        }
    }
    let me = nodes.len();
    let small = shapes.len() <= 6;
    nodes.push(Node {
        low,
        high,
        first,
        count: if small { shapes.len() } else { 0 },
    });
    if small {
        return;
    }
    let size = sub(high, low);
    let axis = (0..3)
        .max_by(|a, b| size[*a].total_cmp(&size[*b]))
        .unwrap_or(0);
    let middle = |s: &Shape| s.points.iter().map(|p| p[axis]).sum::<f64>();
    let half = shapes.len() / 2;
    shapes.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    let (a, b) = shapes.split_at_mut(half);
    split(a, first, nodes);
    nodes[me].first = nodes.len();
    split(b, first + half, nodes);
}

/// Which way a triangle faces.
fn facing(p: [Vec3; 3]) -> Vec3 {
    cross(sub(p[1], p[0]), sub(p[2], p[0]))
}

/// How far along the line, from 0 to 1.
fn crosses(s: &[Vec3; 3], from: Vec3, ray: Vec3) -> Option<f64> {
    let (e1, e2) = (sub(s[1], s[0]), sub(s[2], s[0]));
    let p = cross(ray, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-9 {
        return None;
    }
    let t = sub(from, s[0]);
    let u = dot(t, p) / det;
    let q = cross(t, e1);
    let v = dot(ray, q) / det;
    let at = dot(e2, q) / det;
    let long = dot(ray, ray).sqrt();
    let hit = u >= 0.0 && v >= 0.0 && u + v <= 1.0;
    (hit && at > 0.05 / long && at < 1.0 - 0.05 / long).then_some(at)
}

const FAR: f64 = 50_000.0;
/// Light that bounced off other things reaches places no lamp shines on.
const BOUNCE: f64 = 0.11;
/// Rays that look for the sky.
const UP: [Vec3; 5] = [
    [0.0, 0.0, 1.0],
    [0.7, 0.0, 0.7],
    [-0.7, 0.0, 0.7],
    [0.0, 0.7, 0.7],
    [0.0, -0.7, 0.7],
];

/// All the light in a map.
pub struct Lamps {
    pub all: Vec<Light>,
    /// Without them lamps shine through walls. The sun never does, or it would light every room.
    shadows: bool,
}

impl Lamps {
    pub fn read(scene: &Scene, shadows: bool, off: bool) -> Lamps {
        // A lamp you only hid from view still shines in the game.
        let shown = scene.items.iter().filter(|i| !i.skipped);
        let all = shown.filter_map(|i| Light::read(i, off)).collect();
        Lamps { all, shadows }
    }

    /// What arrives at a point that faces `n`. The thing it is part of does not block it.
    pub fn at(&self, walls: &Blockers, p: Vec3, n: Vec3, me: u32) -> [f64; 3] {
        let mut sum = [0.0; 3];
        let mut give = |c: [f64; 3], k: f64| (0..3).for_each(|i| sum[i] += c[i] * k);
        let start = add(p, mul(n, 0.5));
        for l in &self.all {
            if let Kind::Sun(way) = l.kind {
                let facing = -dot(n, way);
                if facing > 0.0 && walls.open(start, mul(way, -1.0), me) {
                    give(l.color, facing);
                }
                let open = UP
                    .iter()
                    .filter(|u| dot(**u, n) > 0.0 && walls.open(start, **u, me));
                give(l.sky, open.count() as f64 / UP.len() as f64);
                continue;
            }
            let to = sub(l.at, p);
            let far = dot(to, to).sqrt().max(1.0);
            let strong = 1.0 / (l.fade[0] + l.fade[1] * far + l.fade[2] * far * far).max(1e-6);
            if l.color.iter().all(|c| c * strong < 0.002) {
                continue;
            }
            let to_light = mul(to, 1.0 / far);
            let part = match l.kind {
                Kind::Spot(way, inner, outer) => {
                    let c = -dot(to_light, way);
                    ((c - outer) / (inner - outer).max(1e-3)).clamp(0.0, 1.0)
                }
                _ => 1.0,
            };
            give(l.color, strong.min(2.0) * BOUNCE);
            let facing = dot(n, to_light) * part;
            if facing > 0.0 && !(self.shadows && walls.blocked(start, l.at, me)) {
                give(l.color, facing * strong);
            }
        }
        sum
    }
}

/// Lights the picture. `block` pixels share one answer, because this is slow.
pub fn shine(canvas: &mut Canvas, camera: &Camera, lamps: &Lamps, walls: &Blockers) {
    const BLOCK: usize = 2;
    let (width, height) = (canvas.width, canvas.height);
    let rows = height.div_ceil(threads() * 4).next_multiple_of(BLOCK);
    let (depth, item, normal) = (&canvas.depth, &canvas.item, &canvas.normal);
    let work = canvas.color.chunks_mut(rows * width).enumerate();
    let work = std::sync::Mutex::new(work);
    let strip = |n: usize, color: &mut [[f32; 3]]| {
        let from = n * rows;
        for y in (0..color.len() / width).step_by(BLOCK) {
            for x in (0..width).step_by(BLOCK) {
                let mut last: Option<(u32, [f32; 3], [f64; 3])> = None;
                for i in 0..BLOCK * BLOCK {
                    let (x, y) = (x + i % BLOCK, y + i / BLOCK);
                    let all = (y + from) * width + x;
                    if x >= width || y * width >= color.len() || item[all] == NOTHING {
                        continue;
                    }
                    let n = normal[all];
                    // The inside of a cut wall.
                    let Some(way) = unit(n.map(f64::from)) else {
                        continue;
                    };
                    let known = last.filter(|l| (l.0, l.1) == (item[all], n)).map(|l| l.2);
                    let light = known.unwrap_or_else(|| {
                        let p = camera.place(x as f64 + 0.5, (y + from) as f64 + 0.5, depth[all]);
                        lamps.at(walls, p, way, NOTHING)
                    });
                    last = Some((item[all], n, light));
                    for (c, l) in color[y * width + x].iter_mut().zip(light) {
                        *c *= l.powf(1.0 / 2.2) as f32;
                    }
                }
            }
        }
    };
    thread::scope(|scope| {
        for _ in 0..threads() {
            scope.spawn(|| loop {
                let next = work.lock().unwrap_or_else(|e| e.into_inner()).next();
                let Some((n, color)) = next else {
                    break;
                };
                strip(n, color);
            });
        }
    });
}
