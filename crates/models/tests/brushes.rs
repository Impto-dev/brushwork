//! Brushes of a map that become props, with the real compiler. Skipped where Garry's Mod is not installed.
use content::{model::Model, solid::Solid, Content};
use models::{brushes, Library, With};
use std::sync::atomic::AtomicBool;

fn stairs(steps: i32, extra: &str) -> vmf::Document {
    let mut text = String::from("world\n{\n\"classname\" \"worldspawn\"\n}\n");
    let map = vmf::Document::parse(text.as_bytes()).unwrap();
    let mut batch = edit::Batch::new(&map);
    for i in 0..steps {
        let low = [f64::from(i) * 16.0 + 100.0, 200.0, 300.0];
        let high = [low[0] + 16.0, 264.0, 308.0 + f64::from(i) * 8.0];
        batch
            .run(&edit::Command::AddBlock {
                low,
                high,
                material: "brick/brickwall001a".into(),
            })
            .unwrap();
    }
    text = String::from_utf8(batch.finish().map.to_bytes()).unwrap() + extra;
    vmf::Document::parse(text.as_bytes()).unwrap()
}

fn keys(map: &vmf::Document) -> Vec<u32> {
    let world = map.blocks("world").next().unwrap();
    world.blocks("solid").map(|s| s.key()).collect()
}

#[test]
fn stairs_become_a_prop_in_the_same_place() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let folder = std::env::temp_dir().join(format!("brushwork-brushes-{}", std::process::id()));
    let library = Library {
        folder: folder.join("library"),
    };
    let mut content = Content::game(&gmod);
    content.add_models(library.folder.clone());
    let with = With {
        gmod: &gmod,
        content: &content.clone(),
        work: &folder.join("make"),
        stop: &AtomicBool::new(false),
    };
    let map = stairs(6, "");
    let made = brushes::props(&map, &keys(&map), "My stairs", &library, &with).unwrap();
    assert_eq!(made.cards.len(), 1);
    assert!(keys(&made.map.map).is_empty());
    let prop = made.map.map.blocks("entity").next().unwrap();
    assert_eq!(prop.get("classname").unwrap(), "prop_static");
    let origin = scene::math::vec3(&prop.get("origin").unwrap()).unwrap();
    let path = prop.get("model").unwrap();
    let model = Model::load(&content, &path, 0).unwrap();
    assert!(model.still);
    // Every corner of the brushes is a corner of the prop.
    let got: Vec<[f64; 3]> = model
        .vertices
        .as_chunks::<8>()
        .0
        .iter()
        .map(|v| [0, 1, 2].map(|i| f64::from(v[i]) + origin[i]))
        .collect();
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.05);
    for (key, block) in keys(&map).iter().map(|k| (k, map.find(*k).unwrap())) {
        for (_, side) in scene::brush::sides(block) {
            for p in side.corners {
                assert!(got.iter().any(|q| near(p, *q)), "{p:?} of {key} is gone");
            }
        }
    }
    // The picture lies as it did: one point of the top of the first step.
    let (_, top) = scene::brush::sides(map.find(keys(&map)[0]).unwrap())
        .into_iter()
        .find(|(_, s)| s.normal[2] > 0.9)
        .unwrap();
    let p = top.corners[0];
    let want = top.uv(p).map(|n| n / 512.0);
    let same = |v: &[f32; 8]| {
        near([0, 1, 2].map(|i| f64::from(v[i]) + origin[i]), p)
            && v[5] > 0.9
            && (0..2).all(|i| {
                let off = (f64::from(v[6 + i]) - want[i]).rem_euclid(1.0);
                off.min(1.0 - off) < 0.01
            })
    };
    assert!(
        model.vertices.as_chunks::<8>().0.iter().any(same),
        "{want:?}"
    );
    // One part to bump into for each step, so you can still walk up.
    let solid = Solid::load(&content, &path, &model).unwrap();
    assert_eq!(solid.parts.len(), 6);

    // Taking it back leaves nothing.
    made.forget(&library);
    assert!(library.cards().is_empty());
    assert!(!folder.join("library/from maps/my_stairs_1.obj").exists());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn large_things_become_several_props() {
    let map = stairs(200, "");
    let all = brushes::portions(&map, &keys(&map)).unwrap();
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|p| p.len() == 50));
    assert_eq!(all.concat().len(), 200);
    assert!(brushes::portions(&map, &[]).is_err());
}

#[test]
fn several_things_become_props_in_one_change() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let folder = std::env::temp_dir().join(format!("brushwork-many-{}", std::process::id()));
    let library = Library {
        folder: folder.join("library"),
    };
    let mut content = Content::game(&gmod);
    content.add_models(library.folder.clone());
    let with = With {
        gmod: &gmod,
        content: &content.clone(),
        work: &folder.join("make"),
        stop: &AtomicBool::new(false),
    };
    let map = stairs(5, "");
    let all = keys(&map);
    // Two with the same name must not become the same model.
    let things: Vec<(String, Vec<u32>)> = all[..4]
        .chunks(1)
        .map(|k| ("wall".to_string(), k.to_vec()))
        .collect();
    let told = std::sync::Mutex::new(Vec::new());
    let tell = |done: usize, of: usize| told.lock().unwrap().push((done, of));
    let made = brushes::many(&map, &things, &library, &with, &tell).unwrap();
    assert_eq!(keys(&made.map.map), all[4..]);
    let models: std::collections::HashSet<String> = made
        .map
        .map
        .blocks("entity")
        .filter_map(|e| e.get("model"))
        .collect();
    assert_eq!(models.len(), 4);
    assert!(models.iter().all(|m| Model::load(&content, m, 0).is_some()));
    let told = told.into_inner().unwrap();
    assert!(told.contains(&(0, 4)) && told.contains(&(4, 4)));
    made.forget(&library);
    // One that can't be a prop stops all of them, and leaves nothing behind.
    let bad = [things[0].clone(), ("gone".into(), vec![999_999])];
    assert!(brushes::many(&map, &bad, &library, &with, &|_, _| {}).is_err());
    assert!(library.cards().is_empty());
    let _ = std::fs::remove_dir_all(folder);
}
