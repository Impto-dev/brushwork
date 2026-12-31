//! Archives made by the test itself, then the real game when it is installed.

use content::{model::Model, vmt::Material, vtf::Texture, Content, Pack};
use std::time::Instant;
use std::{fs, path::PathBuf};

fn folder(name: &str) -> PathBuf {
    let f = std::env::temp_dir().join(format!("gme-{name}-{}", std::process::id()));
    fs::create_dir_all(&f).unwrap();
    f
}

fn gma(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut d = b"GMAD\x03".to_vec();
    d.extend([0; 16]);
    d.extend(b"\0name\0about\0author\0\x01\0\0\0");
    for (i, (name, data)) in files.iter().enumerate() {
        d.extend((i as u32 + 1).to_le_bytes());
        d.extend(name.as_bytes());
        d.push(0);
        d.extend((data.len() as u64).to_le_bytes());
        d.extend([0; 4]);
    }
    d.extend([0; 4]);
    files.iter().for_each(|(_, data)| d.extend(*data));
    d
}

#[test]
fn reads_addons_plain_and_squeezed() {
    let f = folder("addons");
    let data = gma(&[("lua/a.lua", b"skip me"), ("materials/A/b.vmt", b"hello")]);
    fs::write(f.join("a.gma"), &data).unwrap();
    let mut squeezed = Vec::new();
    let known = lzma_rs::compress::Options {
        unpacked_size: lzma_rs::compress::UnpackedSize::WriteToHeader(Some(data.len() as u64)),
    };
    lzma_rs::lzma_compress_with_options(&mut &data[..], &mut squeezed, &known).unwrap();
    fs::write(f.join("a_legacy.bin"), squeezed).unwrap();
    let plain = Pack::gma(&f.join("a.gma")).unwrap();
    let old = Pack::squeezed_gma(&f.join("a_legacy.bin"), &f.join("cache")).unwrap();
    for pack in [plain, old] {
        assert_eq!(pack.len(), 1);
        let mut c = Content::default();
        c.add_pack(pack);
        assert_eq!(
            c.read("materials\\a\\B.vmt").as_deref(),
            Some(&b"hello"[..])
        );
        assert_eq!(c.read("lua/a.lua"), None);
    }
    fs::write(f.join("cut.gma"), &data[..40]).unwrap();
    assert!(Pack::gma(&f.join("cut.gma")).is_err());
    fs::remove_dir_all(f).unwrap();
}

#[test]
fn games_ticked_in_garrys_mod_are_used() {
    let f = folder("ticked");
    let put = |path: &str, data: &str| {
        let to = f.join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, data).unwrap();
    };
    let cfg = "GarrysMod/garrysmod/cfg/mountdepots.txt";
    put(
        cfg,
        "\"gamedepotsystem\" { \"hl2\" \"1\" \"zz_one\" \"1\" \"zz_off\" \"0\" \"zz_gone\" \"1\" \"../up\" \"1\" }",
    );
    put("GarrysMod/garrysmod/materials/mine.vmt", "mine");
    put("GarrysMod/sourceengine/materials/z.vmt", "game");
    for (folder, inside) in [("Game One/zz_one", "a"), ("Off/zz_off", "b"), ("up", "c")] {
        put(&format!("{folder}/gameinfo.txt"), "");
        put(&format!("{folder}/materials/{inside}.vmt"), "old");
    }
    put("Game One/zz_one/materials/z.vmt", "other");
    put("Game One/zz_one_dlc1/materials/a.vmt", "one");
    put("Game One/zz_one_dlc2/materials/a.vmt", "two");
    let c = Content::game(&f.join("GarrysMod"));
    // Garry's Mod first, then other games, then what the player put there.
    assert_eq!(c.list("materials", ".vmt"), ["z", "a", "mine"]);
    let (sources, all) = content::shelf::list(&c, false);
    let from: Vec<_> = all.iter().map(|(s, _)| sources[*s].id.as_str()).collect();
    assert_eq!(from, ["gmod", "game zz_one", "own"]);
    // None of these has the texture it should, but none asks for one either.
    assert_eq!(content::shelf::broken(&c, false), [""; 0]);
    put(
        "GarrysMod/garrysmod/materials/bad.vmt",
        "x { $basetexture no/where }",
    );
    put(
        "GarrysMod/garrysmod/materials/good.vmt",
        "x { $basetexture some }",
    );
    put("GarrysMod/garrysmod/materials/some.vtf", "");
    put("GarrysMod/garrysmod/models/empty.mdl", "");
    assert_eq!(content::shelf::broken(&c, false), ["bad"]);
    assert_eq!(content::shelf::broken(&c, true), ["empty"]);
    assert!(!c.idle_games().contains(&"zps".to_string()));
    put("Zombies/zps/gameinfo.txt", "");
    let again = Content::game(&f.join("GarrysMod"));
    assert!(again.idle_games().contains(&"zps".to_string()));
    let text = |p: &str| c.read(p).map(|d| String::from_utf8(d).unwrap());
    assert_eq!(text("materials/a.vmt").as_deref(), Some("two"));
    assert_eq!(text("materials/z.vmt").as_deref(), Some("game"));
    let owner = c.origin("materials/a.vmt").unwrap();
    assert_eq!(*owner, content::Origin::Mounted("zz_one".into()));
    assert_eq!(c.read_addon("materials/a.vmt"), None);
    fs::remove_dir_all(f).unwrap();
}

#[test]
fn a_map_cannot_read_files_outside_the_game() {
    let f = folder("outside");
    fs::create_dir_all(f.join("game")).unwrap();
    fs::write(f.join("secret.txt"), "x").unwrap();
    let mut c = Content::default();
    c.add_folder(f.join("game"));
    assert!(c.read("../secret.txt").is_none());
    assert!(c.read("materials/..\\../secret.txt").is_none());
    assert!(c.read(f.join("secret.txt").to_str().unwrap()).is_none());
    fs::remove_dir_all(f).unwrap();
}

#[test]
fn reads_the_installed_game() {
    let Some(gmod) = content::find_gmod() else {
        println!("Garry's Mod is not installed here, skipped");
        return;
    };
    let t = Instant::now();
    let c = Content::game(&gmod);
    println!("game listed in {:?}", t.elapsed());
    for name in [
        "brick/brickwall001a",
        "tools/toolsnodraw",
        "gm_construct/grass",
    ] {
        let Some(m) = Material::load(&c, name) else {
            assert_ne!(name, "brick/brickwall001a");
            continue;
        };
        let path = format!("materials/{}.vtf", m.get("$basetexture").unwrap());
        let t = Texture::parse(&c.read(&path).unwrap(), 1024).unwrap();
        println!(
            "{name}: {}x{} {:?}, {} sizes",
            t.width,
            t.height,
            t.format,
            t.mips.len()
        );
    }
    let t = Instant::now();
    let (materials, models) = (c.list("materials", ".vmt"), c.list("models", ".mdl"));
    println!(
        "{} materials, {} models in {:?}",
        materials.len(),
        models.len(),
        t.elapsed()
    );
    assert!(materials.contains(&"brick/brickwall001a".into()));
    let t = Instant::now();
    let classes = content::fgd::load(&gmod);
    println!("{} kinds of entity in {:?}", classes.len(), t.elapsed());
    let find = |n: &str| classes.iter().find(|c| c.name == n).unwrap();
    let door = find("func_door");
    assert!(door.solid && !door.about.is_empty());
    assert!(
        door.keys
            .iter()
            .any(|k| k.name == "speed" && k.default == "100"),
        "{door:?}"
    );
    assert!(
        door.keys.iter().any(|k| k.name == "targetname"),
        "from the class it is based on"
    );
    let movement = door.keys.iter().find(|k| k.name == "spawnflags").unwrap();
    assert!(
        movement.kind == "flags" && movement.choices.len() > 5,
        "{movement:?}"
    );
    // What it can be told, and what it tells.
    let named = |list: &[content::fgd::Signal], n: &str| list.iter().any(|s| s.name == n);
    assert!(named(&door.inputs, "Open") && named(&door.outputs, "OnFullyOpen"));
    assert!(named(&door.inputs, "Kill"), "from the class it is based on");
    assert!(named(&find("func_button").outputs, "OnPressed"));
    // It has a choice without a value, and everything after that counts too.
    let auto = find("logic_auto");
    assert!(named(&auto.outputs, "OnMapSpawn"));
    let state = auto.keys.iter().find(|k| k.name == "globalstate").unwrap();
    assert_eq!(state.choices[0], (String::new(), "--- None ---".into()));
    assert!(state.choices.len() > 5);
    assert!(named(&find("logic_relay").inputs, "Trigger"));
    assert!(!door.keys.iter().any(|k| k.name == "open"));
    // Without this a lamp would shine just as strong at any distance.
    for lamp in ["light", "light_spot"] {
        let fade = find(lamp).keys.iter().find(|k| k.name == "_quadratic_attn");
        assert_eq!(fade.unwrap().default, "1", "{lamp}");
    }
    let light = find("light").keys.iter().find(|k| k.name == "_light");
    assert_eq!(light.unwrap().default, "255 255 255 200");
    assert!(!find("lua_run").solid && !find("prop_static").solid);
    let kind = |name: &str| {
        let m = Model::load(&c, &format!("models/{name}.mdl"), 0).unwrap();
        (m.still, m.moves)
    };
    // Looks like it can stand still, but the game says no.
    assert_eq!(kind("props_junk/wood_crate001a"), (false, true));
    assert_eq!(kind("props_c17/concrete_barrier001a"), (true, false));
    let m = Model::load(&c, "models/props_c17/oildrum001.mdl", 0).unwrap();
    println!("oil drum: {:?}, {} points", m.meshes, m.vertices.len() / 8);
    let tallest = m.vertices.chunks(8).map(|v| v[2]).fold(0.0, f32::max);
    assert!((40.0..50.0).contains(&tallest), "{tallest}");
}

/// Slow, so only run by hand: `cargo test --release -p content -- --ignored --nocapture`
#[test]
#[ignore]
fn lists_the_workshop() {
    let gmod = content::find_gmod().expect("Garry's Mod");
    let t = Instant::now();
    let cache = folder("workshop");
    let packs = content::workshop(&gmod, &cache);
    let took = t.elapsed();
    let folder = gmod.join("../../workshop/content/4000");
    let there = fs::read_dir(folder).unwrap().count();
    assert_eq!(packs.len(), there, "some addons could not be read");
    let files: usize = packs.iter().map(Pack::len).sum();
    // Unpack one old addon completely, the way a missing texture would.
    let mut c = Content::default();
    packs
        .into_iter()
        .filter(Pack::is_squeezed)
        .take(3)
        .for_each(|p| {
            let name = p.names().next().map(String::from);
            c.add_pack(p);
            if let Some(n) = name {
                assert!(c.read(&n).is_some(), "{n}");
            }
        });
    let _ = fs::remove_dir_all(cache);
    println!("{there} addons, {files} files in {took:?}");
}
