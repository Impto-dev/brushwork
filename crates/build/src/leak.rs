//! Finds holes in the outer walls before a build.
//!
//! It works like the game's compiler: the space is cut along the sides of the walls until each
//! piece is either all wall or all air. When air with a thing in it is connected to the emptiness
//! around the map, the map leaks. After that it looks for what would close the way out, and only
//! suggests what it has tried.

pub mod spots;

use content::vmt::Material;
use scene::brush::{self, clip};
use scene::math::*;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::time::{Duration, Instant};
use vmf::{Block, Document};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// There is a gap between walls.
    Gap,
    /// Something is there, but the game looks through it, such as detail or terrain.
    Soft,
    /// These are not in a closed room at all.
    Outside,
    /// Everything there is stands inside a wall.
    Stuck,
}

/// A block that closes a gap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fill {
    pub low: Vec3,
    pub high: Vec3,
    pub material: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hole {
    pub kind: Kind,
    /// The wall next to the gap, what does not close the map, or what is outside.
    pub keys: Vec<u32>,
    /// What kind of thing `keys` are.
    pub class: String,
    /// From something inside to the outside.
    pub way: Vec<Vec3>,
    pub fill: Option<Fill>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Leaks {
    /// There are walls and things in the map. Without both there is nothing to keep in.
    pub ready: bool,
    pub holes: Vec<Hole>,
    /// There may be more, but looking for them took too long.
    pub more: bool,
}

/// The compiler leaves this much air around a map.
const AROUND: f64 = 24.0;
/// Space is cut into blocks of this size first, so far away walls don't cut each other.
const CELL: f64 = 1024.0;
const NEAR: f64 = 0.05;
/// More holes than this are not worth listing at once.
const MOST: usize = 8;
const LONGEST: Duration = Duration::from_secs(4);

type Plane = (Vec3, f64);

#[derive(Debug, Clone)]
struct Wall {
    key: u32,
    /// Its entity, when it is not part of the world.
    owner: Option<(u32, String)>,
    planes: Vec<Plane>,
    low: Vec3,
    high: Vec3,
    material: String,
}

struct Thing {
    key: u32,
    class: String,
    at: Vec3,
}

struct Map {
    walls: Vec<Wall>,
    /// What does not close a map.
    soft: Vec<Wall>,
    things: Vec<Thing>,
}

fn wall(s: &Block, owner: Option<(u32, String)>) -> Option<(Wall, bool)> {
    let all = brush::sides(s);
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    let mut planes = Vec::new();
    let mut land = false;
    let mut names: Vec<(&str, f64)> = Vec::new();
    for (b, side) in &all {
        land |= b.blocks("dispinfo").next().is_some();
        if side.corners.is_empty() {
            continue;
        }
        planes.push(brush::plane(b)?);
        for p in &side.corners {
            for i in 0..3 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        // A block that closes a gap should look like the wall, not like its hidden sides.
        let size = area(&side.corners)
            * if side.material.starts_with("tools/") {
                1e-3
            } else {
                1.0
            };
        match names.iter_mut().find(|n| n.0 == side.material) {
            Some(n) => n.1 += size,
            None => names.push((&side.material, size)),
        }
    }
    if planes.len() < 4 {
        return None;
    }
    let main = names.iter().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
    let w = Wall {
        key: s.key(),
        owner,
        planes,
        low,
        high,
        material: main.into(),
    };
    Some((w, land))
}

fn area(p: &[Vec3]) -> f64 {
    let sum = (2..p.len()).fold([0.0; 3], |sum, i| {
        add(sum, cross(sub(p[i - 1], p[0]), sub(p[i], p[0])))
    });
    dot(sum, sum).sqrt() / 2.0
}

fn read(map: &Document, see_through: &dyn Fn(&str) -> bool) -> Map {
    let mut out = Map {
        walls: Vec::new(),
        soft: Vec::new(),
        things: Vec::new(),
    };
    let mut known: HashMap<String, bool> = HashMap::new();
    // Whether the game looks through it, and whether it is a clip or the like, which is no wall
    // in anybody's eyes.
    let mut clear = |s: &Block| {
        let mut found = (false, false);
        for (_, side) in brush::sides(s) {
            let m = side.material;
            let tool = m.starts_with("tools/");
            if *known.entry(m).or_insert_with_key(|m| see_through(m)) {
                found = (true, found.1 | tool);
            }
        }
        found
    };
    for s in map.blocks("world").flat_map(|w| w.blocks("solid")) {
        let Some((w, land)) = wall(s, None) else {
            continue;
        };
        match clear(s) {
            _ if land => out.soft.push(w),
            (false, _) => out.walls.push(w),
            (true, false) => out.soft.push(w),
            (true, true) => {}
        }
    }
    for e in map.blocks("entity") {
        let class = e.get("classname").unwrap_or_default().to_lowercase();
        // Nobody expects a trigger to close anything.
        if !class.starts_with("trigger_") {
            for s in e.blocks("solid").filter(|s| !clear(s).1) {
                out.soft
                    .extend(wall(s, Some((e.key(), class.clone()))).map(|w| w.0));
            }
        }
        // Those that melt into the map have no place of their own, and the compiler takes some
        // others away before it looks.
        if matches!(
            class.as_str(),
            "func_detail"
                | "func_viscluster"
                | "func_ladder"
                | "func_areaportal"
                | "env_cubemap"
                | "info_overlay"
                | "info_no_dynamic_shadow"
        ) {
            continue;
        }
        let at = vec3(&e.get("origin").unwrap_or_default());
        if let Some(at) = at.filter(|p| *p != [0.0; 3]) {
            out.things.push(Thing {
                key: e.key(),
                class,
                // So things on the floor are not in it.
                at: [at[0], at[1], at[2] + 1.0],
            });
        }
    }
    out
}

// Cutting space

#[derive(Clone)]
struct Face {
    plane: Plane,
    shape: Vec<Vec3>,
    /// The space was cut along it already.
    used: bool,
}

/// What is left of a wall in one part of the space.
#[derive(Clone)]
struct Piece {
    faces: Vec<Face>,
}

enum Node {
    Cut {
        plane: Plane,
        front: usize,
        back: usize,
    },
    Air,
    Wall,
}

impl Piece {
    fn new(w: &Wall) -> Piece {
        let faces = w.planes.iter().enumerate().filter_map(|(i, p)| {
            let mut shape = square(*p, w.low, w.high);
            for (j, (n, d)) in w.planes.iter().enumerate() {
                if i != j {
                    shape = clip(&shape, *n, *d);
                }
            }
            (shape.len() > 2).then_some(Face {
                plane: *p,
                shape,
                used: false,
            })
        });
        Piece {
            faces: faces.collect(),
        }
    }

    /// How far it reaches to both sides of a plane.
    fn reach(&self, (n, d): Plane) -> (f64, f64) {
        let points = self.faces.iter().flat_map(|f| &f.shape);
        points.fold((f64::MAX, f64::MIN), |(low, high), p| {
            let at = dot(*p, n) - d;
            (low.min(at), high.max(at))
        })
    }

    fn mark(&mut self, (n, d): Plane) {
        for f in &mut self.faces {
            let along = dot(f.plane.0, n);
            let same = along > 1.0 - 1e-6 && (f.plane.1 - d).abs() < NEAR
                || along < -1.0 + 1e-6 && (f.plane.1 + d).abs() < NEAR;
            f.used |= same;
        }
    }

    /// The part behind the plane.
    fn behind(&self, plane: Plane) -> Option<Piece> {
        let (n, d) = plane;
        let mut faces: Vec<Face> = self
            .faces
            .iter()
            .filter_map(|f| {
                let shape = clip(&f.shape, n, d);
                (shape.len() > 2).then(|| Face { shape, ..f.clone() })
            })
            .collect();
        let points = self.faces.iter().flat_map(|f| &f.shape);
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in points {
            for i in 0..3 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let mut lid = square(plane, low, high);
        for f in &self.faces {
            lid = clip(&lid, f.plane.0, f.plane.1);
        }
        if lid.len() > 2 {
            faces.push(Face {
                plane,
                shape: lid,
                used: true,
            });
        }
        (faces.len() > 3).then_some(Piece { faces })
    }
}

/// A square on the plane that covers everything between two corners.
fn square((n, d): Plane, low: Vec3, high: Vec3) -> Vec<Vec3> {
    let size = sub(high, low);
    let r = dot(size, size).sqrt() + 64.0;
    let middle = mul(add(low, high), 0.5);
    let on = sub(middle, mul(n, dot(middle, n) - d));
    let side = if n[2].abs() > 0.7 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = unit(cross(side, n)).unwrap_or([1.0, 0.0, 0.0]);
    let up = cross(n, right);
    let at = |a: f64, b: f64| add(on, add(mul(right, a * r), mul(up, b * r)));
    vec![at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
}

fn turned((n, d): Plane) -> Plane {
    (mul(n, -1.0), -d)
}

struct Space {
    nodes: Vec<Node>,
    low: Vec3,
    high: Vec3,
}

impl Space {
    fn new(walls: &[Wall]) -> Option<Space> {
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        for w in walls {
            for i in 0..3 {
                low[i] = low[i].min(w.low[i] - AROUND);
                high[i] = high[i].max(w.high[i] + AROUND);
            }
        }
        if walls.is_empty() {
            return None;
        }
        let mut s = Space {
            nodes: Vec::new(),
            low,
            high,
        };
        s.cut(walls.iter().map(Piece::new).collect(), low, high);
        Some(s)
    }

    fn cut(&mut self, pieces: Vec<Piece>, low: Vec3, high: Vec3) -> usize {
        let me = self.nodes.len();
        if pieces.is_empty() {
            self.nodes.push(Node::Air);
            return me;
        }
        if pieces.iter().any(|p| p.faces.iter().all(|f| f.used)) {
            self.nodes.push(Node::Wall);
            return me;
        }
        self.nodes.push(Node::Air);
        let (mut a, mut b) = ((low, high), (low, high));
        let block = (0..3).find_map(|i| {
            let line = ((low[i] / CELL).floor() + 1.0) * CELL;
            (line < high[i] - NEAR && high[i] - low[i] > CELL).then(|| {
                // The middle one, so the tree stays flat.
                let half = ((low[i] + high[i]) / 2.0 / CELL).round() * CELL;
                let line = if half > low[i] + NEAR && half < high[i] - NEAR {
                    half
                } else {
                    line
                };
                (i, line)
            })
        });
        let plane = match block {
            Some((i, line)) => {
                a.0[i] = line;
                b.1[i] = line;
                let mut n = [0.0; 3];
                n[i] = 1.0;
                (n, line)
            }
            None => best(&pieces),
        };
        let (mut front, mut back) = (Vec::new(), Vec::new());
        for mut p in pieces {
            let (l, h) = p.reach(plane);
            p.mark(plane);
            if l >= -NEAR {
                front.push(p);
            } else if h <= NEAR {
                back.push(p);
            } else {
                front.extend(p.behind(turned(plane)));
                back.extend(p.behind(plane));
            }
        }
        let front = self.cut(front, a.0, a.1);
        let back = self.cut(back, b.0, b.1);
        self.nodes[me] = Node::Cut { plane, front, back };
        me
    }

    /// What is exactly on a side belongs to the space in the direction the numbers go up, as in
    /// the compiler. Many things stand exactly against a wall.
    fn leaf(&self, p: Vec3) -> usize {
        let mut at = 0;
        while let Node::Cut { plane, front, back } = &self.nodes[at] {
            let far = dot(p, plane.0) - plane.1;
            let down = plane.0.iter().any(|n| *n < -1.0 + 1e-9);
            at = if far > 0.0 || far == 0.0 && !down {
                *front
            } else {
                *back
            };
        }
        at
    }
}

/// The side to cut along: one that many share and that cuts few in two.
fn best(pieces: &[Piece]) -> Plane {
    const TRY: usize = 24;
    let all = pieces
        .iter()
        .flat_map(|p| &p.faces)
        .filter(|f| !f.used)
        .map(|f| f.plane);
    let count = all.clone().count();
    let mut found: Option<(i64, Plane)> = None;
    for plane in all.step_by((count / TRY).max(1)) {
        let mut score = if plane.0.iter().any(|v| v.abs() > 1.0 - 1e-9) {
            5
        } else {
            0
        };
        for p in pieces {
            let (l, h) = p.reach(plane);
            if l < -NEAR && h > NEAR {
                score -= 5;
            } else if l.abs() < NEAR || h.abs() < NEAR {
                score += 5;
            }
        }
        if found.is_none_or(|f| score > f.0) {
            found = Some((score, plane));
        }
    }
    // Somewhere a side is left, or this would be all wall.
    found.map_or(([0.0, 0.0, 1.0], 0.0), |f| f.1)
}

// Doors between the pieces of space

struct Door {
    shape: Vec<Vec3>,
    /// In front and behind.
    nodes: [usize; 2],
}

const OUT: usize = usize::MAX;

struct Doors<'a> {
    space: &'a Space,
    doors: Vec<Door>,
    /// The doors of each piece of space that is not cut any further.
    of: HashMap<usize, Vec<usize>>,
}

fn is_tiny(shape: &[Vec3]) -> bool {
    let long = (0..shape.len()).filter(|i| {
        let e = sub(shape[(i + 1) % shape.len()], shape[*i]);
        dot(e, e).sqrt() > 0.2
    });
    shape.len() < 3 || long.count() < 3
}

impl Doors<'_> {
    fn new(space: &Space) -> Doors<'_> {
        let mut d = Doors {
            space,
            doors: Vec::new(),
            of: HashMap::new(),
        };
        let mut bounds = Vec::new();
        for i in 0..3 {
            let mut n = [0.0; 3];
            n[i] = 1.0;
            bounds.push((n, space.high[i]));
            bounds.push(turned((n, space.low[i])));
        }
        for (i, p) in bounds.iter().enumerate() {
            let mut shape = square(*p, space.low, space.high);
            for (j, (n, d)) in bounds.iter().enumerate() {
                if i != j {
                    shape = clip(&shape, *n, *d);
                }
            }
            d.add(shape, [OUT, 0]);
        }
        d.split(0, &mut bounds);
        d
    }

    fn add(&mut self, shape: Vec<Vec3>, nodes: [usize; 2]) {
        for n in nodes {
            self.of.entry(n).or_default().push(self.doors.len());
        }
        self.doors.push(Door { shape, nodes });
    }

    /// `around` are the planes that hold this piece of space, all looking away from it.
    fn split(&mut self, node: usize, around: &mut Vec<Plane>) {
        let Node::Cut { plane, front, back } = self.space.nodes[node] else {
            return;
        };
        for id in self.of.remove(&node).unwrap_or_default() {
            let nodes = self.doors[id].nodes;
            // It was given away in the meantime.
            let Some(side) = nodes.iter().position(|n| *n == node) else {
                continue;
            };
            let shape = std::mem::take(&mut self.doors[id].shape);
            let far = |sign: f64| {
                let each = shape.iter().map(|p| (dot(*p, plane.0) - plane.1) * sign);
                each.fold(f64::MIN, f64::max)
            };
            let (ahead, behind) = (far(1.0) > NEAR, far(-1.0) > NEAR);
            let with = |to: usize| {
                let mut n = nodes;
                n[side] = to;
                n
            };
            match (ahead, behind) {
                (true, true) => {
                    let a = clip(&shape, mul(plane.0, -1.0), -plane.1);
                    let b = clip(&shape, plane.0, plane.1);
                    self.doors[id].nodes = [OUT, OUT];
                    if !is_tiny(&a) {
                        self.add(a, with(front));
                    }
                    if !is_tiny(&b) {
                        self.add(b, with(back));
                    }
                }
                (ahead, _) => {
                    let to = if ahead { front } else { back };
                    self.doors[id].nodes = with(to);
                    self.doors[id].shape = shape;
                    self.of.entry(to).or_default().push(id);
                }
            }
        }
        let mut shape = square(plane, self.space.low, self.space.high);
        for (n, d) in around.iter() {
            shape = clip(&shape, *n, *d);
        }
        if !is_tiny(&shape) {
            self.add(shape, [front, back]);
        }
        around.push(turned(plane));
        self.split(front, around);
        around.pop();
        around.push(plane);
        self.split(back, around);
        around.pop();
    }
}

/// The way from each thing that can be reached from outside, by its place in the list.
fn flood(walls: &[Wall], things: &[Thing]) -> Vec<(usize, Vec<Vec3>)> {
    flood_and_stuck(walls, things).0
}

/// The same, and whether everything stands inside a wall.
fn flood_and_stuck(walls: &[Wall], things: &[Thing]) -> (Vec<(usize, Vec<Vec3>)>, bool) {
    let Some(space) = Space::new(walls) else {
        return (Vec::new(), false);
    };
    let doors = Doors::new(&space);
    let middles: Vec<Vec3> = doors
        .doors
        .iter()
        .map(|d| {
            let sum = d.shape.iter().fold([0.0; 3], |a, b| add(a, *b));
            mul(sum, 1.0 / d.shape.len().max(1) as f64)
        })
        .collect();
    // From outside to inside, the shortest way first.
    let next = |node: usize, at: Option<Vec3>, cost: f64| {
        let ids = doors.of.get(&node).into_iter().flatten();
        let middles = &middles;
        let (doors, nodes) = (&doors.doors, &space.nodes);
        ids.filter_map(move |id| {
            let door = &doors[*id];
            if door.shape.is_empty() || !door.nodes.contains(&node) {
                return None;
            }
            let to = door.nodes[usize::from(door.nodes[0] == node)];
            if !matches!(nodes.get(to), Some(Node::Air)) {
                return None;
            }
            let step = at.map_or(0.0, |f| {
                let s = sub(middles[*id], f);
                dot(s, s).sqrt()
            });
            // A wide way is easier to understand than one through a crack.
            let narrow = 4096.0 / area(&door.shape).sqrt().max(1.0);
            let sum = (cost + step + narrow) * 16.0;
            Some((Reverse(sum as u64), to, *id, node))
        })
    };
    let mut line: BinaryHeap<_> = next(OUT, None, 0.0).collect();
    // The door each piece of space was entered by, and where from.
    let mut parents: HashMap<usize, (usize, usize)> = HashMap::new();
    while let Some((Reverse(cost), node, door, from)) = line.pop() {
        if parents.contains_key(&node) {
            continue;
        }
        parents.insert(node, (door, from));
        line.extend(next(node, Some(middles[door]), cost as f64 / 16.0));
    }
    let mut out = Vec::new();
    let mut stuck = !things.is_empty();
    for (i, t) in things.iter().enumerate() {
        let inside = (0..3).all(|n| t.at[n] > space.low[n] && t.at[n] < space.high[n]);
        if !inside {
            stuck = false;
            out.push((i, vec![t.at]));
            continue;
        }
        let mut at = space.leaf(t.at);
        stuck &= matches!(space.nodes[at], Node::Wall);
        if !parents.contains_key(&at) {
            continue;
        }
        let mut way = vec![t.at];
        while let Some((door, from)) = parents.get(&at) {
            way.push(middles[*door]);
            at = *from;
        }
        out.push((i, way));
    }
    (out, stuck)
}

// What would close it

/// Whether the way goes through this wall.
fn is_hit(w: &Wall, a: Vec3, b: Vec3) -> bool {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (n, d) in &w.planes {
        let (x, y) = (dot(a, *n) - d, dot(b, *n) - d);
        if x > 0.0 && y > 0.0 {
            return false;
        }
        if x > 0.0 {
            from = from.max(x / (x - y));
        } else if y > 0.0 {
            to = to.min(x / (x - y));
        }
    }
    from < to
}

/// The empty space in a wall around one point, seen straight on. Nothing when it has no end.
/// It looks at each of these depths, and a wall at any of them counts.
fn opening(walls: &[Wall], axis: usize, depths: &[f64], p: Vec3) -> Option<(Vec3, Vec3)> {
    const WIDE: f64 = 2048.0;
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut n = [0.0; 3];
    n[axis] = 1.0;
    let mut shapes = Vec::new();
    let mut lines = [
        vec![p[u] - WIDE, p[u] + WIDE],
        vec![p[v] - WIDE, p[v] + WIDE],
    ];
    for w in walls {
        let near = |i: usize| w.low[i] < p[i] + WIDE && w.high[i] > p[i] - WIDE;
        if !near(u) || !near(v) {
            continue;
        }
        for depth in depths {
            if w.low[axis] >= *depth || w.high[axis] <= *depth {
                continue;
            }
            let mut shape = square((n, *depth), w.low, w.high);
            for (n, d) in &w.planes {
                shape = clip(&shape, *n, *d);
            }
            if shape.len() < 3 {
                continue;
            }
            for q in &shape {
                for (l, i) in [(0, u), (1, v)] {
                    if (q[i] - p[i]).abs() < WIDE {
                        lines[l].push(q[i]);
                    }
                }
            }
            shapes.push((w, *depth));
        }
    }
    for l in &mut lines {
        l.sort_by(f64::total_cmp);
        l.dedup_by(|a, b| (*a - *b).abs() < NEAR);
    }
    let (wide, tall) = (lines[0].len() - 1, lines[1].len() - 1);
    // Someone's whole city in one wall. That is not a gap.
    if wide * tall > 1 << 20 {
        return None;
    }
    let cell = |l: usize, at: f64| lines[l].windows(2).position(|w| at >= w[0] && at <= w[1]);
    let is_wall = |x: usize, y: usize| {
        let mut q = [0.0; 3];
        q[u] = (lines[0][x] + lines[0][x + 1]) / 2.0;
        q[v] = (lines[1][y] + lines[1][y + 1]) / 2.0;
        shapes.iter().any(|(w, depth)| {
            q[axis] = *depth;
            w.planes.iter().all(|(n, d)| dot(q, *n) <= d + 1e-6)
        })
    };
    let start = (cell(0, p[u])?, cell(1, p[v])?);
    let mut seen = HashSet::from([start]);
    let mut line = vec![start];
    let (mut low, mut high) = (start, start);
    while let Some((x, y)) = line.pop() {
        if x == 0 || y == 0 || x + 1 >= wide || y + 1 >= tall {
            return None;
        }
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
        for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if !seen.contains(&next) && !is_wall(next.0, next.1) {
                seen.insert(next);
                line.push(next);
            }
        }
    }
    let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
    a[u] = lines[0][low.0];
    b[u] = lines[0][high.0 + 1];
    a[v] = lines[1][low.1];
    b[v] = lines[1][high.1 + 1];
    Some((a, b))
}

fn block(low: Vec3, high: Vec3) -> Wall {
    let mut planes = Vec::new();
    for i in 0..3 {
        let mut n = [0.0; 3];
        n[i] = 1.0;
        planes.push((n, high[i]));
        planes.push(turned((n, low[i])));
    }
    Wall {
        key: 0,
        owner: None,
        planes,
        low,
        high,
        material: String::new(),
    }
}

/// Blocks that may close the way, the one nearest to the outside first: closing an inner door
/// would help too, but nobody wants that.
fn fills(walls: &[Wall], way: &[Vec3]) -> Vec<(Fill, u32)> {
    const THICK: f64 = 256.0;
    const FAR: f64 = 2048.0;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for pair in way.windows(2).rev() {
        let mut here = Vec::new();
        for w in walls {
            let size = sub(w.high, w.low);
            let axis = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b]));
            let axis = axis.unwrap_or(0);
            let middle = (w.low[axis] + w.high[axis]) / 2.0;
            let (a, b) = (pair[0][axis] - middle, pair[1][axis] - middle);
            if size[axis] > THICK || a * b > 0.0 || a == b {
                continue;
            }
            let p = mix(pair[0], pair[1], a / (a - b));
            let near = |i: usize| i == axis || p[i] > w.low[i] - FAR && p[i] < w.high[i] + FAR;
            if !(0..3).all(near) {
                continue;
            }
            let away: f64 = (0..3)
                .filter(|i| *i != axis)
                .map(|i| (w.low[i] - p[i]).max(p[i] - w.high[i]).max(0.0))
                .sum();
            here.push((away, axis, w, p));
        }
        // The wall right next to it knows best how thick the block has to be.
        here.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, axis, w, p) in here.into_iter().take(6) {
            let middle = (w.low[axis] + w.high[axis]) / 2.0;
            let id = [axis as i64, w.low[axis] as i64, w.high[axis] as i64];
            if !seen.insert((id, p.map(|n| n.round() as i64))) {
                continue;
            }
            // At a corner the walls beside it often end in front of this one.
            let all = [middle, w.low[axis] - 1.0, w.high[axis] + 1.0];
            for depths in [&all[..], &all[..1]] {
                let Some((mut low, mut high)) = opening(walls, axis, depths, p) else {
                    continue;
                };
                low[axis] = w.low[axis];
                high[axis] = w.high[axis];
                // Sums leave tiny errors, and a map keeps every digit.
                let tidy = |n: f64| (n * 1024.0).round() / 1024.0 + 0.0;
                let (low, high) = (low.map(tidy), high.map(tidy));
                let fill = Fill {
                    low,
                    high,
                    material: w.material.clone(),
                };
                if !out.iter().any(|(f, _): &(Fill, u32)| *f == fill) {
                    out.push((fill, w.key));
                }
            }
        }
        for (fill, key) in ends(walls, pair[0], pair[1]) {
            if !out.iter().any(|(f, _)| *f == fill) {
                out.push((fill, key));
            }
        }
    }
    out
}

/// Blocks where the walls beside the way stop: a whole wall is missing there, or it is the open
/// end of a corridor.
fn ends(walls: &[Wall], from: Vec3, to: Vec3) -> Vec<(Fill, u32)> {
    const FAR: f64 = 2048.0;
    /// A floor that goes on under the missing wall shows how thick that was.
    const THICKEST: f64 = 64.0;
    let mut here = Vec::new();
    for w in walls {
        let size = sub(w.high, w.low);
        let thin = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b]));
        for axis in (0..3).filter(|i| Some(*i) != thin) {
            for (edge, out) in [(w.high[axis], 1.0), (w.low[axis], -1.0)] {
                let (a, b) = (from[axis] - edge, to[axis] - edge);
                // The way is from inside to outside.
                if a * out > NEAR || b * out < -NEAR || a == b {
                    continue;
                }
                let p = mix(from, to, (a / (a - b)).clamp(0.0, 1.0));
                let away: f64 = (0..3)
                    .filter(|i| *i != axis)
                    .map(|i| (w.low[i] - p[i]).max(p[i] - w.high[i]).max(0.0))
                    .sum();
                if away < FAR {
                    here.push((away, axis, edge, out, w, p));
                }
            }
        }
    }
    here.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut seen = HashSet::new();
    here.retain(|h| seen.insert((h.1, (h.2 * 8.0).round() as i64, h.3 > 0.0)));
    let mut found = Vec::new();
    for (_, axis, edge, out, w, p) in here.into_iter().take(6) {
        // Only what runs along the way. A gap in a wall across it is found better by that wall.
        let beside: Vec<Wall> = walls
            .iter()
            .filter(|w| {
                let size = sub(w.high, w.low);
                (0..3).any(|i| i != axis && size[i] < size[axis])
            })
            .cloned()
            .collect();
        let Some((mut low, mut high)) = opening(&beside, axis, &[edge - out], p) else {
            continue;
        };
        let size = sub(w.high, w.low);
        let own = size.into_iter().fold(THICKEST, f64::min);
        let next = walls
            .iter()
            .filter(|o| (0..3).all(|i| i == axis || o.low[i] <= high[i] && o.high[i] >= low[i]))
            .map(|o| (if out > 0.0 { o.high[axis] } else { o.low[axis] } - edge) * out)
            .filter(|t| *t > 1.0 && *t <= THICKEST)
            .fold(f64::MAX, f64::min);
        let thick = if next < f64::MAX { next } else { own };
        // The room goes on behind it, so this was only a slot in a floor or a doorway.
        let goes_on = |far: f64| opening(walls, axis, &[edge + out * far], p).is_some();
        if [thick + 1.0, 128.0, 256.0, 512.0].into_iter().any(goes_on) {
            continue;
        }
        low[axis] = edge.min(edge + out * thick);
        high[axis] = edge.max(edge + out * thick);
        let tidy = |n: f64| (n * 1024.0).round() / 1024.0 + 0.0;
        found.push((
            Fill {
                low: low.map(tidy),
                high: high.map(tidy),
                material: w.material.clone(),
            },
            w.key,
        ));
    }
    found
}

/// Two blocks next to each other with nothing in between become one: a missing wall that was
/// shared by two rooms is still one wall.
fn join(holes: &mut Vec<Hole>, walls: &[Wall]) {
    let joined = |a: &Hole, b: &Hole| {
        let (a, b) = (a.fill.as_ref()?, b.fill.as_ref()?);
        let along = (0..3)
            .find(|u| (0..3).all(|i| i == *u || a.low[i] == b.low[i] && a.high[i] == b.high[i]))?;
        let (from, to) = (
            a.high[along].min(b.high[along]),
            a.low[along].max(b.low[along]),
        );
        if to < from || to - from > 64.0 {
            return None;
        }
        let (mut low, mut high) = (a.low, a.high);
        (low[along], high[along]) = (from, to);
        let is_free = walls
            .iter()
            .all(|w| (0..3).any(|i| w.low[i] >= high[i] - NEAR || w.high[i] <= low[i] + NEAR));
        low[along] = a.low[along].min(b.low[along]);
        high[along] = a.high[along].max(b.high[along]);
        is_free.then(|| Fill {
            low,
            high,
            material: a.material.clone(),
        })
    };
    let mut i = 0;
    while i < holes.len() {
        let other = (i + 1..holes.len()).find_map(|j| Some((j, joined(&holes[i], &holes[j])?)));
        if let Some((j, fill)) = other {
            holes[i].fill = Some(fill);
            holes.remove(j);
        } else {
            i += 1;
        }
    }
}

/// Whether the compiler looks through walls with this material.
pub fn is_clear(content: &content::Content, material: &str) -> bool {
    const OPEN: [&str; 13] = [
        "%compilepassbullets",
        "%compilewater",
        "%compileslime",
        "%compileclip",
        "%playerclip",
        "%compilenpcclip",
        "%compilehint",
        "%compileskip",
        "%compileladder",
        "%compiledetail",
        "%compilenonsolid",
        "%compileblocklos",
        "%compilefog",
    ];
    // Plain glass closes a map, although you can see through it.
    Material::load(content, material).is_some_and(|m| {
        OPEN.iter().any(|k| m.on(k)) || m.on("$translucent") && m.on("%compilenodraw")
    })
}

/// Something that may close a way out.
#[derive(Clone)]
enum Plug {
    Block(Fill, u32),
    /// What only looks like a wall: a brush, or an entity with all its brushes.
    Soft(u32),
}

struct Search<'a> {
    walls: Vec<Wall>,
    soft: &'a [Wall],
    until: Instant,
    /// Nobody wants to know any more.
    stop: &'a dyn Fn() -> bool,
}

fn owner(w: &Wall) -> u32 {
    w.owner.as_ref().map_or(w.key, |o| o.0)
}

impl Search<'_> {
    fn is_over(&self) -> bool {
        Instant::now() > self.until || (self.stop)()
    }

    fn with<'p>(&self, plugs: impl IntoIterator<Item = &'p Plug>) -> Vec<Wall> {
        let mut walls = self.walls.clone();
        for p in plugs {
            match p {
                Plug::Block(f, _) => walls.push(block(f.low, f.high)),
                Plug::Soft(o) => walls.extend(self.soft.iter().filter(|w| owner(w) == *o).cloned()),
            }
        }
        walls
    }

    /// Everything that has to be closed before this thing is inside, each with the way that goes
    /// through it. Nothing when it can't be done.
    fn close(&self, thing: &Thing, way: &[Vec3]) -> Option<Vec<(Plug, Vec<Vec3>)>> {
        let one = std::slice::from_ref(thing);
        let mut way = way.to_vec();
        let mut plugs: Vec<(Plug, Vec<Vec3>)> = Vec::new();
        while plugs.len() < MOST && !self.is_over() {
            let walls = self.with(plugs.iter().map(|p| &p.0));
            let is_hit = |w: &&Wall| way.windows(2).any(|p| is_hit(w, p[0], p[1]));
            let mut soft: Vec<u32> = self.soft.iter().filter(is_hit).map(owner).collect();
            soft.sort_unstable();
            soft.dedup();
            soft.retain(|o| {
                !plugs
                    .iter()
                    .any(|p| matches!(p.0, Plug::Soft(q) if q == *o))
            });
            let soft = soft.into_iter().take(6).map(Plug::Soft);
            let blocks = fills(&walls, &way).into_iter().take(14);
            let all: Vec<Plug> = soft
                .chain(blocks.map(|(f, key)| Plug::Block(f, key)))
                .collect();
            let end = all.iter().take_while(|_| !self.is_over()).find(|p| {
                let with = self.with(plugs.iter().map(|p| &p.0).chain([*p]));
                flood(&with, one).is_empty()
            });
            if let Some(end) = end {
                plugs.push((end.clone(), way));
                // Some may have turned out to be of no use, such as an inner door.
                for i in (0..plugs.len()).rev() {
                    let rest = plugs.iter().enumerate().filter(|(j, _)| *j != i);
                    if flood(&self.with(rest.map(|(_, p)| &p.0)), one).is_empty() {
                        plugs.remove(i);
                    }
                }
                return Some(plugs);
            }
            // There is another way out as well. Close this one and look again.
            let next = all
                .iter()
                .find(|p| matches!(p, Plug::Block(..)))
                .or(all.first())?;
            plugs.push((next.clone(), way));
            let (_, new) = flood(&self.with(plugs.iter().map(|p| &p.0)), one).pop()?;
            way = new;
        }
        None
    }
}

/// Looks for holes. `see_through` says whether the game looks through a material.
pub fn find(map: &Document, see_through: &dyn Fn(&str) -> bool, stop: &dyn Fn() -> bool) -> Leaks {
    let map = &map.as_built();
    let Map {
        walls,
        soft,
        mut things,
    } = read(map, see_through);
    let mut search = Search {
        walls,
        soft: &soft,
        until: Instant::now() + LONGEST,
        stop,
    };
    let mut out = Leaks {
        ready: !search.walls.is_empty() && !things.is_empty(),
        ..Leaks::default()
    };
    let mut outside: Option<Hole> = None;
    loop {
        let (mut open, stuck) = flood_and_stuck(&search.walls, &things);
        if open.is_empty() {
            if stuck && out.holes.is_empty() && outside.is_none() {
                out.holes.push(Hole {
                    kind: Kind::Stuck,
                    keys: things.iter().map(|t| t.key).collect(),
                    class: things[0].class.clone(),
                    way: Vec::new(),
                    fill: None,
                });
            }
            break;
        }
        if out.holes.len() >= MOST || search.is_over() {
            out.more = true;
            break;
        }
        let (i, way) = open.swap_remove(0);
        if let Some(plugs) = search.close(&things[i], &way) {
            search.walls = search.with(plugs.iter().map(|p| &p.0));
            out.holes
                .extend(plugs.into_iter().map(|(plug, way)| match plug {
                    Plug::Block(fill, key) => Hole {
                        kind: Kind::Gap,
                        keys: vec![key],
                        class: String::new(),
                        way,
                        fill: Some(fill),
                    },
                    Plug::Soft(key) => {
                        let w = soft.iter().find(|w| owner(w) == key);
                        let entity = w.and_then(|w| w.owner.clone());
                        Hole {
                            kind: Kind::Soft,
                            keys: vec![key],
                            class: entity.map_or(String::new(), |o| o.1),
                            way,
                            fill: None,
                        }
                    }
                }));
            continue;
        }
        if search.is_over() {
            out.more = true;
            // At least say where to look.
            if out.holes.is_empty() {
                out.holes.push(Hole {
                    kind: Kind::Gap,
                    keys: vec![things[i].key],
                    class: things[i].class.clone(),
                    way,
                    fill: None,
                });
            }
            break;
        }
        let t = things.swap_remove(i);
        match &mut outside {
            Some(h) => h.keys.push(t.key),
            None => {
                outside = Some(Hole {
                    kind: Kind::Outside,
                    keys: vec![t.key],
                    class: t.class,
                    way,
                    fill: None,
                });
            }
        }
    }
    join(&mut out.holes, &search.walls);
    out.holes.extend(outside);
    out
}

/// Whether anything can be reached from outside. The quick part of `find`.
pub fn is_open(map: &Document, see_through: &dyn Fn(&str) -> bool) -> bool {
    let m = read(&map.as_built(), see_through);
    let (open, stuck) = flood_and_stuck(&m.walls, &m.things);
    stuck || !open.is_empty()
}
