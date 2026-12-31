//! Moving, turning and resizing whole things.

use crate::shape::*;
use scene::brush::Axis;
use scene::math::*;
use vmf::Block;

type Rows = [Vec3; 3];

fn parts(m: &[f64; 12]) -> (Rows, Vec3) {
    (
        [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]],
        [m[3], m[7], m[11]],
    )
}

pub fn shift(by: Vec3) -> [f64; 12] {
    [
        1.0, 0.0, 0.0, by[0], 0.0, 1.0, 0.0, by[1], 0.0, 0.0, 1.0, by[2],
    ]
}

/// Turns by these angles, then moves.
pub fn placed(angles: Vec3, by: Vec3) -> [f64; 12] {
    let [a, b, c] = from_angles(angles);
    [
        a[0], a[1], a[2], by[0], b[0], b[1], b[2], by[1], c[0], c[1], c[2], by[2],
    ]
}

fn times(a: &Rows, v: Vec3) -> Vec3 {
    a.map(|row| dot(row, v))
}

/// How texture directions change when points change by `a`.
fn for_axes(a: &Rows) -> Option<Rows> {
    let size = dot(a[0], cross(a[1], a[2]));
    if !size.is_finite() || size.abs() < 1e-9 {
        return None;
    }
    let rows = [cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1])];
    Some(rows.map(|r| mul(r, 1.0 / size)))
}

pub fn around(v: Vec3, axis: Vec3, angle: f64) -> Vec3 {
    let (s, c) = angle.sin_cos();
    let along = mul(axis, dot(axis, v) * (1.0 - c));
    add(add(mul(v, c), mul(cross(axis, v), s)), along)
}

/// Changes a brush, or an entity and its brushes.
pub fn block(b: &mut Block, m: &[f64; 12], texture_lock: bool) -> Result<(), String> {
    if !m.iter().all(|n| n.is_finite()) {
        return Err("That move is too large.".into());
    }
    let (a, by) = parts(m);
    let axes = for_axes(&a).ok_or("That would squash it flat.")?;
    let only_moves = a == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if b.name().eq_ignore_ascii_case("solid") {
        return brush(b, &a, by, &axes, only_moves, texture_lock);
    }
    let point = b.blocks("solid").next().is_none() && b.blocks("hidden").next().is_none();
    if let Some(origin) = b
        .get("origin")
        .and_then(|o| vec3(&o))
        .or(point.then_some([0.0; 3]))
    {
        let to = add(times(&a, origin), by);
        if to.iter().any(|n| n.abs() > EDGE) {
            return Err("That would go past the edge of the map.".into());
        }
        b.set("origin", &spaced(to));
    }
    // A ladder says where its ends are.
    if b.get("classname")
        .is_some_and(|c| c.eq_ignore_ascii_case("func_useableladder"))
    {
        for key in ["point0", "point1"] {
            if let Some(p) = b.get(key).and_then(|t| vec3(&t)) {
                b.set(key, &spaced(add(times(&a, p), by)));
            }
        }
    }
    // Angles only make sense for a pure turn, not for resizing.
    let square = |r: usize, c: usize| (dot(a[r], a[c]) - f64::from(r == c)).abs() < 1e-6;
    let turns = (0..3).all(|r| (0..3).all(|c| square(r, c))) && dot(a[0], cross(a[1], a[2])) > 0.0;
    if point && turns && !only_moves {
        let old = b.get("angles").and_then(|t| vec3(&t)).unwrap_or_default();
        let new = to_angles(&multiply(&a, &from_angles(old)));
        b.set("angles", &spaced(new));
        // Lights keep a second copy of the pitch, with the sign the other way round.
        if b.get("pitch").is_some() {
            b.set("pitch", &number(if new[0] == 0.0 { 0.0 } else { -new[0] }));
        }
    }
    for name in ["solid", "hidden"] {
        for inner in b.blocks_mut(name) {
            if name == "solid" {
                brush(inner, &a, by, &axes, only_moves, texture_lock)?;
            } else {
                for s in inner.blocks_mut("solid") {
                    brush(s, &a, by, &axes, only_moves, texture_lock)?;
                }
            }
        }
    }
    Ok(())
}

fn brush(
    b: &mut Block,
    a: &Rows,
    by: Vec3,
    axes: &Rows,
    only_moves: bool,
    lock: bool,
) -> Result<(), String> {
    if !only_moves && has_terrain(b) {
        return Err("Terrain can only be moved for now, not turned or resized.".into());
    }
    let mirrored = dot(a[0], cross(a[1], a[2])) < 0.0;
    // Without the lock a turned texture could end up edge-on, so turning always carries it along.
    let stretches = a
        .iter()
        .enumerate()
        .all(|(i, row)| (0..3).all(|j| i == j || row[j].abs() < 1e-9));
    let carry = lock || !stretches;
    for side in b.blocks_mut("side") {
        let mut f = Flat::read(side).ok_or("This brush is already damaged.")?;
        f.points = f.points.map(|p| add(times(a, p), by));
        if mirrored {
            f.points.swap(0, 2);
        }
        side.set("plane", &points(f.points));
        if carry {
            for (key, axis) in [("uaxis", f.u), ("vaxis", f.v)] {
                let w = times(axes, mul(axis.dir, 1.0 / axis.scale));
                let Some(dir) = unit(w) else {
                    continue;
                };
                let scale = 1.0 / dot(w, w).sqrt();
                let flip = if axis.scale < 0.0 { -1.0 } else { 1.0 };
                let new = Axis {
                    dir: mul(dir, flip),
                    shift: axis.shift - dot(w, by),
                    scale: scale * flip,
                };
                write_axis(side, key, &new);
            }
        }
        for info in side.blocks_mut("dispinfo") {
            if let Some(start) = info.get("startposition").and_then(|s| vec3(&s)) {
                info.set("startposition", &format!("[{}]", spaced(add(start, by))));
            }
        }
    }
    forget_corners(b);
    Ok(())
}

fn multiply(a: &Rows, b: &Rows) -> Rows {
    let column = |c: usize| [b[0][c], b[1][c], b[2][c]];
    a.map(|row| [0, 1, 2].map(|c| dot(row, column(c))))
}

/// Source turns by roll, then pitch, then yaw.
fn from_angles(angles: Vec3) -> Rows {
    let [p, y, r] = angles.map(f64::to_radians);
    let ((sp, cp), (sy, cy), (sr, cr)) = (p.sin_cos(), y.sin_cos(), r.sin_cos());
    [
        [cp * cy, sr * sp * cy - cr * sy, cr * sp * cy + sr * sy],
        [cp * sy, sr * sp * sy + cr * cy, cr * sp * sy - sr * cy],
        [-sp, sr * cp, cr * cp],
    ]
}

fn to_angles(m: &Rows) -> Vec3 {
    let flat = m[0][0].hypot(m[1][0]);
    let pitch = (-m[2][0]).atan2(flat);
    let (yaw, roll) = if flat > 1e-6 {
        (m[1][0].atan2(m[0][0]), m[2][1].atan2(m[2][2]))
    } else {
        // Looking straight up or down: yaw and roll are the same turn.
        ((-m[0][1]).atan2(m[1][1]), 0.0)
    };
    // Tidy tiny errors, so a quarter turn reads 90 and not 90.000001.
    let tidy = |n: f64| {
        let n = (n.to_degrees() * 1e4).round() / 1e4;
        if n == 0.0 {
            0.0
        } else {
            n
        }
    };
    let whole = |n: f64| tidy(n).rem_euclid(360.0);
    [tidy(pitch), whole(yaw), whole(roll)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_survive_a_round_trip() {
        for angles in [
            [0.0, 90.0, 0.0],
            [30.0, 45.0, 60.0],
            [-89.0, 10.0, 200.0],
            [90.0, 33.0, 0.0],
            [-90.0, 5.0, 0.0],
        ] {
            let m = from_angles(angles);
            let n = from_angles(to_angles(&m));
            for r in 0..3 {
                for c in 0..3 {
                    assert!((m[r][c] - n[r][c]).abs() < 1e-5, "{angles:?}");
                }
            }
        }
    }
}
