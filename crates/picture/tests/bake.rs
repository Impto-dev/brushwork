//! Light on every surface, for the 3D view.

use content::Content;
use edit::{apply, new_map, Command};
use picture::bake::{bake, Ask, Baked, FACE};
use picture::Store;
use scene::math::{dot, Vec3};
use std::collections::HashSet;
use vmf::Document;

const FINE: Ask = Ask {
    fine: true,
    shadows: true,
    off: false,
};

fn add(map: &Document, c: Command) -> (Document, Vec<u32>) {
    let done = apply(map, &c).unwrap();
    (done.map, done.changed.into_iter().collect())
}

fn block(map: &Document, low: Vec3, high: Vec3) -> (Document, Vec<u32>) {
    let material = "wall".into();
    add(
        map,
        Command::AddBlock {
            low,
            high,
            material,
        },
    )
}

/// A room with its floor at 16 and one lamp at 128, 128, 120.
fn room(values: &[(&str, &str)]) -> Document {
    let room = Command::Room {
        low: [0.0; 3],
        high: [256.0, 256.0, 160.0],
        wall: 16.0,
        material: "wall".into(),
    };
    let all = [("_light", "255 255 255 200"), ("_quadratic_attn", "1")];
    let lamp = Command::AddEntity {
        class: "light".into(),
        origin: [128.0, 128.0, 120.0],
        values: all
            .iter()
            .chain(values)
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    };
    add(&add(&new_map(), room).0, lamp).0
}

fn light(map: &Document, ask: Ask) -> Baked {
    let (scene, store) = (scene::build(map), Default::default());
    bake(&scene, &Content::default(), &store, &ask, &|| false).unwrap()
}

/// The light at a point, on the side that faces `up` there, found the way the 3D view does it.
fn at(map: &Document, b: &Baked, p: Vec3, up: Vec3) -> f64 {
    let scene = scene::build(map);
    for f in scene.faces.as_chunks::<4>().0 {
        let v = |i: u32| &scene.vertices[scene.indices[(f[1] + i) as usize] as usize * 9..][..6];
        let three = |v: &[f32]| [v[0], v[1], v[2]].map(f64::from);
        let normal = three(&v(0)[3..]);
        let item = &scene.items[f[0] as usize];
        let within = (0..3).all(|n| p[n] >= item.low[n] - 0.1 && p[n] <= item.high[n] + 0.1);
        let level = (dot(normal, p) - dot(normal, three(v(0)))).abs() < 0.1;
        if dot(normal, up) < 0.99 || !within || !level {
            continue;
        }
        let mut faces = b.faces.as_chunks::<FACE>().0.iter();
        let found = faces.find(|r| r[0] == item.key && r[1] == f[3]).unwrap();
        let float = |i: usize| f64::from(f32::from_bits(found[i]));
        let axis = found[2] as usize;
        let place = |n: usize| (p[(axis + 1 + n) % 3] - float(7 + n)) / float(9);
        let (x, y) = (place(0).round() as usize, place(1).round() as usize);
        assert!(x < found[5] as usize && y < found[6] as usize);
        let spot = b.sheet[(found[4] as usize + y) * b.width + found[3] as usize + x];
        return f64::from(spot & 511) * 2f64.powi((spot >> 27) as i32 - 24);
    }
    panic!("no side there");
}

const UP: Vec3 = [0.0, 0.0, 1.0];

#[test]
fn a_lamp_lights_the_floor_most_right_below_it() {
    let map = room(&[]);
    for fine in [true, false] {
        let b = light(&map, Ask { fine, ..FINE });
        assert_eq!((b.lamps, b.step), (1, 16.0));
        let (near, far) = (
            at(&map, &b, [128.0, 128.0, 16.0], UP),
            at(&map, &b, [20.0, 20.0, 16.0], UP),
        );
        // 200 of 255 at 100 units, and this is 104 away.
        assert!((0.65..0.95).contains(&near), "{near}");
        assert!(far < near * 0.5 && far > 0.05, "{far}");
    }
}

#[test]
fn only_things_that_never_move_throw_shadows() {
    let map = room(&[]);
    let spot = [128.0, 128.0, 16.0];
    let bright = at(&map, &light(&map, FINE), spot, UP);
    let (table, keys) = block(&map, [96.0, 96.0, 60.0], [160.0, 160.0, 70.0]);
    let tie = |class: &str| {
        let (keys, class) = (keys.clone(), class.into());
        add(&table, Command::Tie { keys, class }).0
    };
    for (map, dark) in [
        (&table, true),
        (&tie("func_detail"), true),
        (&tie("func_door"), false),
    ] {
        let now = at(map, &light(map, FINE), spot, UP);
        assert_eq!(now < bright * 0.4, dark, "{now} of {bright}");
    }
    let soft = Ask {
        shadows: false,
        ..FINE
    };
    assert!(at(&table, &light(&table, soft), spot, UP) > bright * 0.9);
}

#[test]
fn the_sun_comes_from_the_sky_whatever_is_above_it() {
    let sun = Command::AddEntity {
        class: "light_environment".into(),
        origin: [128.0, 128.0, 100.0],
        values: [("_light", "255 255 255 255"), ("pitch", "-90")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .to_vec(),
    };
    let map = add(&room(&[("_light", "0 0 0 0")]), sun).0;
    let spot = [128.0, 128.0, 16.0];
    assert!(at(&map, &light(&map, FINE), spot, UP) < 0.01);
    // The ceiling becomes sky, with something far above it.
    let scene = scene::build(&map);
    let roof = scene.items.iter().find(|i| i.low[2] > 100.0 && i.sides > 0);
    let paint = Command::Paint {
        faces: Vec::new(),
        keys: vec![roof.unwrap().key],
        material: "tools/toolsskybox".into(),
    };
    let open = add(&map, paint).0;
    let (open, _) = block(&open, [0.0, 0.0, 900.0], [256.0, 256.0, 916.0]);
    assert!(at(&open, &light(&open, FINE), spot, UP) > 0.9);
}

#[test]
fn no_dark_line_where_a_wall_stands_on_the_floor() {
    let map = room(&[]);
    // The floor goes on below this wall, where it is dark.
    let (with, _) = block(&map, [40.0, 16.0, 0.0], [56.0, 240.0, 160.0]);
    let (map_light, with_light) = (light(&map, FINE), light(&with, FINE));
    for x in [57.0, 60.0, 64.0, 80.0] {
        let p = [x, 128.0, 16.0];
        let (a, b) = (at(&map, &map_light, p, UP), at(&with, &with_light, p, UP));
        assert!(b > a * 0.8, "at {x}: {b} instead of {a}");
    }
    let behind = at(&with, &with_light, [24.0, 128.0, 16.0], UP);
    assert!(behind < 0.12, "{behind}");
}

#[test]
fn lamps_that_start_off_and_maps_without_lamps() {
    let map = room(&[("spawnflags", "1"), ("targetname", "lamp")]);
    let none = light(&map, FINE);
    assert!(none.lamps == 0 && none.sheet.is_empty());
    assert_eq!(light(&map, Ask { off: true, ..FINE }).lamps, 1);
}

#[test]
fn it_can_be_stopped() {
    let scene = scene::build(&room(&[]));
    let store = std::sync::Mutex::new(Store::default());
    assert!(bake(&scene, &Content::default(), &store, &FINE, &|| true).is_none());
}

#[test]
fn places_in_the_sheet_never_overlap() {
    let (map, _) = block(&room(&[]), [30.0, 40.0, 0.0], [77.0, 91.0, 33.0]);
    let b = light(&map, FINE);
    assert_eq!(b.sheet.len(), b.width * b.height);
    let mut taken = HashSet::new();
    for f in b.faces.as_chunks::<FACE>().0 {
        for y in f[4]..f[4] + f[6] {
            for x in f[3]..f[3] + f[5] {
                assert!((x as usize) < b.width && (y as usize) < b.height);
                assert!(taken.insert((x, y)));
            }
        }
    }
}

#[test]
fn big_and_empty_maps_do_not_take_forever() {
    let (far, _) = block(&room(&[]), [-16000.0; 3], [16000.0, 16000.0, -15000.0]);
    let b = light(&far, FINE);
    assert!(b.sheet.len() < 4_500_000 && b.width <= 4096 && b.height <= 4096);
    assert_eq!(light(&new_map(), FINE).lamps, 0);
}
