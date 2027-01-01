//! Small maps and addons made by the tests, and with BRUSHWORK_ONLINE the real thing.

use content::{Content, Inside, Origin};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use workshop::{find, keep, keep_addon, maps, steam, tools};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let f = std::env::temp_dir().join(format!("brushwork-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&f);
        fs::create_dir_all(&f).unwrap();
        Folder(f)
    }

    fn put(&self, path: &str, data: &[u8]) -> PathBuf {
        let to = self.0.join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(&to, data).unwrap();
        to
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `way` 14 is how maps squeeze files.
fn zip(files: &[(&str, &[u8], u16)]) -> Vec<u8> {
    let (mut data, mut list) = (Vec::new(), Vec::new());
    for (name, text, way) in files {
        let stored = if *way == 14 {
            let mut out = Vec::new();
            lzma_rs::lzma_compress(&mut &text[..], &mut out).unwrap();
            // Five settings, then eight bytes for the size, which a zip leaves out.
            [&[9, 20, 5, 0], &out[..5], &out[13..]].concat()
        } else {
            text.to_vec()
        };
        let sizes = [stored.len() as u32, text.len() as u32]
            .map(u32::to_le_bytes)
            .concat();
        let start = data.len() as u32;
        data.extend(b"PK\x03\x04\x0a\0\0\0");
        data.extend(way.to_le_bytes());
        data.extend([0; 8]);
        data.extend(&sizes);
        data.extend((name.len() as u16).to_le_bytes());
        data.extend([0, 0]);
        data.extend(name.as_bytes());
        data.extend(&stored);
        list.extend(b"PK\x01\x02\x0a\0\x0a\0\0\0");
        list.extend(way.to_le_bytes());
        list.extend([0; 8]);
        list.extend(&sizes);
        list.extend((name.len() as u16).to_le_bytes());
        list.extend([0; 12]);
        list.extend(start.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (from, size) = (data.len() as u32, list.len() as u32);
    data.extend(&list);
    data.extend(b"PK\x05\x06\0\0\0\0");
    data.extend([files.len() as u16; 2].map(u16::to_le_bytes).concat());
    data.extend(size.to_le_bytes());
    data.extend(from.to_le_bytes());
    data.extend(b"\x04\0XZP1");
    data
}

fn bsp(zip: &[u8]) -> Vec<u8> {
    let mut d = vec![0; 8 + 64 * 16 + 4];
    d[..4].copy_from_slice(b"VBSP");
    let start = d.len() as u32;
    d[648..652].copy_from_slice(&start.to_le_bytes());
    d[652..656].copy_from_slice(&(zip.len() as u32).to_le_bytes());
    d.extend(zip);
    d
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

static GO: AtomicBool = AtomicBool::new(false);

fn house() -> Vec<u8> {
    bsp(&zip(&[
        ("materials/House/Wall.vmt", b"plain", 0),
        (
            "materials/house/roof.vmt",
            b"squeezed squeezed squeezed",
            14,
        ),
        ("materials/maps/gm_house/shiny_1_2_3.vmt", b"no use", 0),
        ("lua/evil.lua", b"no", 0),
        ("materials/../../out.vmt", b"no", 0),
    ]))
}

#[test]
fn keeps_what_came_inside_a_map() {
    let f = Folder::new("keep");
    let addon = f.put(
        "a.gma",
        &gma(&[("lua/a.lua", b"x"), ("maps/gm_house.bsp", &house())]),
    );
    let found = maps(&addon, &f.0).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "gm_house");
    let kept = f.0.join("kept");
    let file = keep(&found[0], &kept, &GO).unwrap().unwrap();
    // The same map again is the same file.
    assert_eq!(keep(&found[0], &kept, &GO).unwrap(), Some(file));
    assert_eq!(fs::read_dir(&kept).unwrap().count(), 1);
    let mut c = Content::default();
    c.add_kept(&kept);
    assert_eq!(
        c.list("materials", ""),
        ["house/roof.vmt", "house/wall.vmt"]
    );
    let read = |n: &str| c.read(n).map(|d| String::from_utf8(d).unwrap());
    assert_eq!(read("materials/house/wall.vmt").unwrap(), "plain");
    let roof = "materials/house/roof.vmt";
    assert_eq!(read(roof).unwrap(), "squeezed squeezed squeezed");
    assert_eq!(c.size(roof), Some(26));
    assert_eq!(c.origin(roof), Some(&Origin::Map("gm_house".into())));
    // Players don't have it, so it goes into the finished map.
    assert!(c.read_addon(roof).is_some());
}

#[test]
fn keeps_what_lies_next_to_a_map() {
    let f = Folder::new("beside");
    let addon = f.put(
        "a.gma",
        &gma(&[
            ("maps/gm_house.bsp", &house()),
            ("particles/storm.pcf", b"storm"),
            ("materials/effects/dust.vmt", b"SpriteCard { }"),
            ("materials/house/wall.vmt", b"beside"),
        ]),
    );
    let map = maps(&addon, &f.0).unwrap().remove(0);
    let zip = keep_addon(&map, &f.0.join("kept"), &GO).unwrap().unwrap();
    let mut c = Content::default();
    c.add_kept_file(&zip);
    assert_eq!(c.read("particles/storm.pcf").unwrap(), b"storm");
    assert_eq!(
        c.read("materials/effects/dust.vmt").unwrap(),
        b"SpriteCard { }"
    );
    // The map itself and what Brushwork can't use are left out.
    let data = fs::read(&zip).unwrap();
    assert!(!data.windows(4).any(|w| w == b"VBSP" || w == b".lua"));
    // What is inside the map goes first.
    c.add_kept_file(&keep(&map, &f.0.join("kept"), &GO).unwrap().unwrap());
    assert_ne!(c.read("materials/house/wall.vmt").unwrap(), b"beside");
    let left = fs::read_dir(f.0.join("kept")).unwrap().count();
    assert_eq!(left, 2);
    assert_eq!(
        c.origin("particles/storm.pcf"),
        Some(&content::Origin::Map("gm_house".into()))
    );
    // A map in a file of its own has nothing next to it.
    let alone = f.put("gm_house.bsp", &house());
    let map = maps(&alone, &f.0).unwrap().remove(0);
    assert_eq!(keep_addon(&map, &f.0.join("kept"), &GO).unwrap(), None);
}

#[test]
fn the_newest_map_goes_first() {
    let f = Folder::new("newest");
    let kept = f.0.join("kept");
    for (name, text) in [("gm_b", "old"), ("gm_a", "new")] {
        let map = f.put(
            &format!("{name}.bsp"),
            &bsp(&zip(&[("materials/x.vmt", text.as_bytes(), 0)])),
        );
        keep(&maps(&map, &f.0).unwrap()[0], &kept, &GO).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let mut c = Content::default();
    c.add_kept(&kept);
    assert_eq!(c.read("materials/x.vmt").unwrap(), b"new");
}

#[test]
fn damaged_files_are_refused() {
    let f = Folder::new("damaged");
    let kept = f.0.join("kept");
    let try_it = |name: &str, data: &[u8]| {
        let file = f.put(name, data);
        maps(&file, &f.0).and_then(|m| keep(&m[0], &kept, &GO))
    };
    let whole = house();
    assert!(try_it("a.bsp", b"hello").is_err());
    assert!(try_it("b.bsp", &whole[..whole.len() - 90]).is_err());
    assert!(try_it("c.gma", b"GMAD").is_err());
    assert!(try_it("d.gma", &gma(&[("lua/a.lua", b"x")])).is_err());
    let mut odd = whole.clone();
    let list = odd.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    odd[list] = b'X';
    assert!(try_it("e.bsp", &odd).is_err());
    assert_eq!(try_it("f.bsp", &bsp(b"")).unwrap(), None);
    let left = fs::read_dir(&kept).map_or(0, |d| d.count());
    assert_eq!(left, 0);
}

#[test]
fn finds_the_map_that_has_what_is_missing() {
    let f = Folder::new("find");
    let gmod = f.0.join("steamapps/common/GarrysMod");
    let one = bsp(&zip(&[("materials/house/wall.vmt", b"x", 0)]));
    f.put(
        "steamapps/common/GarrysMod/garrysmod/maps/gm_other.bsp",
        &one,
    );
    f.put(
        "steamapps/workshop/content/4000/123/a.gma",
        &gma(&[("maps/gm_house.bsp", &house())]),
    );
    let missing = [
        "materials//House/wall.vmt",
        "materials/house/roof.vmt",
        "models/no.mdl",
    ]
    .map(String::from);
    let look =
        |missing: &[String], name: &str| find::best(missing, name, &gmod, &f.0.join("cache"), &GO);
    let best = look(&missing, "anything").unwrap();
    assert_eq!((best.map.name.as_str(), best.has), ("gm_house", 2));
    // With as much in both, the name decides.
    for (open, found) in [("gm_house_d", "gm_house"), ("gm_other", "gm_other")] {
        assert_eq!(look(&missing[..1], open).unwrap().map.name, found);
    }
    assert_eq!(look(&missing[2..], "gm_house"), None);
}

#[test]
fn reads_links() {
    let n = |t: &str| steam::number(t);
    let right = Some("3833076181".to_string());
    assert_eq!(
        n("https://steamcommunity.com/sharedfiles/filedetails/?id=3833076181"),
        right
    );
    assert_eq!(
        n(" steamcommunity.com/workshop/filedetails/?l=german&id=3833076181#x "),
        right
    );
    assert_eq!(n("3833076181"), right);
    for wrong in [
        "",
        "gm_house",
        "https://steamcommunity.com/id/3833076181",
        "https://steamcommunity.com/sharedfiles/filedetails/?id=1+quit",
        "https://example.com/?id=3833076181",
    ] {
        assert_eq!(n(wrong), None, "{wrong}");
    }
}

#[test]
fn reads_what_steam_says() {
    let say = |more: &str| {
        steam::read(
            format!("{{\"response\":{{\"publishedfiledetails\":[{{{more}}}]}}}}").as_bytes(),
            "12345",
        )
    };
    let item = say(r#""result":1,"consumer_app_id":4000,"file_size":"172","title":"A map","preview_url":"https://x""#).unwrap();
    assert_eq!((item.title.as_str(), item.size), ("A map", 172));
    assert!(say(r#""result":9"#).unwrap_err().contains("private"));
    assert!(say(r#""result":1,"consumer_app_id":440,"file_size":"1""#)
        .unwrap_err()
        .contains("another game"));
    assert!(say(r#""result":1,"consumer_app_id":4000,"file_size":"0""#)
        .unwrap_err()
        .contains("collection"));
    assert!(steam::read(b"<html>", "1").is_err());
}

#[test]
fn a_changed_download_is_thrown_away() {
    let f = Folder::new("hash");
    let zip = f.put("tool.zip", b"abc");
    let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(tools::sha256(&zip).unwrap(), known);
    assert!(tools::SOURCE.check(&zip).is_err());
    assert!(!zip.exists());
}

/// Downloads both tools and a real map: about 250 MB.
#[test]
#[ignore]
fn opens_a_real_map() {
    let f = match std::env::var_os("BRUSHWORK_ONLINE") {
        Some(f) => PathBuf::from(f),
        None => return,
    };
    let (home, work) = (f.join("tools"), f.join("work"));
    let says = |what: &'static str| move |part: f64| println!("{what} {:.0}%", part * 100.0);
    let item = steam::look_up("3833076181", None, &work).unwrap();
    println!(
        "{} {} picture {:?}",
        item.title,
        item.size,
        item.picture.as_ref().map(String::len)
    );
    let cmd = tools::STEAM
        .get(&home, &work, &GO, &says("SteamCMD"))
        .unwrap();
    let addon = steam::download(&item, &cmd, &work.join("steam"), &GO, &says("map")).unwrap();
    let java = tools::SOURCE
        .get(&home, &work, &GO, &says("BSPSource"))
        .unwrap();
    let map: Inside = maps(&addon, &work).unwrap().remove(0);
    let kept = keep(&map, &f.join("kept"), &GO).unwrap();
    let opened = workshop::take_apart(&map, &java, &f.join("maps"), &work, &GO).unwrap();
    println!("{kept:?} {:?} {}", opened.file, opened.guarded);
    let data = fs::read(&opened.file).unwrap();
    let whole = |word: &[u8]| data.windows(word.len()).any(|w| w == word);
    assert!(whole(b"versioninfo") && whole(b"prop_static") && data.len() > 1_000_000);
    assert!(Path::new(&kept.unwrap()).is_file());
}
