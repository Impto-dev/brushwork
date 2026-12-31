//! Fills triangles. Several threads each fill their own strip of the picture.

use crate::shot::{Lens, Shot};
use crate::skin::Skin;
use scene::math::*;
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub at: Vec3,
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub blend: f32,
}

pub struct Triangle {
    pub points: [Point; 3],
    pub skin: usize,
    /// What it belongs to, for the numbers on the picture.
    pub item: u32,
    /// Shown faintly, because the game does not show it.
    pub ghost: bool,
}

pub const NOTHING: u32 = u32::MAX;

/// A picture that still knows what is where.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub color: Vec<[f32; 3]>,
    /// Larger is nearer.
    pub depth: Vec<f32>,
    pub item: Vec<u32>,
    pub normal: Vec<[f32; 3]>,
}

/// Turns places in the map into places in the picture.
#[derive(Clone, Copy)]
pub struct Camera {
    pub from: Vec3,
    right: Vec3,
    up: Vec3,
    pub ahead: Vec3,
    scale: f64,
    eye: bool,
    middle: [f64; 2],
}

const NEAR: f64 = 2.0;

impl Camera {
    pub fn new(shot: &Shot, width: usize, height: usize) -> Camera {
        let (right, up, ahead) = shot.axes();
        Camera {
            from: shot.from,
            right,
            up,
            ahead,
            scale: shot.scale(width),
            eye: matches!(shot.lens, Lens::Eye(_)),
            middle: [width as f64 / 2.0, height as f64 / 2.0],
        }
    }

    /// Place in the picture, and one over the distance.
    pub fn see(&self, p: Vec3) -> Option<(f64, f64, f64)> {
        let d = sub(p, self.from);
        let far = dot(d, self.ahead);
        if far < NEAR * 0.999 {
            return None;
        }
        let w = if self.eye { 1.0 / far } else { 1.0 };
        let x = self.middle[0] + dot(d, self.right) * self.scale * w;
        let y = self.middle[1] - dot(d, self.up) * self.scale * w;
        Some((x, y, w))
    }

    fn depth(&self, p: Vec3) -> f64 {
        let far = dot(sub(p, self.from), self.ahead);
        if self.eye {
            1.0 / far
        } else {
            1.0 - far / 200_000.0
        }
    }

    /// The place in the map behind a pixel.
    pub fn place(&self, x: f64, y: f64, depth: f32) -> Vec3 {
        let far = if self.eye {
            1.0 / f64::from(depth)
        } else {
            (1.0 - f64::from(depth)) * 200_000.0
        };
        let k = if self.eye { far } else { 1.0 } / self.scale;
        let side = mul(self.right, (x - self.middle[0]) * k);
        let up = mul(self.up, (self.middle[1] - y) * k);
        add(add(self.from, mul(self.ahead, far)), add(side, up))
    }

    pub fn toward(&self, p: Vec3) -> Vec3 {
        if self.eye {
            sub(self.from, p)
        } else {
            mul(self.ahead, -1.0)
        }
    }
}

/// A corner in the picture. Everything but `x` and `y` is divided by the distance.
#[derive(Clone, Copy)]
struct Corner {
    x: f32,
    y: f32,
    /// One over the distance, depth, normal, texture place, blend.
    rest: [f32; 8],
}

struct Flat {
    corners: [Corner; 3],
    skin: usize,
    item: u32,
    ghost: bool,
    /// The inside of a brush that is cut open.
    inside: bool,
    far: f32,
}

/// Keeps the part of the shape where `side` is not below zero.
fn clip(shape: &[Point], side: &dyn Fn(Vec3) -> f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(shape.len() + 1);
    for (i, a) in shape.iter().enumerate() {
        let b = &shape[(i + 1) % shape.len()];
        let (da, db) = (side(a.at), side(b.at));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let t = da / (da - db);
            let k = t as f32;
            out.push(Point {
                at: mix(a.at, b.at, t),
                normal: std::array::from_fn(|n| a.normal[n] + (b.normal[n] - a.normal[n]) * k),
                uv: std::array::from_fn(|n| a.uv[n] + (b.uv[n] - a.uv[n]) * k),
                blend: a.blend + (b.blend - a.blend) * k,
            });
        }
    }
    out
}

fn flatten(t: &Triangle, skin: &Skin, camera: &Camera, cut: Option<f64>, out: &mut Vec<Flat>) {
    let [a, b, c] = t.points.map(|p| p.at);
    let front = dot(cross(sub(b, a), sub(c, a)), camera.toward(a)) > 0.0;
    let inside = !front && !skin.two_sided;
    if inside && (cut.is_none() || t.ghost) {
        return;
    }
    let mut shape = t.points.to_vec();
    if let Some(cut) = cut {
        shape = clip(&shape, &|p| cut - p[2]);
    }
    let near = |p: Vec3| dot(sub(p, camera.from), camera.ahead) - NEAR;
    if shape.iter().any(|p| near(p.at) < 0.0) {
        shape = clip(&shape, &near);
    }
    let turn = if front { 1.0 } else { -1.0 };
    let corners: Option<Vec<Corner>> = shape
        .iter()
        .map(|p| {
            let (x, y, w) = camera.see(p.at)?;
            let (n, k) = (p.normal.map(|n| n * turn), w as f32);
            let [u, v] = p.uv;
            Some(Corner {
                x: x as f32,
                y: y as f32,
                rest: [
                    k,
                    camera.depth(p.at) as f32,
                    n[0] * k,
                    n[1] * k,
                    n[2] * k,
                    u * k,
                    v * k,
                    p.blend * k,
                ],
            })
        })
        .collect();
    let Some(corners) = corners else {
        return;
    };
    for i in 2..corners.len() {
        let corners = [corners[0], corners[i - 1], corners[i]];
        out.push(Flat {
            corners,
            skin: t.skin,
            item: t.item,
            ghost: t.ghost,
            inside,
            far: corners.iter().map(|c| c.rest[1]).sum(),
        });
    }
}

/// Fixed light from above, so every direction of a side looks a little different.
pub fn plain(n: [f32; 3]) -> f32 {
    0.76 + 0.24 * n[2] + 0.1 * n[0].abs() - 0.04 * n[1]
}

struct Strip<'a> {
    from: usize,
    color: &'a mut [[f32; 3]],
    depth: &'a mut [f32],
    item: &'a mut [u32],
    normal: &'a mut [[f32; 3]],
}

const INSIDE: [f32; 3] = [0.16, 0.17, 0.2];

fn fill(t: &Flat, skin: &Skin, width: usize, s: &mut Strip, through: bool) {
    let [a, b, c] = t.corners;
    let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
    if area.abs() < 1e-6 || !area.is_finite() {
        return;
    }
    let rows = s.depth.len() / width;
    let span = |v: [f32; 3], from: usize, most: usize| {
        let low = v[0].min(v[1]).min(v[2]) - from as f32;
        let high = v[0].max(v[1]).max(v[2]) - from as f32;
        (
            (low - 0.5).ceil().max(0.0) as usize,
            ((high + 0.5).ceil().max(0.0) as usize).min(most),
        )
    };
    let (x0, x1) = span([a.x, b.x, c.x], 0, width);
    let (y0, y1) = span([a.y, b.y, c.y], s.from, rows);
    // How much each value grows for one pixel to the right and one down.
    let grow = |i: usize| {
        let (db, dc) = (b.rest[i] - a.rest[i], c.rest[i] - a.rest[i]);
        let right = (db * (c.y - a.y) - dc * (b.y - a.y)) / area;
        let down = (dc * (b.x - a.x) - db * (c.x - a.x)) / area;
        (right, down)
    };
    let slopes: [(f32, f32); 8] = std::array::from_fn(grow);
    let edges = [(b, c), (c, a), (a, b)];
    for row in y0..y1 {
        let y = (row + s.from) as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let inside = edges.iter().all(|(p, q)| {
                ((q.x - p.x) * (y - p.y) - (px - p.x) * (q.y - p.y)) * area.signum() >= 0.0
            });
            if !inside {
                continue;
            }
            let i = row * width + x;
            let at = |n: usize| a.rest[n] + slopes[n].0 * (px - a.x) + slopes[n].1 * (y - a.y);
            let depth = at(1);
            if depth <= s.depth[i] {
                continue;
            }
            if t.inside {
                (s.depth[i], s.color[i], s.item[i]) = (depth, INSIDE, t.item);
                s.normal[i] = [0.0; 3];
                continue;
            }
            let w = at(0);
            let k = 1.0 / w;
            let uv = [at(5) * k, at(6) * k];
            // The texture's place one pixel further says how blurred it should be.
            let step = |n: usize, slope: usize| {
                let pick = |s: (f32, f32)| if slope == 0 { s.0 } else { s.1 };
                (pick(slopes[5 + n]) - uv[n] * pick(slopes[0])) * k
            };
            let step = (step(0, 0).hypot(step(1, 0))).max(step(0, 1).hypot(step(1, 1)));
            let color = skin.at(uv, step, at(7) * k);
            if skin.alpha_test && color[3] < 0.5 {
                continue;
            }
            let normal = [at(2) * k, at(3) * k, at(4) * k];
            let rgb = [color[0], color[1], color[2]];
            if through {
                let alpha = if t.ghost { 0.3 } else { color[3] };
                let light = plain(normal);
                for (n, new) in rgb.iter().enumerate() {
                    s.color[i][n] += (new * light - s.color[i][n]) * alpha;
                }
                if alpha > 0.2 {
                    s.item[i] = t.item;
                }
            } else {
                (s.depth[i], s.color[i], s.item[i]) = (depth, rgb, t.item);
                s.normal[i] = normal;
            }
        }
    }
}

pub fn threads() -> usize {
    // Leave some of the computer free.
    let cores = thread::available_parallelism().map_or(4, |n| n.get());
    cores.saturating_sub(2).clamp(1, 16)
}

/// Draws the solid things, then lets `between` change the picture, then draws glass on top.
pub fn draw(
    triangles: &[Triangle],
    skins: &[Arc<Skin>],
    camera: &Camera,
    cut: Option<f64>,
    canvas: &mut Canvas,
    between: &dyn Fn(&mut Canvas),
) {
    let mut flats = Vec::with_capacity(triangles.len());
    for t in triangles {
        flatten(t, &skins[t.skin], camera, cut, &mut flats);
    }
    let see_through = |f: &Flat| f.ghost || (skins[f.skin].translucent && !f.inside);
    let (mut glass, solid): (Vec<Flat>, Vec<Flat>) = flats.into_iter().partition(see_through);
    glass.sort_by(|a, b| a.far.total_cmp(&b.far));
    pass(&solid, skins, canvas, false);
    between(canvas);
    pass(&glass, skins, canvas, true);
}

fn pass(flats: &[Flat], skins: &[Arc<Skin>], canvas: &mut Canvas, through: bool) {
    let width = canvas.width;
    let rows = canvas.height.div_ceil(threads() * 2).max(1);
    let size = rows * width;
    let strips = canvas
        .color
        .chunks_mut(size)
        .zip(canvas.depth.chunks_mut(size))
        .zip(canvas.item.chunks_mut(size))
        .zip(canvas.normal.chunks_mut(size));
    thread::scope(|scope| {
        for (n, (((color, depth), item), normal)) in strips.enumerate() {
            let mut strip = Strip {
                from: n * rows,
                color,
                depth,
                item,
                normal,
            };
            scope.spawn(move || {
                for f in flats {
                    fill(f, &skins[f.skin], width, &mut strip, through);
                }
            });
        }
    });
}
