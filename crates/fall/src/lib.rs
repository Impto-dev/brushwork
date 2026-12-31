//! Lets things come to rest: straight down onto what is under them, or falling and tumbling as in
//! the game. It only works out where things end up. Changing the map is left to `edit::Command::Each`.

use content::solid::Solid;
use edit::Step;
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use rapier3d::parry::query::{cast_shapes, contact, ShapeCastOptions};
use rapier3d::prelude::*;
use scene::{Item, Kind, Scene};
use serde::Deserialize;
use std::sync::Arc;
use vmf::Document;

/// What a model is made of when things bump into it.
pub type Shapes<'a> = &'a dyn Fn(&str) -> Option<Arc<Solid>>;

/// We work in metres, as the physics engine likes it best.
const METRE: f32 = 1.0 / 0.0254;
/// How fast things fall in the game, in map units.
const GRAVITY: f32 = 600.0;
/// Longer than any map.
const FAR: f32 = 40000.0 / METRE;
/// Things may be this deep in each other and still count as touching.
const TOUCH: f32 = 0.06 / METRE;
/// Pictures for each second of falling.
pub const RATE: usize = 60;
const LONGEST: usize = 12 * RATE;
const MOST: usize = 400;

/// A way along one of the axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    Down,
    Up,
    /// Whichever wall is closest.
    Wall,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    pub keys: Vec<u32>,
    /// From 0, like a sandbag, to 1, like a ball.
    pub bounce: f32,
    /// Speed sideways at the start, in map units a second.
    pub push: f32,
    /// Props that were there already can be knocked over too.
    pub others: bool,
    /// Another number gives another fall.
    pub seed: u32,
}

/// Where everything is at every moment of a fall.
#[derive(Debug)]
pub struct Fall {
    pub keys: Vec<u32>,
    /// Place and turn of each thing, 7 numbers, for every moment. The first is where they were.
    pub poses: Vec<f32>,
    pub moments: usize,
    /// How many fell out of the map. They stay where they were.
    pub lost: usize,
}

/// Something with a shape, in metres around the middle of what we look at.
struct Thing {
    key: u32,
    at: Pose,
    parts: Vec<SharedShape>,
}

impl Thing {
    fn bounds(&self) -> Aabb {
        let mut all = Aabb::new_invalid();
        self.parts
            .iter()
            .for_each(|p| all.merge(&p.compute_aabb(&self.at)));
        all
    }
}

/// The map as things to bump into.
struct Room<'a> {
    map: &'a Document,
    scene: Scene,
    shapes: Shapes<'a>,
    middle: [f64; 3],
}

impl Room<'_> {
    fn new<'a>(map: &'a Document, shapes: Shapes<'a>, keys: &[u32]) -> Room<'a> {
        let scene = scene::build(map);
        let first = scene.items.iter().find(|i| keys.contains(&i.key));
        let middle = first.map_or([0.0; 3], |i| {
            std::array::from_fn(|n| ((i.low[n] + i.high[n]) / 2.0).round())
        });
        Room {
            map,
            scene,
            shapes,
            middle,
        }
    }

    fn point(&self, p: [f64; 3]) -> Vector {
        let [x, y, z] = std::array::from_fn(|n| ((p[n] - self.middle[n]) as f32) / METRE);
        Vector::new(x, y, z)
    }

    fn pose(&self, item: &Item) -> Pose {
        let [pitch, yaw, roll] = item.angles.map(|n| n.to_radians() as f32);
        let turn = Rotation::from_rotation_z(yaw)
            * Rotation::from_rotation_y(pitch)
            * Rotation::from_rotation_x(roll);
        Pose::from_parts(self.point(item.origin.unwrap_or_default()), turn)
    }

    /// `chosen` things always have a shape, also when nothing would bump into them in the game.
    fn thing(&self, index: usize, chosen: bool) -> Option<Thing> {
        let item = &self.scene.items[index];
        if item.hidden && !chosen {
            return None;
        }
        let children = || {
            let all = self.scene.items.iter().enumerate();
            all.filter(|(_, i)| i.parent == Some(index))
        };
        let brush = |i: usize| self.brush(i, chosen);
        let (at, parts) = if item.kind == Kind::Brush {
            (Pose::identity(), brush(index).into_iter().collect())
        } else if children().next().is_some() {
            if !chosen && passes(&item.label) {
                return None;
            }
            let parts = children().filter_map(|(i, _)| brush(i)).collect();
            (Pose::identity(), parts)
        } else if !item.model.is_empty() {
            let none = item.values.iter().any(|(k, v)| k == "solid" && v == "0");
            if !chosen && (none || !item.label.starts_with("prop_")) {
                return None;
            }
            (self.pose(item), self.prop(item)?)
        } else if chosen {
            // A player start stands with its feet on the spot. Other things float a bit.
            let player = item.label.starts_with("info_player");
            let (low, high) = if player { (0.0, 72.0) } else { (-8.0, 8.0) };
            let half = Vector::new(8.0, 8.0, (high - low) / 2.0) / METRE;
            let up = Vector::new(0.0, 0.0, (high + low) / 2.0 / METRE);
            let shape = SharedShape::cuboid(half.x, half.y, half.z);
            let at = Pose::from_translation(self.point(item.origin?));
            let parts = vec![(Pose::from_translation(up), shape)];
            (at, vec![SharedShape::compound(parts)])
        } else {
            return None;
        };
        (!parts.is_empty()).then_some(Thing {
            key: item.key,
            at,
            parts,
        })
    }

    fn prop(&self, item: &Item) -> Option<Vec<SharedShape>> {
        let solid = (self.shapes)(&item.model)?;
        let size = item.scale as f32 / METRE;
        let part = |points: &Vec<[f32; 3]>| {
            let points: Vec<Vector> = points
                .iter()
                .map(|p| Vector::new(p[0], p[1], p[2]) * size)
                .collect();
            hull(&points)
        };
        Some(solid.parts.iter().map(part).collect())
    }

    fn brush(&self, index: usize, chosen: bool) -> Option<SharedShape> {
        let s = &self.scene;
        let item = &s.items[index];
        let open = |m: &usize| open_material(&s.materials[*m]);
        if item.hidden || item.broken || (!chosen && item.materials.iter().all(open)) {
            return None;
        }
        let place = |p: &[f32]| self.point([p[0].into(), p[1].into(), p[2].into()]);
        let solid = self.map.find(item.key)?;
        let bent = |b: &vmf::Block| b.blocks("dispinfo").next().is_some();
        if solid.blocks("side").any(bent) {
            let mut points = Vec::new();
            for f in s
                .faces
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|f| f[0] == index as u32)
            {
                let (from, to) = (f[1] as usize, (f[1] + f[2]) as usize);
                let corner = |i: &u32| place(&s.vertices[*i as usize * 9..]);
                points.extend(s.indices[from..to].iter().map(corner));
            }
            let count = points.len() as u32 / 3;
            let triangles = (0..count).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
            return SharedShape::trimesh(points, triangles).ok();
        }
        let [first, count] = item.edges;
        let ends = s.edges[first * 6..(first + count) * 6]
            .as_chunks::<3>()
            .0
            .iter();
        let points: Vec<Vector> = ends.map(|p| place(p)).collect();
        (points.len() > 3).then(|| hull(&points))
    }

    /// The things to move, and everything else they could bump into within `reach` of them.
    fn split(&self, keys: &[u32], reach: Vector) -> (Vec<Thing>, Vec<Thing>) {
        let (mut chosen, mut rest) = (Vec::new(), Vec::new());
        let mut all = Aabb::new_invalid();
        let top = |i: &Item| i.parent.is_none();
        for (n, item) in self.scene.items.iter().enumerate().filter(|i| top(i.1)) {
            if !keys.contains(&item.key) {
                rest.push(n);
            } else if let Some(t) = self.thing(n, true) {
                all.merge(&t.bounds());
                chosen.push(t);
            }
        }
        all.mins -= reach;
        all.maxs += reach;
        // The box in the map says enough to leave most things out before their shape is made.
        let near = |n: &usize| {
            let i = &self.scene.items[*n];
            let room = if i.model.is_empty() { 1.0 } else { 512.0 };
            let low = self.point(i.low.map(|n| n - room));
            let high = self.point(i.high.map(|n| n + room));
            all.intersects(&Aabb::new(low, high))
        };
        let rest = rest.into_iter().filter(near);
        let rest = rest.filter_map(|n| self.thing(n, false));
        (
            chosen,
            rest.filter(|t| all.intersects(&t.bounds())).collect(),
        )
    }
}

/// What to do to the map to get something from one place to another.
fn step(middle: [f64; 3], key: u32, from: &Pose, to: &Pose) -> Step {
    // The numbers are small and the map is large, so this is worked out in full.
    let turn = |q: Rotation, v: [f64; 3]| {
        let [x, y, z, w] = q.to_array().map(f64::from);
        let c = |a: [f64; 3], b: [f64; 3]| scene::math::cross(a, b);
        let t = c([x, y, z], v).map(|n| n * 2.0);
        let u = c([x, y, z], t);
        [0, 1, 2].map(|i| v[i] + w * t[i] + u[i])
    };
    let by = (to.rotation * from.rotation.inverse()).normalize();
    let still = by.w.abs() > 0.999_999_9;
    let place = |p: &Pose| {
        let p = p.translation.to_array();
        [0, 1, 2].map(|i| middle[i] + f64::from(p[i] * METRE))
    };
    let (a, b) = (place(from), place(to));
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let columns = if still {
        axes
    } else {
        axes.map(|v| turn(by, v))
    };
    let moved = if still { a } else { turn(by, a) };
    let mut matrix = [0.0; 12];
    for r in 0..3 {
        (0..3).for_each(|c| matrix[r * 4 + c] = columns[c][r]);
        matrix[r * 4 + 3] = b[r] - moved[r];
    }
    Step {
        key,
        matrix,
        class: None,
    }
}

/// The smallest shape without dents around some points. Flat things become a thin box.
fn hull(points: &[Vector]) -> SharedShape {
    SharedShape::convex_hull(points).unwrap_or_else(|| {
        let all = Aabb::from_points(points.iter().copied());
        let half = all.half_extents().max(Vector::splat(0.25 / METRE));
        let shape = SharedShape::cuboid(half.x, half.y, half.z);
        SharedShape::compound(vec![(Pose::from_translation(all.center()), shape)])
    })
}

/// Entities made of brushes that you walk through.
fn passes(class: &str) -> bool {
    let ways = [
        "trigger_",
        "func_illusionary",
        "func_areaportal",
        "func_dust",
        "func_smoke",
        "func_precipitation",
        "func_occluder",
        "func_viscluster",
        "func_ladder",
        "func_water",
        "env_",
    ];
    let class = class.to_lowercase();
    ways.iter().any(|w| class.starts_with(w))
}

/// Surfaces that stop only players, or nothing at all.
fn open_material(name: &str) -> bool {
    let tools = [
        "trigger",
        "hint",
        "skip",
        "clip",
        "areaportal",
        "occluder",
        "blocklight",
        "block_los",
        "blockbullets",
        "fog",
        "ladder",
        "origin",
    ];
    let name = name.to_lowercase();
    let tool = name.strip_prefix("tools/tools");
    tool.is_some_and(|t| tools.iter().any(|w| t.contains(w))) || name.contains("water")
}

/// Moves each thing one way until it touches something, without tipping it over. `lean` lays it
/// flat on a slope. Things that already touch stay. Gives back what to change, and how many had
/// nothing in their way.
pub fn rest(
    map: &Document,
    shapes: Shapes,
    keys: &[u32],
    way: Way,
    lean: bool,
) -> (Vec<Step>, usize) {
    let room = Room::new(map, shapes, keys);
    let side = if way == Way::Wall { FAR } else { 4.0 };
    let up = if way == Way::Wall { 4.0 } else { FAR };
    let (mut chosen, mut around) = room.split(keys, Vector::new(side, side, up));
    let ways: Vec<Vector> = match way {
        Way::Down => vec![-Vector::Z],
        Way::Up => vec![Vector::Z],
        Way::Wall => vec![Vector::X, -Vector::X, Vector::Y, -Vector::Y],
    };
    // The one in front goes first, so the next can land on it.
    let front = |t: &Thing| {
        let b = t.bounds();
        if way == Way::Up {
            -b.maxs.z
        } else {
            b.mins.z
        }
    };
    chosen.sort_by(|a, b| front(a).total_cmp(&front(b)));
    let (mut steps, mut lost) = (Vec::new(), 0);
    for mut thing in chosen {
        let from = thing.at;
        let hits = ways.iter().filter_map(|w| land(&thing, &around, *w));
        match hits.min_by(|a, b| a.far.abs().total_cmp(&b.far.abs())) {
            None => lost += 1,
            Some(hit) => {
                thing.at.translation += hit.way * hit.far;
                let slope = hit.normal.dot(-hit.way);
                if lean && slope > 0.5 && slope < 0.9999 {
                    let start = thing.at;
                    let turn = Rotation::from_rotation_arc(-hit.way, hit.normal);
                    let middle = thing.bounds().center();
                    let high = thing.bounds().half_extents().length() * 2.0;
                    thing.at.rotation = turn * start.rotation;
                    thing.at.translation =
                        middle + turn * (start.translation - middle) - hit.way * high;
                    match land(&thing, &around, hit.way) {
                        Some(again) => thing.at.translation += again.way * again.far,
                        None => thing.at = start,
                    }
                }
                if (thing.at.translation - from.translation).length() > 1e-4 {
                    steps.push(step(room.middle, thing.key, &from, &thing.at));
                }
            }
        }
        around.push(thing);
    }
    (steps, lost)
}

struct Landing {
    way: Vector,
    far: f32,
    /// Which way the surface faces.
    normal: Vector,
}

/// How far a thing can go. Something that is stuck is pulled out first,
/// the shortest way: up out of a floor, or down out of a ceiling.
fn land(thing: &Thing, around: &[Thing], way: Vector) -> Option<Landing> {
    let stuck = |by: f32| {
        let at = Pose::from_parts(thing.at.translation - way * by, thing.at.rotation);
        pairs(thing, around, &at, Vector::ZERO).any(|(p, a, q)| {
            let deep = contact(&at, &**p, &a.at, &**q, 0.0).ok().flatten();
            deep.is_some_and(|c| c.dist < -TOUCH)
        })
    };
    let size = thing.bounds().half_extents().length() * 2.0;
    let tries = [0.0, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0].map(|n| n / METRE);
    let back = tries
        .into_iter()
        .filter(|n| *n <= size)
        .flat_map(|n| [n, -n])
        .find(|n| !stuck(*n))?;
    let start = Pose::from_parts(thing.at.translation - way * back, thing.at.rotation);
    let mut best: Option<Landing> = None;
    for (p, a, q) in pairs(thing, around, &start, way * FAR) {
        let options = ShapeCastOptions {
            max_time_of_impact: best.as_ref().map_or(FAR, |b| b.far + back),
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
            ..Default::default()
        };
        let hit = cast_shapes(&start, way, &**p, &a.at, Vector::ZERO, &**q, options);
        let Some(hit) = hit.ok().flatten() else {
            continue;
        };
        let normal = a.at.rotation * hit.normal2;
        // It only slides along this.
        if normal.dot(-way) < 0.02 {
            continue;
        }
        let far = hit.time_of_impact - back;
        if best.as_ref().is_none_or(|b| far < b.far) {
            best = Some(Landing { way, far, normal });
        }
    }
    best
}

type Pair<'a> = (&'a SharedShape, &'a Thing, &'a SharedShape);

/// Parts that could touch while a thing moves.
fn pairs<'a>(
    thing: &'a Thing,
    around: &'a [Thing],
    at: &Pose,
    along: Vector,
) -> impl Iterator<Item = Pair<'a>> {
    let mut all = Aabb::new_invalid();
    let at = *at;
    let end = Pose::from_parts(at.translation + along, at.rotation);
    for p in &thing.parts {
        all.merge(&p.compute_aabb(&at));
        all.merge(&p.compute_aabb(&end));
    }
    let near = around.iter().filter(move |a| all.intersects(&a.bounds()));
    near.flat_map(move |a| {
        a.parts.iter().flat_map(move |q| {
            let box_q = q.compute_aabb(&a.at);
            thing.parts.iter().filter_map(move |p| {
                let mut path = p.compute_aabb(&at);
                path.merge(&p.compute_aabb(&end));
                path.intersects(&box_q).then_some((p, a, q))
            })
        })
    })
}

/// Lets props fall until they lie still. `stop` is asked now and then whether to give up.
pub fn fall(
    map: &Document,
    shapes: Shapes,
    ask: &Ask,
    stop: &dyn Fn() -> bool,
) -> Result<Fall, String> {
    let room = Room::new(map, shapes, &ask.keys);
    let is_prop = |key: &u32| {
        let item = room.scene.items.iter().find(|i| i.key == *key);
        item.is_some_and(|i| !i.model.is_empty() && i.sides == 0)
    };
    let keys: Vec<u32> = ask.keys.iter().copied().filter(is_prop).collect();
    if keys.is_empty() {
        return Err("Select one or more props first.".into());
    }
    let wide = 8.0 + ask.push / METRE * 4.0;
    let (mut moving, mut around) = room.split(&keys, Vector::new(wide, wide, FAR));
    if moving.is_empty() {
        return Err("The game does not have these props.".into());
    }
    let chosen = moving.len();
    if ask.others {
        let (more, still) = around.into_iter().partition(|t| is_prop(&t.key));
        around = still;
        moving.extend::<Vec<Thing>>(more);
    }
    if moving.len() > MOST {
        return Err(format!("That is too many at once. Try {MOST} or fewer."));
    }

    let mut world = PhysicsWorld::new();
    world.gravity = Vector::new(0.0, 0.0, -GRAVITY / METRE);
    world.integration_parameters.dt = 1.0 / RATE as f32;
    let bounce = ask.bounce.clamp(0.0, 1.0) * 0.8;
    let collider = |shape: &SharedShape| {
        ColliderBuilder::new(shape.clone())
            .friction(0.7)
            .restitution(bounce)
            .density(400.0)
    };
    let mut floor = f32::MAX;
    for thing in &around {
        floor = floor.min(thing.bounds().mins.z);
        let body = world.insert_body(RigidBodyBuilder::fixed().pose(thing.at));
        thing.parts.iter().for_each(|p| {
            world.insert_collider(collider(p), Some(body));
        });
    }
    let mut dice = Dice(ask.seed.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995);
    let bodies: Vec<RigidBodyHandle> = (moving.iter().enumerate())
        .map(|(n, thing)| {
            let mut body = RigidBodyBuilder::dynamic()
                .pose(thing.at)
                .ccd_enabled(true)
                .linear_damping(0.05)
                .angular_damping(0.4);
            if n < chosen {
                let angle = dice.next() * std::f32::consts::PI;
                let way = Vector::new(angle.cos(), angle.sin(), 0.0);
                body = body.linvel(way * ask.push / METRE);
                if ask.seed > 0 || ask.push > 0.0 {
                    body = body.angvel(Vector::new(dice.next(), dice.next(), dice.next()));
                }
            } else {
                body = body.sleeping(true);
            }
            let body = world.insert_body(body);
            thing.parts.iter().for_each(|p| {
                world.insert_collider(collider(p), Some(body));
            });
            body
        })
        .collect();

    let mut poses = Vec::new();
    let mut keep = |world: &PhysicsWorld| {
        for b in &bodies {
            let at = world.bodies[*b].position();
            let p = at.translation.to_array();
            poses.extend([0, 1, 2].map(|i| (room.middle[i] + f64::from(p[i] * METRE)) as f32));
            poses.extend(at.rotation.to_array());
        }
    };
    keep(&world);
    let (mut moments, mut calm) = (1, 0);
    while moments < LONGEST && calm < RATE / 3 {
        if stop() {
            return Err("Stopped.".into());
        }
        world.step();
        keep(&world);
        moments += 1;
        let lies = |b: &RigidBodyHandle| {
            let b = &world.bodies[*b];
            let slow = b.linvel().length() < 0.03 && b.angvel().length() < 0.06;
            b.is_sleeping() || slow || b.translation().z < floor - 20.0
        };
        calm = if bodies.iter().all(lies) { calm + 1 } else { 0 };
    }

    // What fell out of the map goes back to where it was.
    let count = bodies.len();
    let mut lost = 0;
    for (n, b) in bodies.iter().enumerate() {
        if world.bodies[*b].translation().z < floor {
            lost += 1;
            let start: Vec<f32> = poses[n * 7..n * 7 + 7].to_vec();
            for m in 1..moments {
                let at = (m * count + n) * 7;
                poses[at..at + 7].copy_from_slice(&start);
            }
        }
    }
    Ok(Fall {
        keys: moving.iter().map(|t| t.key).collect(),
        poses,
        moments,
        lost,
    })
}

impl Fall {
    /// What to change in the map to have everything as it is at the end.
    pub fn steps(&self) -> Vec<Step> {
        let count = self.keys.len();
        let last = (self.moments - 1) * count;
        let middle = [0, 1, 2].map(|i| f64::from(self.poses[i]));
        let pose = |n: usize| {
            let p = &self.poses[n * 7..n * 7 + 7];
            let v = [0, 1, 2].map(|i| (f64::from(p[i]) - middle[i]) as f32 / METRE);
            Pose::from_parts(v.into(), Rotation::from_xyzw(p[3], p[4], p[5], p[6]))
        };
        let own = |(n, key): (usize, &u32)| step(middle, *key, &pose(n), &pose(last + n));
        self.keys.iter().enumerate().map(own).collect()
    }
}

/// What a prop has to be in the map to stay where it is, or to be knocked over by players.
/// Nothing when it is right already. `named` props are used by other things, and the game forgets
/// the name of a `prop_static`.
pub fn class(now: &str, still: bool, moves: bool, named: bool, push: bool) -> Option<&'static str> {
    let pushable = now.starts_with("prop_physics");
    match (push, pushable) {
        (true, false) if moves => Some("prop_physics"),
        (false, true) if still && !named => Some("prop_static"),
        (false, true) => Some("prop_dynamic_override"),
        _ => None,
    }
}

/// The same numbers each time, between -1 and 1.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}
