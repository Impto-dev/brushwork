//! Files as other programs write them.
use base64::{prelude::BASE64_STANDARD, Engine};
use models::{read, See};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn folder(name: &str) -> PathBuf {
    let f = std::env::temp_dir().join(format!("brushwork-files-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&f).unwrap();
    f
}

fn load(file: &Path) -> Result<models::Shape, String> {
    let work = file.parent().unwrap().join("work");
    read(file, &work, &AtomicBool::new(false))
}

/// One triangle, two metres to the right and one up, moved and mirrored by its node.
fn gltf(node: &str, more: &str) -> String {
    let mut data: Vec<u8> = [0.0f32, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0, 0.0]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    data.extend([0u16, 1, 2].iter().flat_map(|n| n.to_le_bytes()));
    format!(
        r#"{{"asset":{{"version":"2.0"}},{more}"scenes":[{{"nodes":[0]}}],"scene":0,
        "nodes":[{{"name":"Sign","mesh":0,{node}}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],
        "materials":[{{"name":"Glass","alphaMode":"BLEND","doubleSided":true,"pbrMetallicRoughness":{{"baseColorFactor":[1,0,0,0.5]}}}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],
        "bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],
        "buffers":[{{"byteLength":42,"uri":"data:application/octet-stream;base64,{}"}}]}}"#,
        BASE64_STANDARD.encode(data)
    )
}

#[test]
fn gltf_stands_up_and_faces_the_right_way() {
    let f = folder("gltf");
    let file = f.join("sign.gltf");
    std::fs::write(&file, gltf(r#""translation":[0,3,0]"#, "")).unwrap();
    let shape = load(&file).unwrap();
    assert_eq!((shape.objects[0].name.as_str(), shape.count()), ("Sign", 1));
    // Up is Y in the file, and Z here. It looks at whoever stands in front, which is -Y in Blender.
    let t = &shape.objects[0].tris[0];
    assert_eq!(t.at, [[0.0, 0.0, 3.0], [2.0, 0.0, 3.0], [0.0, 0.0, 4.0]]);
    assert_eq!(t.normal[0].map(f64::round), [0.0, -1.0, 0.0]);
    let p = &shape.paints[t.paint];
    assert_eq!(
        (p.name.as_str(), p.see, p.two_sided),
        ("Glass", See::Through, true)
    );

    // Mirrored, it still looks the way its corners go round.
    std::fs::write(&file, gltf(r#""scale":[-1,1,1]"#, "")).unwrap();
    let t = load(&file).unwrap().objects[0].tris[0].clone();
    let n = t.cross();
    assert!(n[1] < 0.0 && t.normal[0][1] < 0.0, "{t:?}");
    std::fs::remove_dir_all(f).unwrap();
}

#[test]
fn files_that_do_not_work_say_why() {
    let f = folder("bad");
    let say = |name: &str, data: &str| {
        let file = f.join(name);
        std::fs::write(&file, data).unwrap();
        load(&file).unwrap_err()
    };
    let packed = gltf(
        r#""translation":[0,0,0]"#,
        r#""extensionsRequired":["KHR_draco_mesh_compression"],"#,
    );
    assert!(say("packed.gltf", &packed)
        .to_lowercase()
        .contains("compress"));
    assert!(say("empty.obj", "# nothing\n").contains("nothing"));
    say("broken.glb", "glTF nonsense");
    say("broken.gltf", "{");
    assert!(say("picture.png", "").contains("not a model"));
    let gone = load(&f.join("gone.glb")).unwrap_err();
    assert!(gone.contains("gone.glb"), "{gone}");
    std::fs::remove_dir_all(f).unwrap();
}
