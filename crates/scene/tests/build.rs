use scene::math::*;
use scene::{build, Kind, Scene};
use std::{fs, path::Path};
use vmf::Document;

fn load(path: &Path) -> Scene {
    build(&Document::parse(&fs::read(path).unwrap()).unwrap())
}

fn at(s: &Scene, i: u32) -> Vec3 {
    let v = &s.vertices[i as usize * 9..];
    [v[0], v[1], v[2]].map(f64::from)
}

/// Triangles must face the way their normal says, or the views would show them inside out.
fn check_facing(s: &Scene) {
    for t in s.indices.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| at(s, i));
        let n = &s.vertices[t[0] as usize * 9 + 3..];
        let n = [n[0], n[1], n[2]].map(f64::from);
        let cross = cross(sub(b, a), sub(c, a));
        assert!(
            dot(cross, n) >= -1.0,
            "inside out at {a:?}: {cross:?} {n:?}"
        );
    }
}

/// Space inside the shape, from its triangles. Only right when it is closed.
fn volume(s: &Scene, item: usize) -> f64 {
    let faces = s.faces.chunks(4).filter(|f| f[0] as usize == item);
    let tris = faces.flat_map(|f| s.indices[f[1] as usize..(f[1] + f[2]) as usize].chunks(3));
    tris.map(|t| dot(at(s, t[0]), cross(at(s, t[1]), at(s, t[2]))) / 6.0)
        .sum()
}

const SIDE: &str = "\"uaxis\" \"[1 0 0 16] 0.5\" \"vaxis\" \"[0 -1 0 0] 0.25\"";

fn slope() -> String {
    // A wedge: 64 wide, 64 long, 32 high at one end.
    let planes = [
        ("(0 0 0) (0 64 0) (0 64 32)", "A\\Back"),
        ("(0 64 0) (0 0 0) (64 0 0)", "a/back"),
        ("(0 0 32) (0 64 32) (64 64 0)", "top"),
        ("(0 0 0) (0 0 32) (64 0 0)", "a/back"),
        ("(0 64 32) (0 64 0) (64 64 0)", "a/back"),
    ];
    planes
        .map(|(p, m)| format!("side {{ \"plane\" \"{p}\" \"material\" \"{m}\" {SIDE} }}"))
        .join("\n")
}

#[test]
fn builds_a_wedge() {
    let text = format!(
        "world {{ solid {{ \"id\" \"7\" {} }} hidden {{ solid {{ {} }} }} }}\n\
         entity {{ \"classname\" \"light\" \"origin\" \"1 2 3\" connections {{ \"OnUser1\" \"a,b\" }} }}",
        slope(),
        slope()
    );
    let s = build(&Document::parse(text.as_bytes()).unwrap());
    check_facing(&s);
    let wedge = &s.items[0];
    assert_eq!(
        (wedge.kind, wedge.id.as_str(), wedge.broken),
        (Kind::Brush, "7", false)
    );
    assert_eq!((wedge.low, wedge.high), ([0.0; 3], [64.0, 64.0, 32.0]));
    assert_eq!(wedge.edges, [0, 9]);
    assert!((volume(&s, 0) - 64.0 * 64.0 * 32.0 / 2.0).abs() < 0.1);
    assert_eq!(s.materials, ["a/back", "top"]);
    // Hidden things are listed but not drawn.
    assert!(s.items[1].hidden && volume(&s, 1) == 0.0);
    let light = &s.items[2];
    assert_eq!(
        (light.label.as_str(), light.origin),
        ("light", Some([1.0, 2.0, 3.0]))
    );
    assert_eq!(light.outputs, [("OnUser1".to_string(), "a,b".to_string())]);
    // Texture pixels: position / scale + shift.
    let v = s
        .vertices
        .chunks(9)
        .find(|v| v[0] == 64.0 && v[1] == 64.0)
        .unwrap();
    assert_eq!((v[6], v[7]), (64.0 / 0.5 + 16.0, -64.0 / 0.25));
}

#[test]
fn broken_brushes_are_marked_and_do_not_crash() {
    for inside in [
        "",
        "side { }",
        "side { \"plane\" \"(0 0 0) (0 0 0) (0 0 0)\" }",
        "side { \"plane\" \"(0 0 nan) (1e999 0 0) (x)\" dispinfo { \"power\" \"99\" } }",
    ] {
        let text = format!("world {{ solid {{ {inside} }} }}");
        let s = build(&Document::parse(text.as_bytes()).unwrap());
        assert!(s.items[0].broken, "{inside}");
    }
}

#[test]
fn real_maps_build() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut maps = vec![here.join("../vmf/tests/maps/room.vmf")];
    if let Ok(dir) = fs::read_dir(here.join("../../local-maps")) {
        maps.extend(
            dir.map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "vmf")),
        );
    }
    for map in maps {
        let doc = Document::parse(&fs::read(&map).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let s = build(&doc);
        let took = t.elapsed();
        check_facing(&s);
        let count = |k| s.items.iter().filter(|i| i.kind == k).count();
        let broken = s.items.iter().filter(|i| i.broken).count();
        assert_eq!(
            (count(Kind::Brush), count(Kind::Entity)),
            (doc.counts().brushes, doc.counts().entities)
        );
        assert_eq!(broken, 0, "{map:?}");
        assert_eq!(
            s.indices.len(),
            s.batches.iter().map(|b| b.count).sum::<usize>()
        );
        println!(
            "{:?}: {} triangles, {} materials, {took:?}",
            map.file_name().unwrap(),
            s.indices.len() / 3,
            s.materials.len()
        );
    }
}

/// Neighbouring pieces of terrain share their edge points. Wrong corner order would tear them apart.
#[test]
fn terrain_pieces_meet() {
    let map = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-maps/gm_construct.vmf");
    if !map.exists() {
        return;
    }
    let s = load(&map);
    let mut pieces: Vec<Vec<[i64; 3]>> = Vec::new();
    let mut i = 0;
    let vertex = |i: usize| at(&s, i as u32).map(|n| n.round() as i64);
    for f in s.faces.chunks(4).filter(|f| f[2] >= 96) {
        let ids = &s.indices[f[1] as usize..(f[1] + f[2]) as usize];
        let (a, b) = (
            *ids.iter().min().unwrap() as usize,
            *ids.iter().max().unwrap() as usize,
        );
        let width = ((b - a + 1) as f64).sqrt() as usize;
        if width * width != b - a + 1 {
            continue;
        }
        let edge = |k: usize| {
            k / width == 0
                || k / width == width - 1
                || k.is_multiple_of(width)
                || k % width == width - 1
        };
        pieces.push(
            (0..=b - a)
                .filter(|k| edge(*k))
                .map(|k| vertex(a + k))
                .collect(),
        );
        i += 1;
    }
    let touches = |a: &Vec<[i64; 3]>, b: &Vec<[i64; 3]>| {
        let close = |p: &[i64; 3]| b.iter().any(|q| (0..3).all(|n| (p[n] - q[n]).abs() <= 2));
        a.iter().filter(|p| close(p)).count() >= 9
    };
    let joined = (0..i)
        .filter(|a| (0..i).any(|b| *a != b && touches(&pieces[*a], &pieces[b])))
        .count();
    println!("{joined} of {i} pieces of terrain meet a neighbour");
    assert!(joined * 10 >= i * 8);
}
