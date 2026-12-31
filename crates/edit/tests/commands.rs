use edit::{apply, check, new_map, Command, FaceId};
use scene::math::*;
use scene::{brush, build, build_only};
use std::{collections::HashSet, fs, path::Path};
use vmf::Document;

fn run(map: &Document, c: Command) -> (Document, Vec<u32>) {
    let done = apply(map, &c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    // What the file says is what counts, so read it back.
    let text = done.map.to_bytes();
    let again = Document::parse(&text).unwrap();
    assert!(build(&again).items.iter().all(|i| !i.broken));
    (done.map, done.select.unwrap_or_default())
}

fn block(low: Vec3, high: Vec3) -> (Document, u32) {
    let material = "dev/dev_measuregeneric01b".into();
    let (map, keys) = run(
        &new_map(),
        Command::AddBlock {
            low,
            high,
            material,
        },
    );
    (map, keys[0])
}

fn cube() -> (Document, u32) {
    block([0.0; 3], [64.0, 64.0, 64.0])
}

fn volume(map: &Document) -> f64 {
    let s = build(map);
    let at = |i: u32| {
        let v = &s.vertices[i as usize * 9..];
        [v[0], v[1], v[2]].map(f64::from)
    };
    let tris = s.indices.chunks(3);
    tris.map(|t| dot(at(t[0]), cross(at(t[1]), at(t[2]))) / 6.0)
        .sum()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1.0 + b.abs() * 1e-4, "{a} is not {b}");
}

/// The side of a brush that faces this way.
fn side(map: &Document, key: u32, way: Vec3) -> FaceId {
    let solid = map.find(key).unwrap();
    let sides = brush::sides(solid);
    let best = |s: &brush::Side| dot(s.normal, way);
    let side = (0..sides.len()).max_by(|a, b| best(&sides[*a].1).total_cmp(&best(&sides[*b].1)));
    FaceId {
        key,
        side: side.unwrap(),
    }
}

const UP: Vec3 = [0.0, 0.0, 1.0];

#[test]
fn blocks_are_written_like_hammer_writes_them() {
    let (map, _) = cube();
    let text = String::from_utf8(map.to_bytes()).unwrap();
    assert!(
        text.contains(
            "\r\n\tsolid\r\n\t{\r\n\t\t\"id\" \"2\"\r\n\t\tside\r\n\t\t{\r\n\t\t\t\"id\" \"3\"\r\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("\"plane\" \"(64 64 64) (64 128 64) (128 128 64)\"")
            || text.contains("64 64 64")
    );
    assert!(text.contains("\"uaxis\" \"[1 0 0 0] 0.25\""));
    assert!(!text.replace("\r\n", "").contains('\n'));
    close(volume(&map), 64f64.powi(3));
    assert!(apply(
        &map,
        &Command::AddBlock {
            low: [0.0; 3],
            high: [0.0, 64.0, 64.0],
            material: "a".into()
        }
    )
    .is_err());
    assert!(apply(
        &map,
        &Command::AddBlock {
            low: [0.0; 3],
            high: [99999.0, 64.0, 64.0],
            material: "a".into()
        }
    )
    .is_err());
}

#[test]
fn faces_push_and_pull() {
    let (map, key) = cube();
    let face = side(&map, key, UP);
    let (taller, _) = run(&map, Command::PushFace { face, by: 32.0 });
    close(volume(&taller), 64.0 * 64.0 * 96.0);
    let (shorter, _) = run(&map, Command::PushFace { face, by: -48.0 });
    close(volume(&shorter), 64.0 * 64.0 * 16.0);
    for by in [-64.0, -63.95, -100.0, 99999.0] {
        assert!(
            apply(&map, &Command::PushFace { face, by }).is_err(),
            "{by}"
        );
    }
    let (two, new) = run(&map, Command::Extrude { face, by: 16.0 });
    close(volume(&two), 64.0 * 64.0 * 80.0);
    assert_eq!((build(&two).items.len(), new.len()), (2, 1));
}

#[test]
fn shapes_drawn_on_a_face_pull_out_or_cut_in() {
    let (map, key) = cube();
    let face = side(&map, key, UP);
    let square = vec![
        [16.0, 16.0, 64.0],
        [48.0, 16.0, 64.0],
        [48.0, 48.0, 64.0],
        [16.0, 48.0, 64.0],
    ];
    let draw = |corners: &[Vec3], by| Command::DrawOnFace {
        face,
        corners: corners.to_vec(),
        by,
        material: "a/b".into(),
    };
    let (out, _) = run(&map, draw(&square, 8.0));
    close(volume(&out), 64f64.powi(3) + 32.0 * 32.0 * 8.0);
    let (dent, _) = run(&map, draw(&square, -16.0));
    close(volume(&dent), 64f64.powi(3) - 32.0 * 32.0 * 16.0);
    let (hole, parts) = run(&map, draw(&square, -64.0));
    close(volume(&hole), 64f64.powi(3) - 32.0 * 32.0 * 64.0);
    assert_eq!(parts.len(), 4);
    // Drawn either way round, and as a triangle.
    let turned: Vec<Vec3> = square.iter().rev().copied().collect();
    close(volume(&run(&map, draw(&turned, -16.0)).0), volume(&dent));
    close(
        volume(&run(&map, draw(&square[..3], -16.0)).0),
        64f64.powi(3) - 32.0 * 32.0 * 8.0,
    );
    // A hole drawn over the edge only removes what is there. One beside the brush does nothing.
    let over: Vec<Vec3> = square.iter().map(|p| [p[0] + 32.0, p[1], p[2]]).collect();
    close(
        volume(&run(&map, draw(&over, -64.0)).0),
        64f64.powi(3) - 16.0 * 32.0 * 64.0,
    );
    let beside: Vec<Vec3> = square.iter().map(|p| [p[0] + 320.0, p[1], p[2]]).collect();
    assert!(apply(&map, &draw(&beside, -64.0)).is_err());
}

#[test]
fn cutting_and_hollowing_lose_nothing() {
    let (map, key) = cube();
    let cut = Command::Cut {
        keys: vec![key],
        point: [32.0; 3],
        normal: [1.0, 1.0, 0.3],
    };
    let (two, parts) = run(&map, cut);
    close(volume(&two), 64f64.powi(3));
    assert_eq!(parts.len(), 2);
    assert!(apply(
        &map,
        &Command::Cut {
            keys: vec![key],
            point: [99.0; 3],
            normal: UP
        }
    )
    .is_err());
    let (room, walls) = run(
        &map,
        Command::Hollow {
            keys: vec![key],
            wall: 8.0,
        },
    );
    close(volume(&room), 64f64.powi(3) - 48f64.powi(3));
    assert_eq!(walls.len(), 6);
    assert!(apply(
        &map,
        &Command::Hollow {
            keys: vec![key],
            wall: 40.0
        }
    )
    .is_err());
}

fn turn_z(degrees: f64, at: Vec3) -> [f64; 12] {
    let (s, c) = degrees.to_radians().sin_cos();
    let (x, y) = (at[0] - c * at[0] + s * at[1], at[1] - s * at[0] - c * at[1]);
    [c, -s, 0.0, x, s, c, 0.0, y, 0.0, 0.0, 1.0, 0.0]
}

/// Texture position of a corner, before and after.
#[test]
fn textures_stay_put_when_locked() {
    let (map, key) = cube();
    let (map, _) = run(
        &map,
        Command::Texture {
            faces: vec![side(&map, key, UP)],
            shift: [Some(13.0), None],
            scale: [Some(0.5), Some(-0.25)],
            turn: 30.0,
        },
    );
    let m = turn_z(30.0, [10.0, 0.0, 0.0]);
    let mut stretched = m;
    stretched[10] = 2.0;
    let mirrored = [-1.0, 0.0, 0.0, 5.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    for matrix in [m, stretched, mirrored] {
        let (after, _) = run(
            &map,
            Command::Transform {
                keys: vec![key],
                matrix,
                texture_lock: true,
            },
        );
        let sides = |m: &Document| -> Vec<Vec<(Vec3, [f64; 2])>> {
            let all = brush::sides(m.find(key).unwrap());
            all.iter()
                .map(|(_, s)| s.corners.iter().map(|c| (*c, s.uv(*c))).collect())
                .collect()
        };
        for (before, after) in sides(&map).iter().zip(sides(&after)) {
            for (p, uv) in before {
                let row =
                    |i: usize| dot([matrix[i], matrix[i + 1], matrix[i + 2]], *p) + matrix[i + 3];
                let to = [row(0), row(4), row(8)];
                let found = after
                    .iter()
                    .find(|(q, _)| (0..3).all(|i| (q[i] - to[i]).abs() < 0.01));
                let (_, new) = found.expect("the corner moved to where it should");
                assert!(
                    (new[0] - uv[0]).abs() < 0.05 && (new[1] - uv[1]).abs() < 0.05,
                    "{uv:?} {new:?}"
                );
            }
        }
    }
    // Squashing flat is refused.
    let flat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert!(apply(
        &map,
        &Command::Transform {
            keys: vec![key],
            matrix: flat,
            texture_lock: true
        }
    )
    .is_err());
}

#[test]
fn entities_move_turn_and_change() {
    let map = new_map();
    let values = vec![
        ("angles".into(), "0 45 0".into()),
        ("model".into(), "a\"b\nc".into()),
    ];
    let (map, keys) = run(
        &map,
        Command::AddEntity {
            class: "prop_static".into(),
            origin: [16.0, 0.0, 0.0],
            values,
        },
    );
    let turn = Command::Transform {
        keys: keys.clone(),
        matrix: turn_z(90.0, [0.0; 3]),
        texture_lock: true,
    };
    let (map, _) = run(&map, turn);
    let e = map.find(keys[0]).unwrap();
    assert_eq!(e.get("origin").as_deref(), Some("0 16 0"));
    assert_eq!(e.get("angles").as_deref(), Some("0 135 0"));
    assert_eq!(e.get("model").as_deref(), Some("a'b c"));
    let set = |k: &str, v: &str| Command::SetValues {
        keys: keys.clone(),
        values: vec![(k.into(), v.into())],
    };
    let (map, _) = run(&map, set("skin", "2"));
    let (map, _) = run(&map, set("angles", ""));
    let e = map.find(keys[0]).unwrap();
    assert_eq!(
        (e.get("skin").as_deref(), e.get("angles")),
        (Some("2"), None)
    );
    assert!(apply(&map, &set("id", "2")).is_err());
}

#[test]
fn brushes_become_entities_and_back() {
    let (map, key) = cube();
    let (map, door) = run(
        &map,
        Command::Tie {
            keys: vec![key],
            class: "func_door".into(),
        },
    );
    let s = build(&map);
    assert_eq!(
        (s.items[0].label.as_str(), s.items[1].parent),
        ("func_door", Some(0))
    );
    // Pulling on part of a door makes more door, and cutting it keeps it a door.
    let face = side(&map, key, UP);
    let (more, _) = run(&map, Command::Extrude { face, by: 8.0 });
    assert!(build(&more).items[1..].iter().all(|i| i.parent == Some(0)));
    let (cut, _) = run(
        &more,
        Command::Cut {
            keys: door.clone(),
            point: [32.0; 3],
            normal: [1.0, 0.0, 0.0],
        },
    );
    assert_eq!(
        build(&cut)
            .items
            .iter()
            .filter(|i| i.parent == Some(0))
            .count(),
        4
    );
    let (copy, new) = run(
        &cut,
        Command::Duplicate {
            keys: door.clone(),
            by: [0.0, 128.0, 0.0],
        },
    );
    close(volume(&copy), 2.0 * volume(&cut));
    assert_ne!(new, door);
    let (back, _) = run(&copy, Command::Untie { keys: door });
    assert_eq!(
        build(&back)
            .items
            .iter()
            .filter(|i| i.parent.is_none())
            .count(),
        5
    );
    let (gone, _) = run(&back, Command::Delete { keys: new });
    close(volume(&gone), volume(&cut));
    // No two things may share a number.
    let ids = build(&copy)
        .items
        .iter()
        .map(|i| i.id.clone())
        .collect::<Vec<_>>();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}

#[test]
fn painting_and_fitting() {
    let (map, key) = cube();
    let face = side(&map, key, UP);
    let (map, _) = run(
        &map,
        Command::Paint {
            faces: vec![face],
            keys: vec![],
            material: "brick/a".into(),
        },
    );
    let materials = |m: &Document| build(m).materials.len();
    assert_eq!(materials(&map), 2);
    let (fit, _) = run(
        &map,
        Command::FitTexture {
            faces: vec![face],
            size: [512.0, 256.0],
            start: [0.0; 2],
            straight: false,
        },
    );
    let (_, s) = brush::sides(fit.find(key).unwrap()).swap_remove(face.side);
    let uv: Vec<_> = s
        .corners
        .iter()
        .map(|c| s.uv(*c).map(|n| n.round() as i64))
        .collect();
    assert!(
        uv.iter()
            .all(|[u, v]| [0, 512].contains(u) && [0, 256].contains(v)),
        "{uv:?}"
    );
    // A turned texture is laid straight, and the part is mirrored.
    let (turned, _) = run(
        &map,
        Command::Texture {
            faces: vec![face],
            shift: [None; 2],
            scale: [None; 2],
            turn: 30.0,
        },
    );
    let (part, _) = run(
        &turned,
        Command::FitTexture {
            faces: vec![face],
            size: [-100.0, 50.0],
            start: [140.0, 10.0],
            straight: true,
        },
    );
    let (_, s) = brush::sides(part.find(key).unwrap()).swap_remove(face.side);
    for c in &s.corners {
        let [u, v] = s.uv(*c).map(|n| n.round() as i64);
        assert!([40, 140].contains(&u) && [10, 60].contains(&v), "{u} {v}");
    }
    let (all, _) = run(
        &map,
        Command::Paint {
            faces: vec![],
            keys: vec![key],
            material: "brick/b".into(),
        },
    );
    assert_eq!(materials(&all), 1);
}

/// An edit must change its own lines and nothing else.
#[test]
fn the_rest_of_the_file_stays_the_same() {
    let text =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../vmf/tests/maps/room.vmf")).unwrap();
    let map = Document::parse(&text).unwrap();
    let key = build(&map).items[2].key;
    let (after, _) = run(
        &map,
        Command::PushFace {
            face: FaceId { key, side: 0 },
            by: 8.0,
        },
    );
    let after = String::from_utf8(after.to_bytes()).unwrap();
    let before = String::from_utf8(text).unwrap();
    assert_eq!(before.lines().count(), after.lines().count());
    assert_eq!(
        before
            .lines()
            .zip(after.lines())
            .filter(|(a, b)| a != b)
            .count(),
        1
    );
    // The old map is untouched, which is what makes undo safe.
    assert_eq!(map.to_bytes(), before.as_bytes());
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll(100_000) as f64 / 100_000.0
    }
}

/// Thousands of odd edits in a row. Each must either be refused or leave every brush valid, and
/// cuts must not lose or add any space.
#[test]
fn random_edits_never_break_a_brush() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let (mut done, mut refused) = (0, 0);
    for _ in 0..60 {
        let (mut map, _) = block([-64.0, -64.0, 0.0], [64.0, 96.0, 48.0]);
        for _ in 0..40 {
            let s = build(&map);
            let solids: Vec<u32> = s
                .items
                .iter()
                .filter(|i| i.id != "1")
                .map(|i| i.key)
                .collect();
            let key = solids[dice.roll(solids.len() as u64) as usize];
            let sides = brush::sides(map.find(key).unwrap());
            let side = dice.roll(sides.len() as u64) as usize;
            let s = &sides[side].1;
            let face = FaceId { key, side };
            let snap = [16.0, 8.0, 1.0, 0.37][dice.roll(4) as usize];
            let mut some = |low: f64, high: f64| (dice.between(low, high) / snap).round() * snap;
            let by = some(-48.0, 48.0);
            let (dx, dy) = (some(4.0, 40.0), some(4.0, 40.0));
            let normal = [some(-3.0, 3.0), some(-3.0, 3.0), some(-3.0, 3.0)];
            let middle = mul(
                s.corners.iter().fold([0.0; 3], |a, b| add(a, *b)),
                1.0 / s.corners.len() as f64,
            );
            let along = unit(sub(s.corners[1], s.corners[0])).unwrap();
            let up = cross(s.normal, along);
            let at = |x: f64, y: f64| add(middle, add(mul(along, x), mul(up, y)));
            let before = volume(&map);
            let command = match dice.roll(7) {
                0 => Command::PushFace { face, by },
                1 => Command::Extrude {
                    face,
                    by: by.abs() + 1.0,
                },
                2 | 3 => Command::DrawOnFace {
                    face,
                    corners: vec![at(0.0, 0.0), at(dx, 0.0), at(dx, dy), at(0.0, dy)],
                    by,
                    material: "a".into(),
                },
                4 => Command::Cut {
                    keys: vec![key],
                    point: at(0.0, 0.0),
                    normal,
                },
                5 => Command::Transform {
                    keys: vec![key],
                    matrix: turn_z(by, middle),
                    texture_lock: by > 0.0,
                },
                _ => Command::Hollow {
                    keys: vec![key],
                    wall: dx / 4.0,
                },
            };
            let Ok(next) = apply(&map, &command) else {
                refused += 1;
                continue;
            };
            done += 1;
            for i in build(&Document::parse(&next.map.to_bytes()).unwrap()).items {
                assert!(!i.broken, "{command:?}");
            }
            for k in build(&next.map).items.iter().map(|i| i.key) {
                assert_eq!(check(next.map.find(k).unwrap()), Ok(()), "{command:?}");
            }
            if matches!(command, Command::Cut { .. } | Command::Transform { .. }) {
                let after = volume(&next.map);
                assert!(
                    (after - before).abs() < before * 0.002 + 5.0,
                    "{command:?} {before} {after}"
                );
            }
            // A hole may only remove what was drawn, and a room never adds anything.
            let lost = before - volume(&next.map);
            match command {
                Command::DrawOnFace { by, .. } if by < 0.0 => {
                    assert!(
                        lost > -5.0 && lost < dx * dy * -by * 1.01 + 5.0,
                        "{command:?} {lost}"
                    );
                }
                Command::Hollow { .. } => assert!(lost > -5.0, "{command:?} {lost}"),
                _ => {}
            }
            map = next.map;
            if build(&map).items.len() > 40 {
                break;
            }
        }
    }
    println!("{done} edits made, {refused} refused");
    assert!(done > refused, "{done} {refused}");
}

/// Every brush in real maps takes a small edit, and the drawn preview matches the full map.
#[test]
fn real_maps_can_be_edited() {
    let Ok(dir) = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-maps"))
    else {
        return;
    };
    for path in dir.map(|e| e.unwrap().path()) {
        let map = Document::parse(&fs::read(&path).unwrap()).unwrap();
        let items = build(&map).items;
        let keys: Vec<u32> = items
            .iter()
            .filter(|i| i.parent.is_none())
            .map(|i| i.key)
            .collect();
        let odd = items
            .iter()
            .filter(|i| i.sides > 0 && check(map.find(i.key).unwrap()).is_err())
            .count();
        let t = std::time::Instant::now();
        let brush = items.iter().find(|i| i.sides > 0).unwrap().key;
        let one = apply(
            &map,
            &Command::Duplicate {
                keys: vec![brush],
                by: [0.0, 0.0, 16.0],
            },
        )
        .unwrap();
        let took = t.elapsed();
        assert_eq!(build_only(&one.map, &one.changed).items.len(), 1);
        let all = Command::Transform {
            keys,
            matrix: [1., 0., 0., 16., 0., 1., 0., 0., 0., 0., 1., 0.],
            texture_lock: true,
        };
        let all = apply(&map, &all).map(|a| a.changed.len());
        println!(
            "{:?}: {odd} odd brushes, copy one in {took:?}, move all {all:?}",
            path.file_name().unwrap()
        );
    }
}

const WALL: &str = "dev/dev_measuregeneric01b";

fn room(map: &Document, low: Vec3, high: Vec3) -> (Document, Vec<u32>) {
    let material = WALL.into();
    let wall = 16.0;
    run(
        map,
        Command::Room {
            low,
            high,
            wall,
            material,
        },
    )
}

#[test]
fn a_doorway_goes_through_both_walls_between_two_rooms() {
    let (map, one) = room(&new_map(), [0.0; 3], [256.0, 256.0, 160.0]);
    let (map, two) = room(&map, [256.0, 0.0, 0.0], [512.0, 256.0, 160.0]);
    assert_eq!((one.len(), two.len()), (6, 6));
    let before = volume(&map);
    // The wall of the first room that faces its inside, on the side of the second room.
    let wall = one.iter().find(|k| {
        let (low, high) = reach(&map, **k);
        low[0] == 240.0 && high[0] == 256.0
    });
    let face = side(&map, *wall.unwrap(), [-1.0, 0.0, 0.0]);
    let corners = [(96.0, 16.0), (160.0, 16.0), (160.0, 128.0), (96.0, 128.0)];
    let corners = corners.map(|(y, z)| [240.0, y, z]).to_vec();
    let (map, select) = run(&map, Command::Opening { face, corners });
    assert!(select.is_empty());
    close(before - volume(&map), 64.0 * 112.0 * 32.0);
    assert_eq!(map.counts().brushes, 10 + 3 + 3);
}

fn same(a: (Vec3, Vec3), b: (Vec3, Vec3)) {
    for i in 0..3 {
        close(a.0[i], b.0[i]);
        close(a.1[i], b.1[i]);
    }
}

fn reach(map: &Document, key: u32) -> (Vec3, Vec3) {
    let s = build(map);
    let i = s.items.iter().find(|i| i.key == key).unwrap();
    (i.low, i.high)
}

#[test]
fn stairs_and_ramps_climb_the_right_way() {
    let (low, high) = ([0.0; 3], [128.0, 64.0, 64.0]);
    for axis in 0..2 {
        for back in [false, true] {
            let up = edit::Way { axis, back };
            let material = String::from(WALL);
            let stairs = Command::Stairs {
                low,
                high,
                up,
                material: material.clone(),
            };
            let (map, made) = run(&new_map(), stairs);
            assert_eq!((made.len(), map.counts().brushes), (1, 8));
            same(reach(&map, made[0]), (low, high));
            close(volume(&map), 128.0 * 64.0 * 64.0 * 36.0 / 64.0);
            let s = build(&map);
            let steps = s.items.iter().filter(|i| i.parent.is_some());
            let top = steps
                .max_by(|a, b| a.high[2].total_cmp(&b.high[2]))
                .unwrap();
            assert_eq!(top.low[axis] == 0.0, back);

            let ramp = Command::Ramp {
                low,
                high,
                up,
                material,
            };
            let (map, made) = run(&new_map(), ramp);
            same(reach(&map, made[0]), (low, high));
            close(volume(&map), 128.0 * 64.0 * 64.0 / 2.0);
            // Its upright end is on the high side.
            let mut way = [0.0; 3];
            way[axis] = if back { -1.0 } else { 1.0 };
            let sides = brush::sides(map.find(made[0]).unwrap());
            assert!(sides.iter().any(|(_, s)| dot(s.normal, way) > 0.999));
        }
    }
    let steep = Command::Stairs {
        low,
        high: [4.0, 64.0, 512.0],
        up: edit::Way {
            axis: 0,
            back: false,
        },
        material: WALL.into(),
    };
    assert!(apply(&new_map(), &steep).is_err());
}

#[test]
fn makes_a_shape_around_points() {
    let material = String::from("a/b");
    // A slice of cake: three corners below, three above, and one in the middle that does not count.
    let points = [0.0, 32.0].into_iter().flat_map(|z| {
        let round = |a: f64| {
            [
                100.0 * a.to_radians().cos(),
                100.0 * a.to_radians().sin(),
                z,
            ]
        };
        [[0.0, 0.0, z], round(10.0), round(35.0)]
    });
    let points: Vec<Vec3> = points.chain([[40.0, 15.0, 16.0]]).collect();
    let shape = |points| Command::AddShape {
        points,
        material: material.clone(),
    };
    let (map, keys) = run(&new_map(), shape(points.clone()));
    assert_eq!(brush::sides(map.find(keys[0]).unwrap()).len(), 5);
    close(
        volume(&map),
        0.5 * 100.0 * 100.0 * 25f64.to_radians().sin() * 32.0,
    );
    let flat = points[..3].to_vec();
    assert!(apply(&new_map(), &shape(flat)).is_err());
    assert!(apply(&new_map(), &shape(vec![[f64::NAN; 3]; 4])).is_err());
    // A round pillar with many corners.
    let round = (0..48).map(|i| {
        let a = (i / 2) as f64 * 15f64.to_radians();
        [64.0 * a.cos(), 64.0 * a.sin(), (i % 2) as f64 * 200.0]
    });
    let (map, keys) = run(&new_map(), shape(round.collect()));
    assert_eq!(brush::sides(map.find(keys[0]).unwrap()).len(), 26);
}

#[test]
fn swaps_one_material_for_another() {
    let (map, key) = cube();
    let swap = |from: &str| Command::SwapMaterial {
        keys: vec![key],
        from: from.into(),
        to: "new/one".into(),
    };
    let done = apply(&map, &swap("DEV/dev_measuregeneric01B")).unwrap();
    assert_eq!(build(&done.map).materials, ["new/one"]);
    assert!(apply(&map, &swap("other")).unwrap().changed.is_empty());
}

#[test]
fn cutting_out_a_box_goes_through_every_wall() {
    let wall = |map: &Document, x: f64| {
        let block = Command::AddBlock {
            low: [x, 0.0, 0.0],
            high: [x + 16.0, 256.0, 128.0],
            material: "a".into(),
        };
        run(map, block)
    };
    let (map, a) = wall(&new_map(), 0.0);
    let (map, b) = wall(&map, 16.0);
    let (map, far) = wall(&map, 400.0);
    let keys = [a.clone(), b, far.clone()].concat();
    let cut = |low: Vec3, high: Vec3| Command::CutOut {
        keys: keys.clone(),
        low,
        high,
    };
    let (door, made) = run(&map, cut([-8.0, 100.0, 0.0], [40.0, 148.0, 104.0]));
    close(volume(&map) - volume(&door), 32.0 * 48.0 * 104.0);
    // Left, right and above, in both walls. The wall further away stays as it was.
    assert_eq!(made.len(), 6);
    assert!(door.find(far[0]).is_some() && door.find(a[0]).is_none());
    // A box around a whole wall takes it away.
    let (gone, _) = run(&map, cut([-8.0, -8.0, -8.0], [16.0, 300.0, 200.0]));
    close(volume(&gone), volume(&map) / 3.0 * 2.0);
    assert!(apply(&map, &cut([100.0; 3], [120.0; 3])).is_err());
    assert!(apply(&map, &cut([0.0; 3], [0.0, 64.0, 64.0])).is_err());
}

#[test]
fn many_things_are_made_and_moved_at_once() {
    let (map, brush) = cube();
    let one = |x: f64| edit::NewEntity {
        class: "prop_physics".into(),
        origin: [x, 0.0, 100.0],
        values: vec![("model".into(), "models/a.mdl".into())],
    };
    let list = vec![one(0.0), one(50.0)];
    let (map, keys) = run(&map, Command::AddEntities { list });
    assert_eq!(keys.len(), 2);
    let down = |key, by, class: Option<&str>| {
        let mut matrix = turn_z(0.0, [0.0; 3]);
        matrix[11] = by;
        let class = class.map(String::from);
        edit::Step { key, matrix, class }
    };
    let list = vec![
        down(keys[0], -36.0, Some("prop_dynamic_override")),
        down(keys[1], -40.0, None),
        down(brush, 8.0, None),
    ];
    let (map, _) = run(&map, Command::Each { list });
    let s = build(&map);
    let item = |key| s.items.iter().find(|i| i.key == key).unwrap();
    assert_eq!(item(keys[0]).origin, Some([0.0, 0.0, 64.0]));
    assert_eq!(item(keys[0]).label, "prop_dynamic_override");
    assert!(item(keys[0]).values.contains(&("solid".into(), "6".into())));
    assert_eq!(item(keys[1]).origin, Some([50.0, 0.0, 60.0]));
    assert_eq!(item(keys[1]).label, "prop_physics");
    assert_eq!(item(brush).low, [0.0, 0.0, 8.0]);
}

#[test]
fn links_are_written_as_the_game_reads_them() {
    let (map, block) = cube();
    let (map, door) = run(
        &map,
        Command::Tie {
            keys: vec![block],
            class: "func_door".into(),
        },
    );
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let link = |outputs: Vec<(String, String)>, name: Option<&str>| Command::Link {
        list: vec![edit::Links {
            key: door[0],
            outputs: Some(outputs),
            name: name.map(String::from),
        }],
    };
    let two = vec![
        pair("OnFullyOpen", "gate,Close,,5,-1"),
        pair("OnFullyOpen", "lamp,TurnOn,,0,1"),
    ];
    let (map, _) = run(&map, link(two.clone(), Some("gate")));
    // Read back from the file, not from memory.
    let again = Document::parse(&map.to_bytes()).unwrap();
    let e = again.blocks("entity").next().unwrap();
    assert_eq!(e.get("targetname").as_deref(), Some("gate"));
    let c: Vec<_> = e.blocks("connections").flat_map(|c| c.pairs()).collect();
    assert_eq!(c, two);
    assert_eq!(e.blocks("solid").count(), 1, "still a door");
    let text = String::from_utf8(map.to_bytes()).unwrap();
    assert!(
        text.contains("\tconnections\r\n\t{\r\n\t\t\"OnFullyOpen\" \"gate,Close,,5,-1\"\r\n"),
        "{text}"
    );
    // None left means no empty list either.
    let (map, _) = run(&map, link(Vec::new(), None));
    let e = map.find(door[0]).unwrap();
    assert_eq!(e.blocks("connections").count(), 0);
    assert_eq!(e.get("targetname").as_deref(), Some("gate"));
    assert!(apply(&map, &link(vec![pair("OnOpen", "a\"b")], None)).is_err());
    let brush = Command::Link {
        list: vec![edit::Links {
            key: block,
            outputs: None,
            name: Some("x".into()),
        }],
    };
    assert!(apply(&map, &brush).is_err());
}

#[test]
fn a_block_becomes_a_button_in_one_step() {
    let (map, block) = cube();
    let make = Command::Make {
        keys: vec![block],
        class: "trigger_multiple".into(),
        values: vec![("wait".into(), "1".into())],
        material: Some("tools/toolstrigger".into()),
    };
    let (map, made) = run(&map, make);
    let e = map.find(made[0]).unwrap();
    assert_eq!(e.get("wait").as_deref(), Some("1"));
    let s = build(&map);
    assert_eq!(s.items[0].label, "trigger_multiple");
    assert!(s.materials.contains(&"tools/toolstrigger".to_string()));
    // Something new, and the link to it.
    let all = Command::All {
        list: vec![
            Command::AddEntity {
                class: "ambient_generic".into(),
                origin: [0.0; 3],
                values: vec![("targetname".into(), "sound_1".into())],
            },
            Command::Link {
                list: vec![edit::Links {
                    key: made[0],
                    outputs: Some(vec![("OnTrigger".into(), "sound_1,PlaySound,,0,-1".into())]),
                    name: None,
                }],
            },
        ],
    };
    assert_eq!(all.name(), "Change links");
    let (map, _) = run(&map, all);
    let s = build(&map);
    assert_eq!(s.items.iter().filter(|i| i.name == "sound_1").count(), 1);
    assert_eq!(s.items[0].outputs.len(), 1);
}
