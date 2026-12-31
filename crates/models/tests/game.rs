//! With the real compiler. Skipped where Garry's Mod is not installed.
use content::{model::Model, solid::Solid, Content};
use models::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// An L made of two boxes that are one shape, with a dent, 2 metres long. One side is red.
const L: &str = "mtllib none.mtl\no L\nv 0 0 0\nv 2 0 0\nv 2 1 0\nv 1 1 0\nv 1 3 0\nv 0 3 0\nv 0 0 -1\nv 2 0 -1\nv 2 1 -1\nv 1 1 -1\nv 1 3 -1\nv 0 3 -1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl Red paint\nf 1/1 2/2 3/3 4/4\nf 1/1 4/2 5/3 6/4\nusemtl Rest\nf 10 9 8 7\nf 12 11 10 7\nf 1 7 8 2\nf 2 8 9 3\nf 3 9 10 4\nf 4 10 11 5\nf 5 11 12 6\nf 6 12 7 1\n";

fn work(name: &str) -> PathBuf {
    let f = std::env::temp_dir().join(format!("brushwork-models-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&f).unwrap();
    f
}

fn near(a: [f64; 3], b: [f64; 3], by: f64) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < by)
}

#[test]
fn a_model_comes_out_the_way_it_went_in() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let folder = work("l");
    let file = folder.join("My L (new).obj");
    std::fs::write(&file, L).unwrap();
    let stop = AtomicBool::new(false);
    let shape = read(&file, &folder.join("read"), &stop).unwrap();
    assert_eq!(shape.count(), 20);
    let library = Library {
        folder: folder.join("library"),
    };
    let mut content = Content::game(&gmod);
    content.add_models(library.folder.clone());
    let with = With {
        gmod: &gmod,
        content: &content.clone(),
        work: &folder.join("make"),
        stop: &stop,
    };
    let mut s = Settings {
        unit: 32.0,
        sound: "wood".into(),
        ..Settings::default()
    };
    let card = library
        .bring(&file, stamp(&file).unwrap(), &shape, &s, &with)
        .unwrap();
    assert_eq!(card.name, "my_l_new");
    assert!(
        near(card.made.size, [64.0, 32.0, 96.0], 0.01),
        "{:?}",
        card.made
    );
    assert_eq!(card.made.bumps, 2);

    let home = library.home().unwrap();
    let path = format!("models/{home}/my_l_new.mdl");
    let model = Model::load(&content, &path, 0).unwrap();
    assert!(model.still && !model.moves);
    // Every corner is where it was, so blocks and prop fit together.
    let bottom = base(&shape, &s);
    let want: Vec<[f64; 3]> = sized(&shape, &s, bottom)
        .iter()
        .flat_map(|(_, o)| &o.tris)
        .flat_map(|t| t.at)
        .collect();
    let got: Vec<[f64; 3]> = model
        .vertices
        .as_chunks::<8>()
        .0
        .iter()
        .map(|v| [v[0].into(), v[1].into(), v[2].into()])
        .collect();
    for p in &want {
        assert!(
            got.iter().any(|q| near(*p, *q, 0.05)),
            "{p:?} is not in {got:?}"
        );
    }
    // Sides look outwards: the red one is at the front.
    let red = model
        .meshes
        .iter()
        .find(|m| m.material.ends_with("red_paint"))
        .unwrap();
    for i in &model.indices[red.start..red.start + red.count] {
        let v = &model.vertices[*i as usize * 8..][..8];
        assert!(
            (v[4] + 1.0).abs() < 0.01 && (v[1] + 16.0).abs() < 0.05,
            "{v:?}"
        );
    }
    for m in &model.meshes {
        assert!(
            content::shelf::material_shows(&content, &m.material),
            "{}",
            m.material
        );
    }
    let solid = Solid::load(&content, &path, &model).unwrap();
    assert_eq!(solid.parts.len(), 2);
    let all = solid.parts.iter().flatten();
    assert!(
        all.clone()
            .all(|p| p[2] > -0.5 && p[2] < 96.5 && p[0].abs() < 32.5 && p[1].abs() < 16.5),
        "{solid:?}"
    );
    assert_eq!(library.of(&path).unwrap().name, "my_l_new");

    // As blocks
    s.uses.insert("L".into(), Use::Blocks);
    let card = library
        .bring(&file, stamp(&file).unwrap(), &shape, &s, &with)
        .unwrap();
    assert_eq!(
        (card.made.blocks.len(), card.made.prop, card.older),
        (2, false, false)
    );
    let map = edit::new_map();
    let values = vec![
        ("model".to_string(), path.clone()),
        ("angles".to_string(), "0 90 0".to_string()),
    ];
    let done = place(
        &map,
        &card,
        &home,
        "prop_static",
        [128.0, 0.0, 16.0],
        &values,
    )
    .unwrap();
    let scene = scene::build(&done.map);
    let blocks: Vec<_> = scene
        .items
        .iter()
        .filter(|i| i.kind == scene::Kind::Brush)
        .collect();
    assert_eq!((blocks.len(), scene.items.len()), (2, 2));
    assert!(
        scene.materials.iter().any(|m| m.ends_with("/red_paint")),
        "{:?}",
        scene.materials
    );
    let found = scene
        .vertices
        .chunks_exact(scene.vertices.len() / (scene.vertices.len() / 8));
    let _ = found;

    // The file changes, and then the person wants the old one after all.
    std::thread::sleep(std::time::Duration::from_millis(700));
    s.uses.clear();
    std::fs::write(&file, L.replace(" 3 ", " 4 ")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!(library.changed(&["my_l_new".into()]), ["my_l_new"]);
    let shape = read(&file, &folder.join("read"), &stop).unwrap();
    let card = library
        .bring(&file, stamp(&file).unwrap(), &shape, &s, &with)
        .unwrap();
    assert!(card.older && near(card.made.size, [64.0, 32.0, 128.0], 0.01));
    assert_eq!(card.changes, ["L: bigger"]);
    let high = |c: &Content| {
        Model::load(c, &path, 0)
            .unwrap()
            .vertices
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| v[2])
            .fold(0.0, f32::max)
    };
    assert!((high(&content) - 128.0).abs() < 0.1);
    let old = library.back("my_l_new").unwrap();
    assert!((high(&content) - 96.0).abs() < 0.1 && near(old.made.size, [64.0, 32.0, 96.0], 0.01));
    assert_eq!(old.changes, ["L: smaller"]);
    assert!(library.changed(&["my_l_new".into()]).is_empty());
    library.back("my_l_new").unwrap();
    assert!((high(&content) - 128.0).abs() < 0.1);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Everybody who plays the map must see the model, without downloading anything else.
#[test]
fn maps_carry_the_model() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let folder = work("map");
    let file = folder.join("two parts.obj");
    // Another box beside the first shape, that becomes a prop.
    let more = "o Box\nv 3 0 0\nv 4 0 0\nv 4 1 0\nv 3 1 0\nv 3 0 -1\nv 4 0 -1\nv 4 1 -1\nv 3 1 -1\nusemtl Rest\nf 13 14 15 16\nf 20 19 18 17\nf 13 17 18 14\nf 14 18 19 15\nf 15 19 20 16\nf 16 20 17 13\n";
    std::fs::write(&file, format!("{L}{more}")).unwrap();
    let stop = AtomicBool::new(false);
    let shape = read(&file, &folder.join("read"), &stop).unwrap();
    let library = Library {
        folder: folder.join("library"),
    };
    let mut content = Content::game(&gmod);
    content.add_models(library.folder.clone());
    let with = With {
        gmod: &gmod,
        content: &content.clone(),
        work: &folder.join("make"),
        stop: &stop,
    };
    let mut s = Settings::default();
    s.uses.insert("L".into(), Use::Blocks);
    let card = library
        .bring(&file, stamp(&file).unwrap(), &shape, &s, &with)
        .unwrap();
    assert!(card.made.prop && card.made.blocks.len() == 2);
    let home = library.home().unwrap();
    let room = edit::Command::Room {
        low: [-512.0, -512.0, 0.0],
        high: [512.0, 512.0, 512.0],
        wall: 16.0,
        material: "brick/brickwall001a".into(),
    };
    let map = edit::apply(&edit::new_map(), &room).unwrap().map;
    let spawn = edit::Command::AddEntity {
        class: "info_player_start".into(),
        origin: [-300.0, 0.0, 20.0],
        values: Vec::new(),
    };
    let map = edit::apply(&map, &spawn).unwrap().map;
    let values = [
        ("model".to_string(), format!("models/{home}/two_parts.mdl")),
        ("solid".to_string(), "6".to_string()),
    ];
    let map = place(&map, &card, &home, "prop_static", [0.0, 0.0, 16.0], &values)
        .unwrap()
        .map;
    let settings = build::Settings {
        gmod: &gmod,
        folder: &folder.join("build"),
        name: "brushwork_model_test",
        full: false,
        anyway: false,
        solid: &build::solid_kinds(&gmod),
    };
    let done = build::build(&map, &content, &settings, &stop, &|_, _| {}).unwrap();
    assert!(
        !done.log.contains("Error loading studio model"),
        "{}",
        done.log
    );
    let bsp = std::fs::read(
        done.map
            .unwrap_or_else(|| panic!("{:?}\n{}", done.problems, done.log)),
    )
    .unwrap();
    let has = |n: &str| {
        bsp.windows(n.len())
            .any(|w| w.eq_ignore_ascii_case(n.as_bytes()))
    };
    for n in [
        format!("models/{home}/two_parts_prop.mdl"),
        format!("models/{home}/two_parts_prop.phy"),
        format!("materials/models/{home}/two_parts/rest.vtf"),
        format!("materials/{home}/two_parts/red_paint.vmt"),
        format!("materials/models/{home}/two_parts/red_paint.vtf"),
    ] {
        assert!(has(&n), "{n} is not in the map");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// BRUSHWORK_MODEL=file cargo test -p models --test game -- --ignored --nocapture
#[test]
#[ignore]
fn a_file_from_outside() {
    let file = PathBuf::from(std::env::var("BRUSHWORK_MODEL").unwrap());
    let folder = work("outside");
    let stop = AtomicBool::new(false);
    let at = std::time::Instant::now();
    let shape = read(&file, &folder.join("read"), &stop).unwrap();
    println!(
        "read in {:?}: {} triangles, {:?}",
        at.elapsed(),
        shape.count(),
        shape.bounds()
    );
    for o in &shape.objects {
        println!("  {} {}", o.name, o.tris.len());
    }
    for p in &shape.paints {
        println!(
            "  {} {:?} picture {:?}",
            p.name,
            p.color,
            p.picture.as_ref().map(|p| p.len())
        );
    }
    println!("{:?}", shape.notes);
    let gmod = content::find_gmod().unwrap();
    let library = Library {
        folder: folder.join("library"),
    };
    let mut content = Content::game(&gmod);
    content.add_models(library.folder.clone());
    let with = With {
        gmod: &gmod,
        content: &content.clone(),
        work: &folder.join("make"),
        stop: &stop,
    };
    let at = std::time::Instant::now();
    let card = library
        .bring(
            &file,
            stamp(&file).unwrap(),
            &shape,
            &Settings::default(),
            &with,
        )
        .unwrap();
    println!("made in {:?}: {:?}", at.elapsed(), card.made);
    std::fs::remove_dir_all(folder).unwrap();
}
