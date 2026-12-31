//! Works out the light on every surface and prop of a map, so a graphics card can show it from
//! any side. Surfaces get a sheet of small squares of light, as the game's compiler makes.

use crate::draw::{threads, NOTHING};
use crate::light::{self, Blockers, Lamps, Shape};
use crate::skin::Store;
use crate::{add, casts, model_box, mul, sub, tool, turned, Tool, Vec3};
use content::Content;
use scene::math::{dot, unit};
use scene::Scene;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

#[derive(Debug, Clone, Copy)]
pub struct Ask {
    /// As good as is worth waiting for. Otherwise as good as it can be right now.
    pub fine: bool,
    pub shadows: bool,
    /// Lamps that start switched off shine too.
    pub off: bool,
}

/// Numbers for each side in `Baked::faces`.
pub const FACE: usize = 10;
/// Numbers for each prop in `Baked::props`.
pub const PROP: usize = 19;

#[derive(Default)]
pub struct Baked {
    pub lamps: usize,
    /// Units between two spots of light.
    pub step: f64,
    pub width: usize,
    pub height: usize,
    /// Red, green and blue in 9 bits each and an exponent they share.
    pub sheet: Vec<u32>,
    /// Key, side, the axis it faces (3 for terrain), left, top, width and height in the sheet.
    /// Then as floats: where it starts along the other two axes, and the units between spots.
    /// For terrain the last one says how many spots there are between two points.
    pub faces: Vec<u32>,
    /// Key, and as floats the light from +X, -X, +Y, -Y, +Z and -Z.
    pub props: Vec<u32>,
}

/// How many spots can be done while somebody drags something, and while they wait.
const QUICK: usize = 150_000;
const PATIENT: usize = 4_000_000;
const WIDEST: usize = 1024;

/// The points of terrain, in rows.
struct Grid {
    width: usize,
    points: Vec<(Vec3, Vec3)>,
}

struct Side {
    key: u32,
    number: u32,
    item: u32,
    /// The axis it faces most.
    axis: usize,
    normal: Vec3,
    corners: Vec<[f64; 2]>,
    /// Where the plane is: `normal · p` for every point on it.
    far: f64,
    low: [f64; 2],
    size: [f64; 2],
    grid: Option<Grid>,
    // Worked out once it is known how fine the light will be.
    step: f64,
    spots: [usize; 2],
    start: [f64; 2],
    place: [usize; 2],
}

impl Side {
    fn others(&self) -> [usize; 2] {
        [(self.axis + 1) % 3, (self.axis + 2) % 3]
    }

    /// Units between spots, how many there are, and where they start.
    fn measure(&self, step: f64) -> (f64, [usize; 2], [f64; 2]) {
        if let Some(g) = &self.grid {
            let long = self.size[0].max(self.size[1]) / (g.width - 1) as f64;
            let between = (long / step).round().clamp(1.0, 8.0);
            let n = (g.width - 1) * between as usize + 1;
            return (between, [n, n], self.low);
        }
        let mut step = step;
        while self.size[0].max(self.size[1]) / step > (WIDEST - 2) as f64 {
            step *= 2.0;
        }
        // On the same grid as sides next to it, so light goes on from one to the other.
        let start = self.low.map(|l| (l / step + 1e-6).floor() * step);
        let count = |i: usize| ((self.low[i] + self.size[i] - start[i]) / step - 1e-6).ceil();
        (step, [0, 1].map(|i| count(i).max(0.0) as usize + 1), start)
    }

    /// A point on the side, or nothing when it is too far off to matter.
    fn spot(&self, x: f64, y: f64) -> Option<(Vec3, Vec3)> {
        if let Some(g) = &self.grid {
            let most = (g.width - 1) as f64;
            let (x, y) = (
                (x / self.step).clamp(0.0, most),
                (y / self.step).clamp(0.0, most),
            );
            let (c, r) = ((x as usize).min(g.width - 2), (y as usize).min(g.width - 2));
            let (fx, fy) = (x - c as f64, y - r as f64);
            let at = |i: usize, j: usize| &g.points[(r + j) * g.width + c + i];
            let normal = |i: usize, j: usize, share: f64| mul(at(i, j).1, share);
            let near = add(
                normal(0, 0, (1.0 - fx) * (1.0 - fy)),
                normal(1, 0, fx * (1.0 - fy)),
            );
            let far = add(normal(0, 1, (1.0 - fx) * fy), normal(1, 1, fx * fy));
            // On one of the two triangles, or it could be under the ground. See `Terrain`.
            let go = |to: Vec3, from: Vec3, much: f64| mul(sub(to, from), much);
            let [a, b, d, e] = [at(0, 0).0, at(1, 0).0, at(0, 1).0, at(1, 1).0];
            let p = if (r * g.width + c) % 2 == 1 {
                if fx + fy <= 1.0 {
                    add(a, add(go(b, a, fx), go(d, a, fy)))
                } else {
                    add(e, add(go(d, e, 1.0 - fx), go(b, e, 1.0 - fy)))
                }
            } else if fx >= fy {
                add(a, add(go(b, a, fx), go(e, b, fy)))
            } else {
                add(a, add(go(d, a, fy), go(e, d, fx)))
            };
            return Some((p, unit(add(near, far)).unwrap_or(self.normal)));
        }
        const EDGE: f64 = 1.0;
        let start = [self.start[0] + x * self.step, self.start[1] + y * self.step];
        let mut p = start;
        let mut out = true;
        // Pulls it a little inside, so walls that touch the edge do not count as in the way.
        for _ in 0..6 {
            out = false;
            for (i, a) in self.corners.iter().enumerate() {
                let b = self.corners[(i + 1) % self.corners.len()];
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let long = dx.hypot(dy).max(1e-9);
                let (nx, ny) = (-dy / long, dx / long);
                let deep = (p[0] - a[0]) * nx + (p[1] - a[1]) * ny;
                if deep < EDGE - 1e-6 {
                    p = [p[0] + nx * (EDGE - deep), p[1] + ny * (EDGE - deep)];
                    out = true;
                }
            }
            if !out {
                break;
            }
        }
        if (p[0] - start[0]).hypot(p[1] - start[1]) > self.step * 1.6 + EDGE * 2.0 {
            return None;
        }
        if out {
            // Too thin to be inside of. The middle is as good as anything.
            let n = self.corners.len() as f64;
            p = [0, 1].map(|i| self.corners.iter().map(|c| c[i]).sum::<f64>() / n);
        }
        let [a, b] = self.others();
        let mut at = [0.0; 3];
        (at[a], at[b]) = (p[0], p[1]);
        at[self.axis] = (self.far - dot(at, self.normal)) / self.normal[self.axis];
        Some((at, self.normal))
    }
}

/// Every side that shows, except the ones players never see.
fn sides(scene: &Scene) -> Vec<Side> {
    let mut out = Vec::new();
    for b in &scene.batches {
        let name = &scene.materials[b.material];
        if name.starts_with("tools/") && !name.starts_with("tools/toolsblack") {
            continue;
        }
        let all = scene.faces.as_chunks::<4>().0;
        let first = all.partition_point(|f| (f[1] as usize) < b.start);
        let mine = all[first..].iter();
        for f in mine.take_while(|f| (f[1] as usize) < b.start + b.count) {
            let ids = &scene.indices[f[1] as usize..(f[1] + f[2]) as usize];
            let (Some(low), Some(high)) = (ids.iter().min(), ids.iter().max()) else {
                continue;
            };
            let points: Vec<(Vec3, Vec3)> = (*low..=*high)
                .map(|i| {
                    let v = &scene.vertices[i as usize * 9..][..6];
                    let n = |i: usize| f64::from(v[i]);
                    ([n(0), n(1), n(2)], [n(3), n(4), n(5)])
                })
                .collect();
            let width = points.len().isqrt();
            let bent = width > 2
                && width * width == points.len()
                && (width - 1) * (width - 1) * 6 == ids.len();
            let normal = points[0].1;
            let big = |i: &usize| normal[*i].abs();
            let axis = (0..3).max_by(|a, b| big(a).total_cmp(&big(b))).unwrap_or(2);
            if normal[axis].abs() < 0.1 {
                continue;
            }
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut corners: Vec<[f64; 2]> = points.iter().map(|p| [p.0[a], p.0[b]]).collect();
            // Anticlockwise, so the inside is always to the left.
            let area: f64 = (0..corners.len())
                .map(|i| {
                    let (p, q) = (corners[i], corners[(i + 1) % corners.len()]);
                    p[0] * q[1] - q[0] * p[1]
                })
                .sum();
            if area < 0.0 {
                corners.reverse();
            }
            let end = |from: f64, pick: fn(f64, f64) -> f64| {
                [0, 1].map(|i| corners.iter().map(|c| c[i]).fold(from, pick))
            };
            let (low, high) = (end(f64::MAX, f64::min), end(f64::MIN, f64::max));
            out.push(Side {
                key: scene.items[f[0] as usize].key,
                number: f[3],
                item: f[0],
                axis,
                normal,
                far: dot(points[0].0, normal),
                low,
                size: [high[0] - low[0], high[1] - low[1]],
                corners,
                grid: bent.then_some(Grid { width, points }),
                step: 1.0,
                spots: [1; 2],
                start: [0.0; 2],
                place: [0; 2],
            });
        }
    }
    out
}

/// Finds every side a place in the sheet. Tall ones first, side by side in rows.
fn pack(sides: &mut [Side]) -> [usize; 2] {
    let all: usize = sides.iter().map(|s| s.spots[0] * s.spots[1]).sum();
    let widest = sides.iter().map(|s| s.spots[0]).max().unwrap_or(1);
    let width = (all as f64 * 1.1).sqrt().ceil() as usize;
    let width = width.max(widest).next_multiple_of(4);
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(sides[*i].spots[1]));
    let (mut x, mut y, mut tall) = (0, 0, 0);
    for i in order {
        let s = &mut sides[i];
        if x + s.spots[0] > width {
            (x, y, tall) = (0, y + tall, 0);
        }
        s.place = [x, y];
        x += s.spots[0];
        tall = tall.max(s.spots[1]);
    }
    [width, (y + tall).max(1)]
}

/// Everything light cannot go through.
pub fn blockers(scene: &Scene, content: &Content, props: &[Prop]) -> Blockers {
    let mut shapes = Vec::new();
    let casts: Vec<bool> = (0..scene.items.len()).map(|i| casts(scene, i)).collect();
    for b in &scene.batches {
        let name = &scene.materials[b.material];
        let kind = tool(name);
        let seen = kind == Tool::None && !content::look::see_through(content, name);
        let side = match kind {
            Tool::Sky => light::Side::Sky,
            _ if seen || kind == Tool::Dark => light::Side::Brush,
            _ => continue,
        };
        let all = scene.faces.as_chunks::<4>().0;
        let first = all.partition_point(|f| (f[1] as usize) < b.start);
        let mine = all[first..].iter();
        for f in mine.take_while(|f| (f[1] as usize) < b.start + b.count) {
            if !casts[f[0] as usize] {
                continue;
            }
            for t in scene.indices[f[1] as usize..(f[1] + f[2]) as usize]
                .as_chunks::<3>()
                .0
            {
                let at = |i: u32, n: usize| {
                    let v = &scene.vertices[i as usize * 9 + n..][..3];
                    [v[0], v[1], v[2]].map(f64::from)
                };
                shapes.push(Shape::new(t.map(|i| at(i, 0)), at(t[0], 3), f[0], side));
            }
        }
    }
    for p in props.iter().filter(|p| casts[p.item as usize]) {
        let i = &scene.items[p.item as usize];
        let at = i.origin.unwrap_or_default();
        for mesh in &p.model.meshes {
            if content::look::see_through(content, &mesh.material) {
                continue;
            }
            let ids = &p.model.indices[mesh.start..mesh.start + mesh.count];
            shapes.extend(ids.as_chunks::<3>().0.iter().map(|t| {
                let points = t.map(|n| {
                    let v = &p.model.vertices[n as usize * 8..][..3];
                    let v = [v[0], v[1], v[2]].map(f64::from);
                    add(at, mul(turned(v, i.angles), i.scale))
                });
                Shape::new(points, [0.0; 3], p.item, light::Side::Prop)
            }));
        }
    }
    Blockers::new(shapes)
}

pub struct Prop {
    item: u32,
    model: std::sync::Arc<content::model::Model>,
}

pub fn props(scene: &Scene, content: &Content, store: &mut Store) -> Vec<Prop> {
    let all = scene.items.iter().enumerate();
    all.filter(|(_, i)| !i.model.is_empty() && !i.hidden && i.origin.is_some())
        .filter_map(|(n, i)| {
            let model = store.model(content, &i.model, i.skin)?;
            Some(Prop {
                item: n as u32,
                model,
            })
        })
        .collect()
}

/// Shares jobs between threads. `None` when it was told to stop.
fn share<T: Send>(
    jobs: usize,
    stop: &(dyn Fn() -> bool + Sync),
    job: &(dyn Fn(usize) -> T + Sync),
) -> Option<Vec<(usize, T)>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= jobs || stop() {
                return done;
            }
            done.push((i, job(i)));
        }
    };
    let done: Vec<_> = thread::scope(|scope| {
        let all: Vec<_> = (0..threads()).map(|_| scope.spawn(work)).collect();
        let done = all.into_iter().filter_map(|t| t.join().ok());
        done.flatten().collect()
    });
    (done.len() == jobs).then_some(done)
}

fn packed(c: [f64; 3]) -> u32 {
    let c = c.map(|n| n.clamp(0.0, 60_000.0));
    let most = c[0].max(c[1]).max(c[2]);
    if most < 1e-5 {
        return 0;
    }
    let mut power = (most.log2().floor() as i32).max(-16) + 1;
    if (most / 2f64.powi(power - 9)).round() >= 512.0 {
        power += 1;
    }
    let n = c.map(|n| (n / 2f64.powi(power - 9)).round() as u32);
    n[0] | n[1] << 9 | n[2] << 18 | ((power + 15) as u32) << 27
}

/// `None` when `stop` said so.
pub fn bake(
    scene: &Scene,
    content: &Content,
    store: &std::sync::Mutex<Store>,
    ask: &Ask,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<Baked> {
    let lamps = Lamps::read(scene, ask.shadows, ask.off);
    if lamps.all.is_empty() {
        return Some(Baked::default());
    }
    let props = {
        let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
        props(scene, content, &mut store)
    };
    let walls = blockers(scene, content, &props);
    let mut sides = sides(scene);
    // The game puts a spot every 16 units, unless a map asks for something else.
    let choices = [(16.0, 2), (16.0, 1), (32.0, 1), (64.0, 1), (128.0, 1)];
    let choices = &choices[usize::from(!ask.fine)..];
    let most = if ask.fine { PATIENT } else { QUICK };
    let count = |(step, parts): (f64, usize)| {
        let each = sides.iter().map(|s| s.measure(step).1);
        each.map(|n| n[0] * n[1]).sum::<usize>() * parts * parts
    };
    let choice = choices.iter().find(|c| count(**c) <= most);
    let (step, parts) = *choice.unwrap_or(&(256.0, 1));
    for s in &mut sides {
        (s.step, s.spots, s.start) = s.measure(step);
    }
    let [width, height] = pack(&mut sides);
    if stop() {
        return None;
    }

    // One job is a row of one side.
    let rows: Vec<(usize, usize)> = (0..sides.len())
        .flat_map(|s| (0..sides[s].spots[1]).map(move |y| (s, y)))
        .collect();
    const NONE: [f64; 3] = [-1.0; 3];
    let row = |i: usize| -> Vec<[f64; 3]> {
        let (s, y) = rows[i];
        let s = &sides[s];
        let one = |x: usize| {
            let (mut sum, mut found) = ([0.0; 3], 0.0);
            for n in 0..parts * parts {
                let part = |n: usize| ((n as f64 + 0.5) / parts as f64 - 0.5) * 0.999;
                let (x, y) = (x as f64 + part(n % parts), y as f64 + part(n / parts));
                let Some((p, normal)) = s.spot(x, y) else {
                    continue;
                };
                let start = add(p, mul(normal, 0.5));
                // Under another brush, where nobody sees it.
                if walls.buried(start, normal, s.item) {
                    continue;
                }
                let l = lamps.at(&walls, p, normal, NOTHING);
                sum = add(sum, l);
                found += 1.0;
            }
            if found > 0.0 {
                mul(sum, 1.0 / found)
            } else {
                NONE
            }
        };
        (0..s.spots[0]).map(one).collect()
    };
    let mut light = vec![NONE; width * height];
    for (i, row) in share(rows.len(), stop, &row)? {
        let (s, y) = rows[i];
        let [left, top] = sides[s].place;
        let at = (top + y) * width + left;
        light[at..at + row.len()].copy_from_slice(&row);
    }
    // Spots nobody sees take the light next to them, or their dark would show at the edges.
    for s in &sides {
        spread(&mut light, width, s);
    }

    let cube = |i: usize| -> [[f64; 3]; 6] {
        let p = &props[i];
        let item = &scene.items[p.item as usize];
        let (low, high) = model_box(&p.model);
        let at = item.origin.unwrap_or_default();
        let place = |v: Vec3| add(at, mul(turned(v, item.angles), item.scale));
        let middle = mul(add(low, high), 0.5);
        let half = mul(sub(high, low), 0.5);
        // Things on a wall can have their middle inside it.
        let tries = (0..7).map(|n| {
            let mut v = middle;
            if let Some(n) = usize::checked_sub(n, 1) {
                v[n / 2] += (half[n / 2] + 4.0) * [1.0, -1.0][n % 2];
            }
            place(v)
        });
        let free = tries
            .into_iter()
            .find(|v| !walls.buried(*v, [0.3, 0.4, 0.866], p.item));
        let v = free.unwrap_or(place(middle));
        std::array::from_fn(|n| {
            let mut way = [0.0; 3];
            way[n / 2] = [1.0, -1.0][n % 2];
            lamps.at(&walls, v, way, p.item)
        })
    };
    let mut lit = Vec::with_capacity(props.len() * PROP);
    for (i, cube) in share(props.len(), stop, &cube)? {
        lit.push(scene.items[props[i].item as usize].key);
        lit.extend(cube.iter().flatten().map(|n| (*n as f32).to_bits()));
    }
    let faces = sides.iter().flat_map(|s| {
        let how = if s.grid.is_some() { 3 } else { s.axis as u32 };
        let float = |n: f64| (n as f32).to_bits();
        [
            s.key,
            s.number,
            how,
            s.place[0] as u32,
            s.place[1] as u32,
            s.spots[0] as u32,
            s.spots[1] as u32,
            float(s.start[0]),
            float(s.start[1]),
            float(s.step),
        ]
    });
    Some(Baked {
        lamps: lamps.all.len(),
        step,
        width,
        height,
        sheet: light.into_iter().map(packed).collect(),
        faces: faces.collect(),
        props: lit,
    })
}

fn spread(light: &mut [[f64; 3]], width: usize, s: &Side) {
    let [w, h] = s.spots;
    let place = |x: usize, y: usize| (s.place[1] + y) * width + s.place[0] + x;
    let mut empty: Vec<(usize, usize)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|(x, y)| light[place(*x, *y)][0] < 0.0)
        .collect();
    for _ in 0..3 {
        let mut found = Vec::new();
        empty.retain(|&(x, y)| {
            let (mut sum, mut n) = ([0.0; 3], 0.0);
            for y in y.saturating_sub(1)..(y + 2).min(h) {
                for x in x.saturating_sub(1)..(x + 2).min(w) {
                    let l = light[place(x, y)];
                    if l[0] >= 0.0 {
                        sum = add(sum, l);
                        n += 1.0;
                    }
                }
            }
            if n > 0.0 {
                found.push((place(x, y), mul(sum, 1.0 / n)));
            }
            n == 0.0
        });
        if found.is_empty() {
            break;
        }
        found.into_iter().for_each(|(at, l)| light[at] = l);
    }
}

#[cfg(test)]
mod tests {
    use super::packed;

    #[test]
    fn light_survives_packing() {
        for c in [
            [0.0; 3],
            [1.0; 3],
            [0.5, 0.25, 0.1],
            [7.99, 0.0, 3.0],
            [0.01, 0.002, 0.0],
        ] {
            let n = packed(c);
            let scale = 2f64.powi((n >> 27) as i32 - 15 - 9);
            for (i, want) in c.iter().enumerate() {
                let got = f64::from(n >> (i * 9) & 511) * scale;
                assert!(
                    (got - want).abs() < 0.01 * c[0].max(c[2]).max(0.01),
                    "{c:?} {got}"
                );
            }
        }
    }
}
