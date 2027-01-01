use content::Content;
use share::{change_inside, find, pack, picture, read_upload, stage, Ask, Whose};
use std::collections::HashSet;
use std::path::PathBuf;
use std::{env, fs};
use vmf::Document;

fn folder(name: &str) -> PathBuf {
    let f = env::temp_dir().join(format!("brushwork-share-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&f);
    fs::create_dir_all(&f).unwrap();
    f
}

fn put(root: &std::path::Path, path: &str, data: &str) {
    let to = root.join(path);
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::write(to, data).unwrap();
}

/// A game folder with files from several places.
fn game() -> PathBuf {
    let g = folder(&format!("game{:?}", std::thread::current().id()).replace(['(', ')'], ""));
    put(
        &g,
        "garrysmod/materials/mine/wall.vmt",
        "LightmappedGeneric { $basetexture mine/wall $bumpmap mine/wall_n }",
    );
    put(&g, "garrysmod/materials/mine/wall.vtf", "12345");
    put(&g, "garrysmod/materials/mine/wall_n.vtf", "123");
    put(&g, "garrysmod/sound/creak.wav", "abc");
    put(&g, "garrysmod/sound/wind.wav", "abc");
    put(
        &g,
        "garrysmod/scripts/soundscapes_gm_test.txt",
        "\"a\" { \"playlooping\" { \"wave\" \"wind.wav\" } }",
    );
    put(
        &g,
        "garrysmod/addons/friend/materials/their/floor.vmt",
        "LightmappedGeneric { $basetexture their/floor }",
    );
    put(
        &g,
        "garrysmod/addons/friend/materials/their/floor.vtf",
        "12",
    );
    put(
        &g,
        "garrysmod/particles/mine.pcf",
        "<!-- dmx encoding binary 2 format pcf 1 -->\n\0\x01\0DmeParticleSystemDefinition\0\x01\0\0\0\0\0Mist\x000123456789abcdef\0\0\0\0",
    );
    put(
        &g,
        "sourceengine/materials/all/have.vmt",
        "LightmappedGeneric { }",
    );
    put(
        &g,
        "css/cstrike/materials/cs/crate.vmt",
        "LightmappedGeneric { }",
    );
    let css = g.join("css/cstrike").to_string_lossy().replace('\\', "/");
    put(
        &g,
        "garrysmod/cfg/mount.cfg",
        &format!("\"mountcfg\" {{ \"cstrike\" \"{css}\" }}"),
    );
    g
}

fn side(material: &str, plane: &str) -> String {
    format!("side {{ \"plane\" \"{plane}\" \"material\" \"{material}\" \"uaxis\" \"[1 0 0 0] 0.25\" \"vaxis\" \"[0 -1 0 0] 0.25\" }}")
}

fn map() -> Document {
    let sides = [
        ("MINE/WALL", "(0 64 64) (64 64 64) (64 0 64)"),
        ("THEIR/FLOOR", "(0 0 0) (64 0 0) (64 64 0)"),
        ("ALL/HAVE", "(0 64 64) (0 0 64) (0 0 0)"),
        ("CS/CRATE", "(64 64 0) (64 0 0) (64 0 64)"),
        ("NOT/THERE", "(64 64 64) (0 64 64) (0 64 0)"),
        ("ALL/HAVE", "(64 0 0) (0 0 0) (0 0 64)"),
    ]
    .map(|(m, p)| side(m, p))
    .join("\n");
    let text = format!(
        "world {{ \"id\" \"1\" \"classname\" \"worldspawn\" \"skyname\" \"painted\" solid {{ \"id\" \"2\" {sides} }} }}
entity {{ \"id\" \"3\" \"classname\" \"ambient_generic\" \"message\" \"*#Creak.wav\" \"origin\" \"0 0 0\" }}
entity {{ \"id\" \"4\" \"classname\" \"prop_static\" \"model\" \"models/no/such.mdl\" \"origin\" \"0 0 0\" }}
entity {{ \"id\" \"5\" \"classname\" \"info_particle_system\" \"effect_name\" \"mist\" \"origin\" \"0 0 0\" }}"
    );
    Document::parse(text.as_bytes()).unwrap()
}

#[test]
fn everything_a_map_uses_is_found_with_its_owner() {
    let g = game();
    let map = map();
    let scene = scene::build(&map);
    let u = find(&map, &scene, &Content::game(&g), "gm_test");
    let short = u
        .groups
        .iter()
        .map(|g| (g.whose, g.name.as_str(), g.what.as_str(), g.files.len()));
    assert_eq!(
        short.collect::<Vec<_>>(),
        [
            (Whose::Own, "Your other files", "1 file", 1),
            (Whose::Own, "Your particles", "1 particle file", 1),
            (Whose::Own, "Your sounds", "2 sounds", 2),
            (Whose::Own, "Your textures", "1 texture", 3),
            (Whose::Folder, "friend", "1 texture", 2),
            (Whose::Game, "Counter-Strike: Source", "1 texture", 1),
        ]
    );
    assert_eq!(u.groups[2].size, 6);
    let missing: Vec<_> = u
        .missing
        .iter()
        .map(|m| (m.name.as_str(), m.keys.len()))
        .collect();
    assert_eq!(
        missing,
        [("materials/not/there.vmt", 1), ("models/no/such.mdl", 1)]
    );
    // The wall and the crate are the same block.
    assert_eq!(u.groups[3].keys, [scene.items[0].key]);
    fs::remove_dir_all(g).unwrap();
}

/// A map file with one other part, before or after the files inside it.
fn bsp(after: bool) -> Vec<u8> {
    let mut d = vec![0; 8 + 64 * 16 + 4];
    d[..4].copy_from_slice(b"VBSP");
    let part = |d: &mut Vec<u8>, i: usize, data: &[u8]| {
        let at = d.len() as u32;
        d[8 + i * 16..12 + i * 16].copy_from_slice(&at.to_le_bytes());
        d[12 + i * 16..16 + i * 16].copy_from_slice(&(data.len() as u32).to_le_bytes());
        d.extend(data);
    };
    if !after {
        part(&mut d, 3, b"shapes");
    }
    part(&mut d, 40, b"");
    if after {
        part(&mut d, 3, b"shapes");
    }
    d
}

fn part(d: &[u8], i: usize) -> &[u8] {
    let n = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize;
    &d[n(8 + i * 16)..n(8 + i * 16) + n(12 + i * 16)]
}

#[test]
fn files_inside_a_map_can_be_swapped() {
    let none = HashSet::new();
    for after in [false, true] {
        let with = [
            ("materials/a.vmt", "first secret"),
            ("materials/b.vmt", "second"),
        ]
        .map(|(n, d)| (n.to_string(), d.as_bytes().to_vec()));
        let one = change_inside(&bsp(after), &none, &with).unwrap();
        assert_eq!(part(&one, 3), b"shapes");
        let two =
            change_inside(&one, &HashSet::from(["materials/a.vmt".to_string()]), &[]).unwrap();
        assert_eq!(part(&two, 3), b"shapes");
        let text = String::from_utf8_lossy(&two);
        assert!(text.contains("second") && !text.contains("secret") && !text.contains("a.vmt"));
        // Nothing to change gives the same files.
        assert_eq!(
            part(&change_inside(&two, &none, &[]).unwrap(), 40),
            part(&two, 40)
        );
    }
    assert!(change_inside(b"nonsense", &none, &[]).is_err());
}

#[test]
fn only_pictures_steam_takes_are_let_through() {
    let jpeg = |kind: u8, size: u16, chroma: u8| {
        let [a, b] = size.to_be_bytes();
        let mut d = vec![
            0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 1, 0xff, kind, 0, 17, 8, a, b, a, b, 3,
        ];
        d.extend([1, chroma, 0, 2, 0x11, 1, 3, 0x11, 1]);
        d
    };
    assert_eq!(picture::check(&jpeg(0xc0, 512, 0x22)), Ok(()));
    for (d, why) in [
        (jpeg(0xc2, 512, 0x22), "baseline"),
        (jpeg(0xc0, 256, 0x22), "512"),
        (jpeg(0xc0, 512, 0x11), "colours"),
        (vec![0x89, b'P'], "not a JPEG"),
        (vec![0xff, 0xd8, 0xff], "damaged"),
        (vec![0; 1_000_000], "1 MB"),
    ] {
        assert!(picture::check(&d).unwrap_err().contains(why), "{why}");
    }
}

#[test]
fn what_the_upload_tool_says_is_understood() {
    let start = "Garry's Mod Workshop Publisher 1.2\r\n\r\nBeginning creation process...\r\nPreparing Icon File...\r\nPreparing Addon File...\r\nRequesting a new Workshop Item ID...\r\n";
    let made = format!("{start}Success! Your new item ID is 3391234567!\r\nStarting Update...\r\nSetContentFile( gm_failed_error.gma )\r\n");
    let good = format!("{made}Success!\r\nAddon creation finished.\r\nIt is located at http://steamcommunity.com/sharedfiles/filedetails/?id=3391234567\r\n");
    let s = read_upload(&good);
    assert_eq!(
        (s.number.as_deref(), s.error, s.agree),
        (Some("3391234567"), None, false)
    );
    // The page is there but empty. Its number must not be lost.
    let s = read_upload(&format!("{made}Update failed! Timed out\r\n"));
    assert_eq!(s.number.as_deref(), Some("3391234567"));
    assert!(s.error.unwrap().contains("too long"));
    let s = read_upload(&format!("{start}Item creation failed! You must agree to Workshop ToS before you can publish content to workshop!\r\n"));
    assert!(s.agree && s.number.is_none() && s.error.is_some());
    assert!(read_upload("").error.unwrap().contains("Is Steam running"));
    assert_eq!(read_upload("Starting Update...\r\nSuccess!").error, None);

    assert_eq!(stage(start), Some(("Making its page", None)));
    assert_eq!(
        stage("Uploading content...\r\n 42% ( 1 MB / 2 MB )\r"),
        Some(("Uploading", Some(42)))
    );
    assert_eq!(stage(""), None);
}

#[test]
fn an_upload_is_remembered_for_the_same_map() {
    let f = folder("known");
    let list = f.join("deep/workshop.json");
    let map = PathBuf::from("C:\\Maps\\Gm_House.vmf");
    assert_eq!(share::known::get(&list, &map), None);
    let s = share::known::Shared {
        number: "12".into(),
        ..Default::default()
    };
    share::known::set(&list, &map, &s).unwrap();
    assert_eq!(
        share::known::get(&list, &PathBuf::from("c:/maps/gm_house.vmf")),
        Some(s)
    );
    fs::remove_dir_all(f).unwrap();
}

/// Uses the packing tool of the game on this computer, when there is one.
#[test]
fn a_map_is_packed_by_the_game_itself() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let g = game();
    let content = Content::game(&g);
    let map = map();
    let uses = find(&map, &scene::build(&map), &content, "gm_test");
    // The letters test that the tool never sees the whole path.
    let f = folder("gma é");
    let built = f.join("gm_test.bsp");
    fs::write(&built, bsp(false)).unwrap();
    let ids = |whose: &[Whose]| {
        uses.groups
            .iter()
            .filter(|g| whose.contains(&g.whose))
            .map(|g| g.id.clone())
            .collect::<Vec<_>>()
    };
    let ask = Ask {
        title: "Test \"house\"".into(),
        tags: vec!["Scenic".into()],
        with: ids(&[Whose::Own, Whose::Game]),
    };
    let out = f.join("out");
    let p = pack(&gmod, &content, &built, &uses, &ask, b"png", &out).unwrap();
    let names: Vec<&str> = p.files.keys().map(String::as_str).collect();
    // Another game's files stay out, even when asked for.
    assert_eq!(
        names,
        [
            "maps/gm_test.bsp",
            "maps/thumb/gm_test.png",
            "materials/mine/wall.vmt",
            "materials/mine/wall.vtf",
            "materials/mine/wall_n.vtf",
            "particles/mine.pcf",
            "sound/creak.wav",
            "sound/wind.wav"
        ]
    );
    let data = fs::read(&p.file).unwrap();
    assert!(data.starts_with(b"GMAD") && data.len() as u64 == p.size);
    let text = String::from_utf8_lossy(&data);
    assert!(
        text.contains("Test \"house\"")
            && text.contains("soundscapes_gm_test.txt")
            && text.contains("maps/gm_test_particles.txt")
            && !text.contains("their/floor")
    );
    assert!(pack(
        &gmod,
        &content,
        &built,
        &uses,
        &Ask {
            tags: vec!["best".into()],
            ..ask.clone()
        },
        b"",
        &out
    )
    .is_err());
    assert!(pack(
        &gmod,
        &content,
        &built,
        &uses,
        &Ask {
            title: " ".into(),
            ..ask
        },
        b"",
        &out
    )
    .is_err());
    fs::remove_dir_all(g).unwrap();
    fs::remove_dir_all(f).unwrap();
}
