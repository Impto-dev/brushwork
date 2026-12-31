use edit::{apply, new_map, Command, FaceId, Form, How, Land, Path, Shades, Stroke};
use scene::brush::sides;
use scene::math::*;
use scene::terrain::Terrain;
use std::collections::HashMap;
use vmf::Document;

const UP: Vec3 = [0.0, 0.0, 1.0];

fn run(map: &Document, c: Command) -> Document {
    let done = apply(map, &c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    let again = Document::parse(&done.map.to_bytes()).unwrap();
    assert!(scene::build(&again).items.iter().all(|i| !i.broken));
    joined(&again);
    again
}

fn land(form: Form) -> Land {
    Land {
        middle: [0.0; 3],
        form,
        width: 1024.0,
        height: 256.0,
        rough: 0.3,
        seed: 1,
        edges: false,
        steep: false,
        material: "nature/blendgrassdirt01".into(),
        picture: None,
        ready: false,
    }
}

/// Every point of all terrain: flat place, bent place and blend.
fn points(map: &Document) -> Vec<(Vec3, Vec3, f64)> {
    let mut out = Vec::new();
    for solid in map.blocks("world").flat_map(|w| w.blocks("solid")) {
        for (block, side) in sides(solid) {
            for info in block.blocks("dispinfo") {
                let t = Terrain::read(info, &side).unwrap();
                out.extend(t.points.iter().map(|p| (p.flat, p.position, p.blend)));
            }
        }
    }
    out
}

/// Points that share a place when flat must share one when bent, or there is a gap.
fn joined(map: &Document) {
    let mut known: HashMap<[i64; 3], (Vec3, f64)> = HashMap::new();
    for (flat, at, blend) in points(map) {
        let key = flat.map(|n| (n * 8.0).round() as i64);
        let (other, b) = known.entry(key).or_insert((at, blend));
        let d = sub(*other, at);
        assert!(
            dot(d, d).sqrt() < 0.01,
            "a gap at {flat:?}: {other:?} {at:?}"
        );
        assert!((*b - blend).abs() < 0.01, "a seam at {flat:?}");
    }
}

fn high(map: &Document, x: f64, y: f64) -> f64 {
    let far = |p: &Vec3| (p[0] - x).hypot(p[1] - y);
    let all = points(map);
    let best = all.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
    best.unwrap().1[2]
}

fn blend(map: &Document, x: f64, y: f64) -> f64 {
    let far = |p: &Vec3| (p[0] - x).hypot(p[1] - y);
    let all = points(map);
    let best = all.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
    best.unwrap().2
}

fn stroke(how: How, dabs: Vec<Vec3>) -> Command {
    Command::Sculpt(Stroke {
        how,
        dabs,
        normal: UP,
        size: 300.0,
        strength: 0.5,
        edges: false,
    })
}

fn flat() -> Document {
    let mut l = land(Form::Flat);
    l.rough = 0.0;
    run(&new_map(), Command::AddLand(l))
}

#[test]
fn every_kind_of_land() {
    for form in [
        Form::Hills,
        Form::Peaks,
        Form::Valley,
        Form::Island,
        Form::Crater,
    ] {
        for seed in 0..6 {
            let mut l = land(form);
            l.seed = seed;
            l.edges = true;
            l.steep = true;
            let map = run(&new_map(), Command::AddLand(l));
            let all = points(&map);
            assert_eq!(all.len(), 16 * 81);
            let most = all.iter().map(|p| p.1[2]).fold(f64::MIN, f64::max);
            let least = all.iter().map(|p| p.1[2]).fold(f64::MAX, f64::min);
            assert!((236.0..276.0).contains(&most), "{form:?} {seed}: {most}");
            assert!(least > -60.0, "{form:?} {seed}: {least}");
            for (flat, at, _) in all {
                if flat[0].abs() == 512.0 || flat[1].abs() == 512.0 {
                    assert!(at[2].abs() < 0.01);
                }
            }
        }
    }
}

#[test]
fn all_sizes_of_land() {
    for width in [256.0, 700.0, 4096.0, 16384.0] {
        let mut l = land(Form::Hills);
        l.width = width;
        l.ready = width < 16384.0;
        let map = run(&new_map(), Command::AddLand(l));
        assert!(points(&map).len() <= 256 * 81);
    }
    let mut l = land(Form::Hills);
    l.middle = [16000.0, 0.0, 0.0];
    assert!(apply(&new_map(), &Command::AddLand(l.clone())).is_err());
    l.middle = [f64::NAN, 0.0, 0.0];
    assert!(apply(&new_map(), &Command::AddLand(l)).is_err());
}

#[test]
fn ready_land_has_sky_and_start_once() {
    let mut l = land(Form::Hills);
    l.ready = true;
    let map = run(&new_map(), Command::AddLand(l.clone()));
    let count = |m: &Document, c: &str| {
        let all = m.blocks("entity");
        all.filter(|e| e.get("classname").as_deref() == Some(c))
            .count()
    };
    for c in ["info_player_start", "light_environment"] {
        assert_eq!(count(&map, c), 1, "{c}");
    }
    // The player must stand on the ground, not in it.
    let start = map
        .blocks("entity")
        .find(|e| e.get("classname").as_deref() == Some("info_player_start"));
    let at = vec3(&start.unwrap().get("origin").unwrap()).unwrap();
    assert!(at[2] >= high(&map, at[0], at[1]), "{at:?}");
    l.middle = [4000.0, 0.0, 0.0];
    let map = run(&map, Command::AddLand(l));
    assert_eq!(count(&map, "info_player_start"), 1);
}

#[test]
fn a_picture_becomes_land() {
    let mut l = land(Form::Picture);
    l.rough = 0.0;
    // Only the top left is light.
    l.picture = Some(Shades {
        width: 3,
        values: vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    });
    let map = run(&new_map(), Command::AddLand(l.clone()));
    assert!((high(&map, -512.0, 512.0) - 256.0).abs() < 0.1);
    assert!(high(&map, 512.0, 512.0).abs() < 0.1);
    assert!(high(&map, -512.0, -512.0).abs() < 0.1);
    l.picture = Some(Shades {
        width: 3,
        values: vec![1.0],
    });
    assert!(apply(&new_map(), &Command::AddLand(l)).is_err());
}

#[test]
fn shaping() {
    let map = flat();
    let same = vec![[0.0, 0.0, 0.0]; 12];
    let hill = run(&map, stroke(How::Raise, same.clone()));
    let top = high(&hill, 0.0, 0.0);
    assert!((40.0..160.0).contains(&top), "{top}");
    assert_eq!(high(&hill, 300.0, 0.0), 0.0);
    let hole = run(&map, stroke(How::Lower, same.clone()));
    assert!((high(&hole, 0.0, 0.0) + top).abs() < 0.1);
    let soft = run(&hill, stroke(How::Smooth, same.clone()));
    assert!(high(&soft, 0.0, 0.0) < top - 5.0);
    let level = run(
        &hill,
        stroke(
            How::Flatten,
            vec![[140.0, 0.0, 10.0]; 1]
                .into_iter()
                .chain(same.clone())
                .collect(),
        ),
    );
    assert!((high(&level, 0.0, 0.0) - 10.0).abs() < 4.0);
    let rough = run(&map, stroke(How::Rough, same));
    let z: Vec<f64> = points(&rough).iter().map(|p| p.1[2]).collect();
    assert!(z.iter().any(|z| *z > 2.0) && z.iter().any(|z| *z < -2.0));
}

#[test]
fn edges_can_stay() {
    let map = flat();
    let c = |edges| {
        Command::Sculpt(Stroke {
            how: How::Raise,
            dabs: vec![[512.0, 0.0, 0.0]; 10],
            normal: UP,
            size: 400.0,
            strength: 1.0,
            edges,
        })
    };
    assert!(high(&run(&map, c(false)), 512.0, 0.0) > 20.0);
    let kept = run(&map, c(true));
    assert!(high(&kept, 512.0, 0.0).abs() < 0.01);
    assert!(high(&kept, 448.0, 0.0) > 20.0);
}

#[test]
fn painting() {
    let map = flat();
    let dabs = vec![[0.0, 0.0, 0.0]; 12];
    let dirt = run(&map, stroke(How::Second, dabs.clone()));
    assert!(blend(&dirt, 0.0, 0.0) > 0.95);
    assert_eq!(blend(&dirt, 400.0, 0.0), 0.0);
    let grass = run(&dirt, stroke(How::First, dabs));
    assert!(blend(&grass, 0.0, 0.0) < 0.05);

    let hills = run(&new_map(), Command::AddLand(land(Form::Peaks)));
    let all = run(
        &hills,
        Command::PaintLand {
            keys: vec![],
            steep: true,
            low: false,
        },
    );
    let b: Vec<f64> = points(&all).iter().map(|p| p.2).collect();
    assert!(b.contains(&0.0) && b.contains(&1.0));
    // Nothing chosen clears it.
    let none = run(
        &all,
        Command::PaintLand {
            keys: vec![],
            steep: false,
            low: false,
        },
    );
    assert!(points(&none).iter().all(|p| p.2 == 0.0));
}

#[test]
fn a_path_is_level_from_side_to_side() {
    let map = run(&new_map(), Command::AddLand(land(Form::Hills)));
    let path = |dig| {
        Command::Path(Path {
            points: vec![[-500.0, -100.0, 0.0], [0.0, 60.0, 0.0], [500.0, 0.0, 0.0]],
            lifts: vec![],
            normal: UP,
            width: 160.0,
            soft: 96.0,
            dig,
            level: true,
            paint: true,
        })
    };
    let road = run(&map, path(0.0));
    assert!((high(&road, 0.0, 32.0) - high(&road, 0.0, 96.0)).abs() < 12.0);
    assert!(blend(&road, 0.0, 64.0) > 0.9);
    assert_eq!(blend(&road, 0.0, 400.0), 0.0);
    assert!((high(&road, 0.0, 400.0) - high(&map, 0.0, 400.0)).abs() < 0.01);
    let river = run(&map, path(48.0));
    let d = high(&road, 0.0, 64.0) - high(&river, 0.0, 64.0);
    assert!((d - 48.0).abs() < 2.0, "{d}");
}

#[test]
fn flat_sides_become_terrain() {
    let c = Command::AddBlock {
        low: [0.0; 3],
        high: [256.0, 256.0, 64.0],
        material: "dev/a".into(),
    };
    let done = apply(&new_map(), &c).unwrap();
    let key = done.select.unwrap()[0];
    for side in 0..6 {
        let c = Command::Bend {
            faces: vec![FaceId { key, side }],
        };
        let bent = run(&done.map, c.clone());
        let all = points(&bent);
        assert_eq!(all.len(), 81);
        assert!(all.iter().all(|p| p.0 == p.1));
        let twice = apply(&done.map, &c).unwrap();
        assert!(apply(&twice.map, &c).is_err());
        // And it can be shaped, walls too.
        let (_, s) = &sides(twice.map.find(key).unwrap())[side];
        let middle = mul(s.corners.iter().fold([0.0; 3], |a, b| add(a, *b)), 0.25);
        let c = Command::Sculpt(Stroke {
            how: How::Raise,
            dabs: vec![middle; 8],
            normal: s.normal,
            size: 200.0,
            strength: 0.5,
            edges: true,
        });
        let out = run(&twice.map, c);
        let most = points(&out)
            .iter()
            .map(|p| dot(sub(p.1, middle), s.normal))
            .fold(f64::MIN, f64::max);
        assert!(most > 10.0, "side {side}: {most}");
    }
}

#[test]
fn bad_strokes_do_nothing() {
    let map = flat();
    assert!(apply(&map, &stroke(How::Raise, vec![])).is_err());
    assert!(apply(&map, &stroke(How::Raise, vec![[f64::NAN; 3]])).is_err());
    assert!(apply(&new_map(), &stroke(How::Raise, vec![[0.0; 3]])).is_err());
    assert!(apply(&map, &stroke(How::Raise, vec![[1e5, 0.0, 0.0]])).is_err());
}
