//! The pictures for reflections are kept, and go into every later build.

use build::reflect::{self, Settings, Step};
use content::inside;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::{env, fs};
use vmf::Document;

fn folder(name: &str) -> PathBuf {
    let f = env::temp_dir().join(format!("brushwork-reflect-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&f);
    fs::create_dir_all(&f).unwrap();
    f
}

/// A finished map with nothing but files in it.
fn bsp(files: &[(&str, &str)]) -> Vec<u8> {
    let mut map = b"VBSP\x14\0\0\0".to_vec();
    map.resize(8 + 64 * 16 + 4, 0);
    let files: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(n, d)| (n.to_string(), d.as_bytes().to_vec()))
        .collect();
    inside::change(&map, &HashSet::new(), &files).unwrap()
}

fn map(points: &[[i32; 3]]) -> Document {
    let all: String = points
        .iter()
        .map(|[x, y, z]| {
            format!("entity\n{{\n\"classname\" \"env_cubemap\"\n\"origin\" \"{x} {y} {z}\"\n}}\n")
        })
        .collect();
    Document::parse(format!("world\n{{\n}}\n{all}").as_bytes()).unwrap()
}

#[test]
fn pictures_go_into_the_next_build() {
    let f = folder("keep");
    let (built, kept) = (
        f.join("a.bsp"),
        reflect::folder(&f.join("all"), &f.join("My map.vmf")),
    );
    assert_eq!(kept, reflect::folder(&f.join("all"), &f.join("my MAP.vmf")));
    fs::write(
        &built,
        bsp(&[
            ("materials/maps/a/c0_0_72.vtf", "one"),
            ("materials/maps/a/c0_0_72.hdr.vtf", "one hdr"),
            ("materials/maps/a/c9_0_72.vtf", "two"),
            ("materials/maps/a/cubemapdefault.vtf", "all the rest"),
            ("materials/other/c1_1_1.vtf", "not a picture"),
        ]),
    )
    .unwrap();
    let before = map(&[[0, 0, 72], [9, 0, 72]]);
    // Without pictures nothing changes.
    assert_eq!(reflect::put(&built, &kept), Ok(0));
    assert_eq!(reflect::keep(&built, &before, &kept), Ok(3));

    // The next build has another name, and one place moved.
    fs::write(
        &built,
        bsp(&[
            ("materials/maps/b/c0_0_72.vtf", "empty"),
            ("materials/maps/b/c0_0_72.hdr.vtf", "empty"),
            ("materials/maps/b/c8_0_72.vtf", "empty"),
            ("materials/maps/b/cubemapdefault.vtf", "empty"),
        ]),
    )
    .unwrap();
    assert_eq!(reflect::put(&built, &kept), Ok(2));
    let now = inside::take(&fs::read(&built).unwrap(), |_| true).unwrap();
    let text = |n: &str| {
        let found = now.iter().find(|(name, _)| name.ends_with(n)).unwrap();
        String::from_utf8(found.1.clone()).unwrap()
    };
    assert_eq!(now.len(), 4);
    assert_eq!(text("b/c0_0_72.vtf"), "one");
    assert_eq!(text("b/c0_0_72.hdr.vtf"), "one hdr");
    assert_eq!(text("b/c8_0_72.vtf"), "empty");
    assert_eq!(text("b/cubemapdefault.vtf"), "empty");

    let content = content::Content::default();
    let state = |m: &Document| reflect::state(m, &content, Some(&kept), &|_| false, &|| false);
    let same = state(&before);
    assert!(!same.changed && same.hdr && same.plain);
    assert!(same.points.iter().all(|p| p.made));
    let moved = state(&map(&[[0, 0, 72], [8, 0, 72]]));
    assert!(moved.changed);
    let made: Vec<bool> = moved.points.iter().map(|p| p.made).collect();
    assert_eq!(made, [true, false]);
    fs::remove_dir_all(f).unwrap();
}

/// Starts the real game:
/// `MAP=a.vmf NAME=bw_test_a cargo test -p build --test reflect -- --ignored --nocapture`
#[test]
#[ignore = "starts Garry's Mod"]
fn in_the_real_game() {
    let gmod = content::find_gmod().unwrap();
    let c = content::Content::game(&gmod);
    let f = folder("real");
    let name = env::var("NAME").unwrap();
    assert!(name.starts_with("bw_test_"), "not over a map of somebody");
    let map = Document::parse(&fs::read(env::var("MAP").unwrap()).unwrap()).unwrap();
    let clear = |m: &str| build::leak::is_clear(&c, m);
    let start = std::time::Instant::now();
    let state = || reflect::state(&map, &c, Some(&f.join("kept")), &clear, &|| false);
    println!("{:?} {:?}", start.elapsed(), state());
    let out = build::build(
        &map,
        &c,
        &build::Settings {
            gmod: &gmod,
            folder: &f.join("build"),
            name: &name,
            full: false,
            anyway: false,
            solid: &HashSet::new(),
        },
        &AtomicBool::new(false),
        &|_, _| {},
    )
    .unwrap();
    let to = gmod.join(format!("garrysmod/maps/{name}.bsp"));
    fs::copy(out.map.as_ref().unwrap(), &to).unwrap();
    let s = Settings {
        gmod: &gmod,
        name: &name,
        hdr: true,
        plain: true,
        close: env::var("STAY").is_err(),
        points: state().points.len(),
    };
    let tell = |step: Step, n: u8| println!("{:?} {step:?} {n}", start.elapsed());
    let open = reflect::take(&s, &AtomicBool::new(false), &tell);
    println!("{:?} still open: {open:?}", start.elapsed());
    println!("kept {:?}", reflect::keep(&to, &map, &f.join("kept")));
    println!(
        "put {:?}",
        reflect::put(out.map.as_ref().unwrap(), &f.join("kept"))
    );
    println!("{:?}", state());
    fs::remove_dir_all(f).unwrap();
}

/// How long looking for places takes: `MAPS="a.vmf;b.vmf"`, as above.
#[test]
#[ignore = "needs maps"]
fn places_in_real_maps() {
    let gmod = content::find_gmod().unwrap();
    let c = content::Content::game(&gmod);
    for path in env::var("MAPS").unwrap().split(';') {
        let map = Document::parse(&fs::read(path).unwrap()).unwrap();
        let clear = |m: &str| build::leak::is_clear(&c, m);
        let start = std::time::Instant::now();
        let all = build::leak::spots::find(&map, &[], &clear, &|| false);
        println!(
            "{path} {:?}: {} places, open {}",
            start.elapsed(),
            all.at.len(),
            all.open
        );
        let s = reflect::state(&map, &c, None, &clear, &|| false);
        println!(
            "all {:?}: has {}, missing {}, shiny {}",
            start.elapsed(),
            s.points.len(),
            s.missing.len(),
            s.shiny
        );
    }
}
