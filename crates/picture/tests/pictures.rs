use content::Content;
use edit::{apply, new_map, Command};
use picture::{take, Picture, Plan, Shot, Store};
use scene::math::Vec3;
use std::collections::HashSet;
use vmf::Document;

fn add(map: &Document, c: Command) -> Document {
    apply(map, &c).unwrap().map
}

fn room() -> Document {
    let room = Command::Room {
        low: [0.0; 3],
        high: [256.0, 256.0, 160.0],
        wall: 16.0,
        material: "wall".into(),
    };
    add(&new_map(), room)
}

fn block(map: &Document, low: Vec3, high: Vec3, material: &str) -> Document {
    add(
        map,
        Command::AddBlock {
            low,
            high,
            material: material.into(),
        },
    )
}

fn entity(map: &Document, class: &str, origin: Vec3, values: &[(&str, &str)]) -> Document {
    let values = values
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    add(
        map,
        Command::AddEntity {
            class: class.into(),
            origin,
            values,
        },
    )
}

fn shoot(map: &Document, shot: &Shot) -> Picture {
    take(
        &scene::build(map),
        &Content::default(),
        &mut Store::default(),
        shot,
        &HashSet::new(),
    )
}

fn at(p: &Picture, x: usize, y: usize) -> [i32; 3] {
    let i = (y * p.width + x) * 3;
    [0, 1, 2].map(|c| i32::from(p.data[i + c]))
}

fn bright(p: &Picture, x: usize, y: usize) -> i32 {
    at(p, x, y).iter().sum()
}

#[test]
fn cutting_the_roof_off_shows_what_is_inside() {
    let map = block(&room(), [100.0, 100.0, 16.0], [156.0, 156.0, 60.0], "crate");
    let mut shot = Shot::plan([0.0; 3], [256.0, 256.0, 160.0], Plan::Top, 300, 300);
    let closed = shoot(&map, &shot);
    // The middle and a corner of the room look the same under a roof.
    assert_eq!(at(&closed, 142, 142), at(&closed, 80, 80));
    shot.cut = Some(120.0);
    let open = shoot(&map, &shot);
    assert_ne!(at(&open, 142, 142), at(&open, 80, 80));
    assert_eq!(open.png()[..4], *b"\x89PNG");
}

#[test]
fn near_things_hide_far_ones() {
    let map = block(
        &new_map(),
        [100.0, -20.0, -20.0],
        [110.0, 20.0, 20.0],
        "near",
    );
    let both = block(&map, [200.0, -90.0, -90.0], [210.0, 90.0, 90.0], "far");
    let shot = Shot::new([0.0; 3], [1.0, 0.0, 0.0], 300, 300);
    assert_eq!(
        at(&shoot(&map, &shot), 150, 150),
        at(&shoot(&both, &shot), 150, 150)
    );
    assert_ne!(
        at(&shoot(&map, &shot), 90, 150),
        at(&shoot(&both, &shot), 90, 150)
    );
    // From behind it is the other way around.
    let back = Shot::new([400.0, 0.0, 0.0], [0.0; 3], 300, 300);
    assert_ne!(
        at(&shoot(&both, &back), 150, 150),
        at(&shoot(&map, &back), 150, 150)
    );
}

#[test]
fn light_falls_and_walls_throw_shadows() {
    let mut shot = Shot::new([40.0, 40.0, 80.0], [200.0, 200.0, 16.0], 300, 200);
    shot.lit = true;
    let dark = shoot(&room(), &shot);
    assert!(dark.data.iter().all(|n| *n < 8));
    let lamp = [("_light", "255 255 255 200"), ("_quadratic_attn", "1")];
    let lit = entity(&room(), "light", [200.0, 200.0, 120.0], &lamp);
    let without = shoot(&lit, &shot);
    assert!(bright(&without, 150, 100) > 150);
    let table = block(&lit, [180.0, 180.0, 60.0], [220.0, 220.0, 70.0], "wall");
    let mut under = Shot::plan([0.0; 3], [256.0, 256.0, 160.0], Plan::Top, 300, 300);
    (under.lit, under.cut) = (true, Some(50.0));
    // Straight above the table's middle, on the floor below it.
    let (x, y) = (230, 70);
    assert!(bright(&shoot(&table, &under), x, y) * 2 < bright(&shoot(&lit, &under), x, y));
}

#[test]
fn strange_maps_still_give_a_picture() {
    let far = block(&new_map(), [-16000.0; 3], [16000.0; 3], "big");
    let inside = Shot::new([0.0; 3], [1.0, 1.0, 1.0], 64, 64);
    let down = Shot::new([0.0; 3], [0.0, 0.0, -1.0], 64, 64);
    for map in [&new_map(), &far] {
        for shot in [&inside, &down] {
            let mut shot = *shot;
            for (cut, lit) in [(None, false), (Some(0.0), true), (Some(-99999.0), true)] {
                (shot.cut, shot.lit, shot.labels) = (cut, lit, true);
                assert_eq!(shoot(map, &shot).data.len(), 64 * 64 * 3);
            }
        }
    }
}
