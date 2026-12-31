//! Numbers and lines on top of a picture.

use crate::draw::{Canvas, NOTHING};
use crate::shot::Shot;
use crate::{Picture, FINE};
use font8x8::legacy::BASIC_LEGACY;
use scene::math::*;
use scene::{Kind, Scene};
use std::collections::HashMap;

fn dot_at(p: &mut Picture, x: i32, y: i32, color: [u8; 3], strength: f32) {
    if x < 0 || y < 0 || x as usize >= p.width || y as usize >= p.height {
        return;
    }
    let i = (y as usize * p.width + x as usize) * 3;
    for (old, new) in p.data[i..i + 3].iter_mut().zip(color) {
        *old = (f32::from(*old) * (1.0 - strength) + f32::from(new) * strength) as u8;
    }
}

/// White letters on a dark strip.
pub fn write(p: &mut Picture, x: i32, y: i32, text: &str) {
    let wide = text.len() as i32 * 8;
    for dy in -1..9 {
        for dx in -1..=wide {
            dot_at(p, x + dx, y + dy, [0; 3], 0.7);
        }
    }
    for (n, c) in text.bytes().enumerate() {
        let shape = BASIC_LEGACY.get(c as usize).copied().unwrap_or_default();
        for (dy, line) in shape.iter().enumerate() {
            for dx in (0..8).filter(|d| line >> d & 1 == 1) {
                dot_at(p, x + n as i32 * 8 + dx, y + dy as i32, [255; 3], 1.0);
            }
        }
    }
}

pub fn paste(
    p: &mut Picture,
    x: usize,
    y: usize,
    size: usize,
    from: &dyn Fn(usize, usize) -> [u8; 3],
) {
    for dy in 0..size {
        for dx in 0..size {
            dot_at(p, (x + dx) as i32, (y + dy) as i32, from(dx, dy), 1.0);
        }
    }
}

/// Lines with the map's own numbers along the edges.
pub fn grid(shot: &Shot, across: f64, p: &mut Picture) {
    let unit = shot.width as f64 / across;
    let mut step = 8.0;
    while step * unit < 56.0 {
        step *= 2.0;
    }
    let (right, up, _) = shot.axes();
    let middle = [shot.width as f64 / 2.0, shot.height as f64 / 2.0];
    // Which number of the map grows along this way in the picture, and in which direction.
    let along = |way: Vec3| {
        let n = (0..3).max_by(|a, b| way[*a].abs().total_cmp(&way[*b].abs()));
        let n = n.unwrap_or(0);
        (n, way[n].signum())
    };
    for (way, half, vertical) in [(right, middle[0], true), (mul(up, -1.0), middle[1], false)] {
        let (axis, sign) = along(way);
        let start = shot.to[axis] - sign * half / unit;
        let end = shot.to[axis] + sign * half / unit;
        let (low, high) = (start.min(end), start.max(end));
        let mut at = (low / step).ceil() * step;
        while at <= high {
            let pixel = ((at - start) * sign * unit) as i32;
            let strength = if at == 0.0 { 0.75 } else { 0.28 };
            let length = if vertical { p.height } else { p.width };
            for i in 0..length as i32 {
                let (x, y) = if vertical { (pixel, i) } else { (i, pixel) };
                dot_at(p, x, y, [255; 3], strength);
            }
            let name = format!("{}{at}", ["x", "y", "z"][axis]);
            let (x, y) = if vertical {
                (pixel + 3, 3)
            } else {
                (3, pixel + 3)
            };
            write(p, x, y, &name);
            at += step;
        }
    }
    p.grid = Some(step);
}

/// Writes the number of each thing in the middle of what can be seen of it.
pub fn numbers(scene: &Scene, canvas: &mut Canvas, p: &mut Picture) {
    let mut seen: HashMap<u32, [u64; 3]> = HashMap::new();
    for (n, item) in canvas.item.iter().enumerate() {
        if *item != NOTHING {
            let s = seen.entry(*item).or_default();
            s[0] += 1;
            s[1] += (n % canvas.width) as u64;
            s[2] += (n / canvas.width) as u64;
        }
    }
    // Large things first, so small ones end up on top.
    let mut order: Vec<_> = seen.into_iter().collect();
    order.sort_by_key(|(item, s)| (std::cmp::Reverse(s[0]), *item));
    let mut taken: Vec<[i32; 4]> = Vec::new();
    for (item, [count, x, y]) in order {
        let i = &scene.items[item as usize];
        let least = if i.kind == Kind::Brush { 900 } else { 30 };
        if count < least {
            continue;
        }
        let text = i.key.to_string();
        let wide = text.len() as i32 * 8;
        let x = (x / count) as i32 / FINE as i32 - wide / 2;
        let mut y = (y / count) as i32 / FINE as i32 - 4;
        // Moves down until it covers no other number.
        let hits = |y: i32, t: &[i32; 4]| {
            x < t[0] + t[2] + 3 && t[0] < x + wide + 3 && (y - t[1]).abs() < 11
        };
        for _ in 0..6 {
            if !taken.iter().any(|t| hits(y, t)) {
                break;
            }
            y += 11;
        }
        if taken.iter().any(|t| hits(y, t)) {
            continue;
        }
        taken.push([x, y, wide, 8]);
        write(p, x, y, &text);
    }
}
