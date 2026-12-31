use content::solid::Solid;
use edit::{apply, new_map, Command};
use fall::{fall, rest, Ask, Way};
use std::sync::Arc;
use vmf::Document;

type Vec3 = [f64; 3];

/// Every model in these tests is a crate of 40, with its origin at the bottom.
fn crates(_: &str) -> Option<Arc<Solid>> {
    let side = [-20.0, 20.0f32];
    let mut points = Vec::new();
    for x in side {
        for y in side {
            points.extend([[x, y, 0.0], [x, y, 40.0]]);
        }
    }
    Some(Arc::new(Solid {
        parts: vec![points],
    }))
}

fn run(map: &mut Document, command: Command) -> u32 {
    let done = apply(map, &command).unwrap();
    *map = done.map;
    done.select
        .unwrap_or_default()
        .first()
        .copied()
        .unwrap_or(0)
}

fn block(map: &mut Document, low: Vec3, high: Vec3, material: &str) -> u32 {
    let material = material.into();
    let block = Command::AddBlock {
        low,
        high,
        material,
    };
    run(map, block)
}

fn prop(map: &mut Document, origin: Vec3, angles: &str) -> u32 {
    let values = [("model", "models/crate.mdl"), ("angles", angles)];
    let values = values.map(|(k, v)| (k.into(), v.into())).to_vec();
    let class = "prop_physics".into();
    let add = Command::AddEntity {
        class,
        origin,
        values,
    };
    run(map, add)
}

/// A floor with its top at 0.
fn floor() -> Document {
    let mut map = new_map();
    block(
        &mut map,
        [-512.0, -512.0, -16.0],
        [512.0, 512.0, 0.0],
        "brick/a",
    );
    map
}

fn origin(map: &Document, key: u32) -> Vec3 {
    let s = scene::build(map);
    s.items
        .iter()
        .find(|i| i.key == key)
        .unwrap()
        .origin
        .unwrap()
}

fn angles(map: &Document, key: u32) -> Vec3 {
    let s = scene::build(map);
    s.items.iter().find(|i| i.key == key).unwrap().angles
}

fn settle(map: &mut Document, keys: &[u32], way: Way, lean: bool) -> usize {
    let (list, lost) = rest(map, &crates, keys, way, lean);
    run(map, Command::Each { list });
    lost
}

fn near(a: Vec3, b: Vec3, by: f64) {
    let off = (0..3).any(|i| (a[i] - b[i]).abs() > by);
    assert!(!off, "{a:?} is not {b:?}");
}

#[test]
fn goes_straight_down_onto_the_floor_and_onto_each_other() {
    let mut map = floor();
    let high = prop(&mut map, [100.0, 50.0, 300.0], "0 30 0");
    let low = prop(&mut map, [110.0, 50.0, 90.0], "0 0 0");
    assert_eq!(settle(&mut map, &[high, low], Way::Down, false), 0);
    near(origin(&map, low), [110.0, 50.0, 0.0], 0.1);
    near(origin(&map, high), [100.0, 50.0, 40.0], 0.1);
    near(angles(&map, high), [0.0, 30.0, 0.0], 0.01);
}

#[test]
fn comes_out_of_the_floor_and_stays_when_it_touches() {
    let mut map = floor();
    let sunk = prop(&mut map, [0.0, 0.0, -10.0], "0 0 0");
    settle(&mut map, &[sunk], Way::Down, false);
    near(origin(&map, sunk), [0.0, 0.0, 0.0], 0.1);
    let mut low = map.clone();
    block(
        &mut low,
        [-512.0, -512.0, 160.0],
        [512.0, 512.0, 176.0],
        "brick/a",
    );
    let high = prop(&mut low, [200.0, 0.0, 130.0], "0 0 0");
    assert_eq!(settle(&mut low, &[high], Way::Down, false), 0);
    near(origin(&low, high), [200.0, 0.0, 0.0], 0.1);
    let (again, _) = rest(&map, &crates, &[sunk], Way::Down, false);
    assert!(again.iter().all(|s| s.matrix[11].abs() < 0.1), "{again:?}");
}

#[test]
fn goes_to_the_ceiling_and_the_nearest_wall() {
    let mut map = floor();
    block(
        &mut map,
        [-512.0, -512.0, 256.0],
        [512.0, 512.0, 272.0],
        "brick/a",
    );
    block(
        &mut map,
        [-512.0, 200.0, 0.0],
        [512.0, 216.0, 256.0],
        "brick/a",
    );
    let key = prop(&mut map, [0.0, 100.0, 0.0], "0 0 0");
    settle(&mut map, &[key], Way::Wall, false);
    near(origin(&map, key), [0.0, 180.0, 0.0], 0.1);
    settle(&mut map, &[key], Way::Up, false);
    near(origin(&map, key), [0.0, 180.0, 216.0], 0.1);
}

#[test]
fn leans_with_a_slope_when_asked() {
    let mut map = new_map();
    let (low, high) = ([-256.0, -256.0, 0.0], [256.0, 256.0, 128.0]);
    let up = edit::Way {
        axis: 0,
        back: false,
    };
    let material = "brick/a".into();
    let ramp = Command::Ramp {
        low,
        high,
        up,
        material,
    };
    run(&mut map, ramp);
    let key = prop(&mut map, [0.0, 0.0, 300.0], "0 0 0");
    let mut flat = map.clone();
    settle(&mut flat, &[key], Way::Down, false);
    near(angles(&flat, key), [0.0; 3], 0.01);
    settle(&mut map, &[key], Way::Down, true);
    let slope = (128.0f64 / 512.0).atan().to_degrees();
    let turned = angles(&map, key).map(|a| (a + 180.0).rem_euclid(360.0) - 180.0);
    near(turned, [-slope, 0.0, 0.0], 0.1);
    // Its bottom lies on the slope.
    let at = origin(&map, key);
    assert!((at[2] - (at[0] + 256.0) / 4.0).abs() < 0.2, "{at:?}");
}

#[test]
fn ignores_what_you_walk_through() {
    let mut map = floor();
    let trigger = block(
        &mut map,
        [-64.0, -64.0, 50.0],
        [64.0, 64.0, 60.0],
        "brick/a",
    );
    let class = "trigger_once".into();
    let keys = vec![trigger];
    run(&mut map, Command::Tie { keys, class });
    let clip = "tools/toolsplayerclip";
    block(&mut map, [-64.0, -64.0, 70.0], [64.0, 64.0, 80.0], clip);
    let key = prop(&mut map, [0.0, 0.0, 200.0], "0 0 0");
    settle(&mut map, &[key], Way::Down, false);
    near(origin(&map, key), [0.0; 3], 0.1);
}

#[test]
fn says_when_there_is_nothing_below() {
    let mut map = floor();
    let key = prop(&mut map, [2000.0, 0.0, 100.0], "0 0 0");
    assert_eq!(settle(&mut map, &[key], Way::Down, false), 1);
    near(origin(&map, key), [2000.0, 0.0, 100.0], 0.0);
}

fn ask(keys: Vec<u32>) -> Ask {
    Ask {
        keys,
        ..Ask::default()
    }
}

#[test]
fn falls_and_lies_still() {
    let mut map = floor();
    let keys: Vec<u32> = (0..6)
        .map(|i| {
            prop(
                &mut map,
                [i as f64 * 9.0, 0.0, 60.0 + i as f64 * 50.0],
                "0 0 20",
            )
        })
        .collect();
    let out = fall(&map, &crates, &ask(keys.clone()), &|| false).unwrap();
    assert_eq!(out.lost, 0);
    assert_eq!(out.poses.len(), out.moments * 6 * 7);
    assert!(out.moments < 600, "{}", out.moments);
    // The first moment is the map as it was.
    assert_eq!(&out.poses[..3], &[0.0, 0.0, 60.0]);
    let list = out.steps();
    let last = &out.poses[(out.moments - 1) * 42..];
    run(&mut map, Command::Each { list });
    for (n, key) in keys.iter().enumerate() {
        let at = origin(&map, *key);
        near(at, [0, 1, 2].map(|i| f64::from(last[n * 7 + i])), 0.02);
        assert!(at[2] > -0.5 && at[2] < 200.0, "{at:?}");
    }
    let same = fall(&map, &crates, &ask(keys), &|| false).unwrap();
    let moved = (0..6).map(|n| {
        let end = (same.moments - 1) * 42 + n * 7;
        (same.poses[n * 7 + 2] - same.poses[end + 2]).abs()
    });
    // They lie still, so nothing more happens.
    assert!(moved.fold(0.0, f32::max) < 1.0);
}

#[test]
fn another_try_falls_another_way() {
    let mut map = floor();
    let key = prop(&mut map, [0.0, 0.0, 200.0], "10 0 20");
    let end = |seed| {
        let ask = Ask {
            seed,
            push: 100.0,
            ..ask(vec![key])
        };
        let out = fall(&map, &crates, &ask, &|| false).unwrap();
        out.poses[(out.moments - 1) * 7..].to_vec()
    };
    assert_eq!(end(1), end(1));
    assert_ne!(end(1), end(2));
}

#[test]
fn props_already_there_move_only_when_asked() {
    let mut map = floor();
    let there = prop(&mut map, [0.0, 0.0, 0.0], "0 0 0");
    let key = prop(&mut map, [19.0, 0.0, 300.0], "0 0 0");
    let out = fall(&map, &crates, &ask(vec![key]), &|| false).unwrap();
    assert_eq!(out.keys, [key]);
    let others = Ask {
        others: true,
        ..ask(vec![key])
    };
    let out = fall(&map, &crates, &others, &|| false).unwrap();
    assert_eq!(out.keys, [key, there]);
}

#[test]
fn what_falls_out_of_the_map_goes_back() {
    let mut map = floor();
    let key = prop(&mut map, [600.0, 0.0, 100.0], "0 0 0");
    let out = fall(&map, &crates, &ask(vec![key]), &|| false).unwrap();
    assert_eq!(out.lost, 1);
    near(origin(&map, key), [600.0, 0.0, 100.0], 0.0);
    assert!(out.steps()[0].matrix[11].abs() < 1e-6);
    assert!(fall(&map, &crates, &ask(vec![]), &|| false).is_err());
    assert!(fall(&map, &crates, &ask(vec![key]), &|| true).is_err());
}

#[test]
fn knows_what_a_prop_must_be() {
    use fall::class;
    assert_eq!(
        class("prop_physics", true, true, false, false),
        Some("prop_static")
    );
    assert_eq!(
        class("prop_physics", true, true, true, false),
        Some("prop_dynamic_override")
    );
    assert_eq!(
        class("prop_physics", false, true, false, false),
        Some("prop_dynamic_override")
    );
    assert_eq!(class("prop_static", true, false, false, false), None);
    assert_eq!(
        class("prop_static", true, true, false, true),
        Some("prop_physics")
    );
    assert_eq!(class("prop_static", true, false, false, true), None);
    assert_eq!(class("prop_physics", true, true, false, true), None);
}
