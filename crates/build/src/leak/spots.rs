//! Finds good places for reflection pictures. The game gives every shiny thing the picture that
//! was taken nearest to it, so each room and each open place needs one.

use super::{read, Doors, Node, Space, OUT};
use scene::math::*;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use vmf::Document;

/// A picture is good for what can be seen from it up to here.
const REACH: f64 = 1536.0;
/// Nobody comes where there is no lamp, prop or anything else in this distance.
const LIVED: f64 = 768.0;
/// About where eyes are.
const EYES: f64 = 72.0;
/// Lower than this is no place to be.
const LOWEST: f64 = 48.0;
/// The narrowest and the most columns to look at.
const STEP: f64 = 96.0;
const COLUMNS: f64 = 96.0;
/// How many places are tried for each picture, and for how many points at most.
const TRIES: usize = 12;
const CHECKS: usize = 300;
/// A corner that no picture sees is not worth one of its own.
const WORTH: usize = 4;
/// In a big map it has to be this part of all the floor: one in so many.
const PART: usize = 100;
/// After so many tries for nothing in a row, the rest is corners.
const TIRED: usize = 8;
const MOST: usize = 64;
const LONGEST: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Spots {
    /// Where pictures are missing.
    pub at: Vec<Vec3>,
    /// The map has a hole, so nobody can say what is inside.
    pub open: bool,
}

/// Places without a picture. `have` is where the map takes pictures already.
pub fn find(
    map: &Document,
    have: &[Vec3],
    see_through: &dyn Fn(&str) -> bool,
    stop: &dyn Fn() -> bool,
) -> Spots {
    let until = Instant::now() + LONGEST;
    let m = read(&map.as_built(), see_through);
    let Some(space) = Space::new(&m.walls) else {
        return Spots::default();
    };
    let inside = match insides(&space, &m.things) {
        Ok(i) => i,
        Err(()) => {
            return Spots {
                at: Vec::new(),
                open: true,
            }
        }
    };
    let mut points = standing(&space, &inside);
    points.retain(|p| {
        m.things.iter().any(|t| {
            let d = sub(t.at, *p);
            dot(d, d) < LIVED * LIVED
        })
    });
    let clear = |a: Vec3, b: Vec3| {
        let d = sub(a, b);
        dot(d, d) < REACH * REACH && !space.blocks(a, b)
    };
    let mut left: Vec<Vec3> = points
        .iter()
        .filter(|p| !have.iter().any(|h| clear(*h, **p)))
        .copied()
        .collect();
    let worth = WORTH.max(points.len() / PART);
    let (mut at, mut tired) = (Vec::new(), 0);
    while tired < TIRED
        && left.len() >= worth
        && at.len() < MOST
        && Instant::now() < until
        && !stop()
    {
        // Those with much around them first. Looking through walls is quick, so that picks a few.
        let skip = left.len().div_ceil(1500);
        let mut near: Vec<(usize, Vec3)> = left
            .iter()
            .step_by(skip)
            .map(|p| {
                let close = left.iter().step_by(skip).filter(|q| {
                    let d = sub(*p, **q);
                    dot(d, d) < REACH * REACH / 9.0
                });
                (close.count(), *p)
            })
            .collect();
        near.sort_by_key(|n| std::cmp::Reverse(n.0));
        let every = near.len().div_ceil(TRIES * 4).max(1);
        let some = near.iter().step_by(every).take(TRIES);
        let skip = left.len().div_ceil(CHECKS);
        let best = some
            .map(|(_, p)| {
                let seen = left.iter().step_by(skip).filter(|q| clear(*p, **q));
                // Of those that see as much, the one in the middle.
                let (n, far) = seen.fold((0, 0.0), |(n, far), q| {
                    let d = sub(*p, *q);
                    (n + 1, far + dot(d, d).sqrt())
                });
                (n, far / f64::from(n.max(1)), *p)
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        let Some((_, _, p)) = best else { break };
        let before = left.len();
        left.retain(|q| !clear(p, *q) && *q != p);
        if before - left.len() >= worth {
            at.push(p);
            tired = 0;
        } else {
            tired += 1;
        }
    }
    Spots { at, open: false }
}

/// The pieces of space that people can be in. An error when they are open to the outside.
fn insides(space: &Space, things: &[super::Thing]) -> Result<HashSet<usize>, ()> {
    let doors = Doors::new(space);
    let mut ways: HashMap<usize, Vec<usize>> = HashMap::new();
    for d in doors.doors.iter().filter(|d| !d.shape.is_empty()) {
        let [a, b] = d.nodes;
        ways.entry(a).or_default().push(b);
        ways.entry(b).or_default().push(a);
    }
    let air = |n: &usize| matches!(space.nodes.get(*n), Some(Node::Air));
    let leaf = |p: Vec3| {
        let within = (0..3).all(|n| p[n] > space.low[n] && p[n] < space.high[n]);
        within.then(|| space.leaf(p))
    };
    let mut done: HashSet<usize> = HashSet::new();
    let mut inside = HashSet::new();
    for t in things {
        let Some(start) = leaf(t.at).filter(|n| air(n) && !done.contains(n)) else {
            continue;
        };
        let mut room = HashSet::from([start]);
        let mut next = vec![start];
        while let Some(n) = next.pop() {
            for to in ways.get(&n).into_iter().flatten() {
                if *to == OUT {
                    return Err(());
                }
                if air(to) && room.insert(*to) {
                    next.push(*to);
                }
            }
        }
        // The small copy of the world far away is in a room of its own. Nobody goes there.
        let far_away = things
            .iter()
            .any(|t| t.class == "sky_camera" && leaf(t.at).is_some_and(|n| room.contains(&n)));
        if !far_away {
            inside.extend(&room);
        }
        done.extend(room);
    }
    Ok(inside)
}

/// Points at eye height above every floor, in even steps.
fn standing(space: &Space, inside: &HashSet<usize>) -> Vec<Vec3> {
    let wide = (0..2).map(|i| space.high[i] - space.low[i]);
    let step = (wide.fold(0.0, f64::max) / COLUMNS).max(STEP);
    let count = |i: usize| ((space.high[i] - space.low[i]) / step) as usize;
    let mut out = Vec::new();
    for x in 0..count(0) {
        for y in 0..count(1) {
            let at = |i: usize, n: usize| (space.low[i] + (n as f64 + 0.5) * step).round() + 0.25;
            let (x, y) = (at(0, x), at(1, y));
            let mut air = Vec::new();
            space.column(0, [x, y], (space.low[2], space.high[2]), &mut air);
            air.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Pieces above each other are one place.
            let mut rooms: Vec<(f64, f64)> = Vec::new();
            for (low, high, leaf) in air {
                if !inside.contains(&leaf) {
                    continue;
                }
                match rooms.last_mut() {
                    Some(r) if low - r.1 < 0.1 => r.1 = high,
                    _ => rooms.push((low, high)),
                }
            }
            for (low, high) in rooms.into_iter().filter(|r| r.1 - r.0 >= LOWEST) {
                let z = low + EYES.min((high - low) / 2.0);
                out.push([x.floor(), y.floor(), z.round()]);
            }
        }
    }
    out
}

impl Space {
    /// Whether a wall is between two points.
    fn blocks(&self, a: Vec3, b: Vec3) -> bool {
        let mut next = vec![(0, a, b)];
        while let Some((node, a, b)) = next.pop() {
            match &self.nodes[node] {
                Node::Wall => return true,
                Node::Air => {}
                Node::Cut { plane, front, back } => {
                    let (x, y) = (dot(a, plane.0) - plane.1, dot(b, plane.0) - plane.1);
                    if x >= 0.0 && y >= 0.0 {
                        next.push((*front, a, b));
                    } else if x <= 0.0 && y <= 0.0 {
                        next.push((*back, a, b));
                    } else {
                        let m = add(a, mul(sub(b, a), x / (x - y)));
                        let (first, second) = if x > 0.0 {
                            (front, back)
                        } else {
                            (back, front)
                        };
                        next.push((*first, a, m));
                        next.push((*second, m, b));
                    }
                }
            }
        }
        false
    }

    /// The pieces of air along a line straight up, with their lowest and highest point.
    fn column(
        &self,
        node: usize,
        at: [f64; 2],
        (low, high): (f64, f64),
        out: &mut Vec<(f64, f64, usize)>,
    ) {
        match &self.nodes[node] {
            Node::Wall => {}
            Node::Air => out.push((low, high, node)),
            Node::Cut { plane, front, back } => {
                let far = |z: f64| dot([at[0], at[1], z], plane.0) - plane.1;
                let (x, y) = (far(low), far(high));
                if x >= 0.0 && y >= 0.0 {
                    self.column(*front, at, (low, high), out);
                } else if x <= 0.0 && y <= 0.0 {
                    self.column(*back, at, (low, high), out);
                } else {
                    let m = low + (high - low) * x / (x - y);
                    let (a, b) = if x > 0.0 {
                        (front, back)
                    } else {
                        (back, front)
                    };
                    self.column(*a, at, (low, m), out);
                    self.column(*b, at, (m, high), out);
                }
            }
        }
    }
}
