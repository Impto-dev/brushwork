use build::{check::Level, install::install, log, map_name, Outcome, Settings, Step};
use content::Content;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::{env, fs};
use vmf::Document;

/// A room with one side per wall, a player start and a light. `missing` leaves out one wall.
fn room(missing: Option<usize>, extra: &str, material: &str) -> Document {
    let mut text = String::from(
        "world\n{\n\"id\" \"1\"\n\"classname\" \"worldspawn\"\n\"skyname\" \"painted\"\n",
    );
    let mut id = 2;
    for axis in 0..3 {
        for end in 0..2 {
            let (mut low, mut high) = ([-272.0; 3], [272.0; 3]);
            (low[axis], high[axis]) = if end == 0 {
                (-272.0, -256.0)
            } else {
                (256.0, 272.0)
            };
            if missing != Some(axis * 2 + end) {
                text += &block(low, high, material, &mut id);
            }
        }
    }
    text += "}\n";
    text += "entity\n{\n\"id\" \"500\"\n\"classname\" \"info_player_start\"\n\"origin\" \"0 0 -250\"\n}\n";
    text += extra;
    Document::parse(text.as_bytes()).unwrap()
}

const LIGHT: &str = "entity\n{\n\"id\" \"501\"\n\"classname\" \"light\"\n\"_light\" \"255 255 255 200\"\n\"origin\" \"0 0 100\"\n}\n";

fn block(l: [f64; 3], h: [f64; 3], material: &str, id: &mut u32) -> String {
    let planes = [
        (
            [l[0], h[1], h[2]],
            [h[0], h[1], h[2]],
            [h[0], l[1], h[2]],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [l[0], l[1], l[2]],
            [h[0], l[1], l[2]],
            [h[0], h[1], l[2]],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [l[0], h[1], h[2]],
            [l[0], l[1], h[2]],
            [l[0], l[1], l[2]],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [h[0], h[1], l[2]],
            [h[0], l[1], l[2]],
            [h[0], l[1], h[2]],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [h[0], h[1], h[2]],
            [l[0], h[1], h[2]],
            [l[0], h[1], l[2]],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [h[0], l[1], l[2]],
            [l[0], l[1], l[2]],
            [l[0], l[1], h[2]],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
    ];
    let p = |p: [f64; 3]| format!("({} {} {})", p[0], p[1], p[2]);
    let mut out = format!("solid\n{{\n\"id\" \"{id}\"\n");
    *id += 1;
    for (a, b, c, u, v) in planes {
        out += &format!("side\n{{\n\"id\" \"{id}\"\n\"plane\" \"{} {} {}\"\n\"material\" \"{material}\"\n\"uaxis\" \"{u}\"\n\"vaxis\" \"{v}\"\n\"lightmapscale\" \"16\"\n\"smoothing_groups\" \"0\"\n}}\n", p(a), p(b), p(c));
        *id += 1;
    }
    out + "}\n"
}

fn folder(name: &str) -> PathBuf {
    let f = env::temp_dir().join(format!("gme build {name} {}", std::process::id()));
    fs::create_dir_all(&f).unwrap();
    f
}

const WALL: &str = "dev/dev_measuregeneric01b";

fn compile(gmod: &Path, content: &Content, name: &str, map: &Document, anyway: bool) -> Outcome {
    compile_as(gmod, content, name, map, anyway, false)
}

fn compile_as(
    gmod: &Path,
    content: &Content,
    name: &str,
    map: &Document,
    anyway: bool,
    full: bool,
) -> Outcome {
    let f = folder(name);
    let s = Settings {
        gmod,
        folder: &f,
        name,
        full,
        anyway,
        solid: &HashSet::from(["func_door".to_string()]),
    };
    let steps = Mutex::new(Vec::new());
    let progress = |s: Step, n: u8| steps.lock().unwrap().push((s, n));
    let mut out = build::build(map, content, &s, &AtomicBool::new(false), &progress).unwrap();
    println!("{name}: {:#?} {:?}", out.problems, out.leak);
    // Keep what is needed, tidy up the rest.
    if let Some(m) = out.map.take() {
        assert!(steps.lock().unwrap().contains(&(Step::Shapes, 10)));
        fs::copy(&m, f.with_extension("bsp")).unwrap();
        out.map = Some(f.with_extension("bsp"));
    }
    fs::remove_dir_all(f).unwrap();
    out
}

/// Bytes in the light section of a finished map that are not zero.
fn light(map: &Path) -> usize {
    let d = fs::read(map).unwrap();
    let n = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize;
    let (at, len) = (n(8 + 16 * 8), n(12 + 16 * 8));
    d[at..at + len].iter().filter(|b| **b != 0).count()
}

/// Needs Garry's Mod, so it does nothing without it.
#[test]
fn the_games_compilers_work() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let c = Content::game(&gmod);
    let titles =
        |o: &Outcome| -> Vec<String> { o.problems.iter().map(|p| p.title.clone()).collect() };

    let good = compile(&gmod, &c, "good", &room(None, LIGHT, WALL), false);
    assert!(good.problems.is_empty() && good.leak.is_empty() && good.packed == 0);
    assert!(light(good.map.as_ref().unwrap()) > 1000);
    fs::remove_file(good.map.unwrap()).unwrap();

    let auto = "entity\n{\n\"id\" \"600\"\n\"classname\" \"logic_auto\"\n\"origin\" \"0 0 0\"\nconnections\n{\n\"OnMapSpawn\" \"hall,TurnOff,,0.5,-1\"\n}\n}\n";
    let lamp = LIGHT.replace("_light", "targetname\" \"hall\"\n\"_light");
    let map = room(None, &(lamp + auto), WALL);
    let linked = compile(&gmod, &c, "linked", &map, false);
    assert!(linked.problems.is_empty());
    // The only lamp in the room can be switched, and a quick build must light it too.
    assert!(light(linked.map.as_ref().unwrap()) > 1000);
    let data = fs::read(linked.map.as_ref().unwrap()).unwrap();
    let link = b"\"OnMapSpawn\" \"hall,TurnOff,,0.5,-1\"";
    assert!(data.windows(link.len()).any(|w| w == link));
    fs::remove_file(linked.map.unwrap()).unwrap();

    let best = compile_as(&gmod, &c, "best", &room(None, LIGHT, WALL), false, true);
    assert!(best.problems.is_empty() && light(best.map.as_ref().unwrap()) > 1000);
    fs::remove_file(best.map.unwrap()).unwrap();

    let f = folder("stopped");
    let s = Settings {
        gmod: &gmod,
        folder: &f,
        name: "stopped",
        full: false,
        anyway: false,
        solid: &HashSet::new(),
    };
    let map = room(None, LIGHT, WALL);
    let stopped = build::build(&map, &c, &s, &AtomicBool::new(true), &|_, _| {});
    assert_eq!(stopped.err().as_deref(), Some(build::STOPPED));
    fs::remove_dir_all(f).unwrap();

    // The first thing someone builds: a room with nothing in it.
    let text = String::from_utf8(room(None, "", WALL).to_bytes()).unwrap();
    let text = text.split("entity\n").next().unwrap();
    let bare = Document::parse(text.as_bytes()).unwrap();
    let bare = compile(&gmod, &c, "bare", &bare, false);
    assert_eq!(
        titles(&bare),
        ["There is no player start", "There are no lights"]
    );
    fs::remove_file(bare.map.unwrap()).unwrap();

    let map = room(Some(1), LIGHT, WALL);
    let leak = compile(&gmod, &c, "leak", &map, false);
    assert!(leak.map.is_none() && leak.leak.len() > 1);
    let p = &leak.problems[0];
    assert!(p.leak && p.level == Level::Stop && p.keys.len() == 1);
    assert!(map.find(p.keys[0]).unwrap().get("origin").is_some());
    let leak = compile(&gmod, &c, "leak", &map, true);
    fs::remove_file(leak.map.unwrap()).unwrap();

    let extra = format!(
        "{}{}{}",
        "entity\n{\n\"id\" \"600\"\n\"classname\" \"func_door\"\n}\n",
        "entity\n{\n\"id\" \"601\"\n\"classname\" \"prop_static\"\n\"model\" \"models/nope.mdl\"\n\"origin\" \"0 0 0\"\n}\n",
        "entity\n{\n\"id\" \"602\"\n\"classname\" \"prop_static\"\n\"model\" \"models/props_c17/oildrum001_explosive.mdl\"\n\"origin\" \"0 0 0\"\n}\n",
    );
    let bad = compile(
        &gmod,
        &c,
        "bad",
        &room(None, &extra, "Nope/Not_There"),
        false,
    );
    assert_eq!(
        titles(&bad),
        [
            "There are no lights",
            "func_door has no brushes",
            "Texture missing: nope/not_there",
            "Prop missing: nope.mdl",
            "Wrong kind for oildrum001_explosive.mdl",
        ]
    );
    assert!(bad.problems[1..].iter().all(|p| !p.keys.is_empty()));
    assert_eq!(bad.problems[2].keys.len(), 6);
    assert_eq!(light(bad.map.as_ref().unwrap()), 0, "shown fully bright");
    fs::remove_file(bad.map.unwrap()).unwrap();
}

#[test]
fn problems_are_seen_before_compiling() {
    let solid = HashSet::new();
    let see = |map: &Document| {
        let p = build::check::before(&scene::build(map), map, &solid, true);
        p.into_iter().map(|p| p.title).collect::<Vec<_>>()
    };
    assert!(see(&room(None, "", WALL)).is_empty());
    let empty = Document::parse(b"world\n{\n}\n").unwrap();
    assert_eq!(see(&empty), ["The map is empty"]);
    let text = String::from_utf8(room(None, "", WALL).to_bytes()).unwrap();
    let stuck = text.replace("0 0 -250", "260 0 -250");
    let stuck = Document::parse(stuck.as_bytes()).unwrap();
    assert_eq!(see(&stuck), ["A player start is inside a brush"]);
    let none =
        Document::parse(text.replace("info_player_start", "info_target").as_bytes()).unwrap();
    assert_eq!(see(&none), ["There is no player start"]);

    let button = |to: &str| {
        let mut out = String::from(
            "entity\n{\n\"id\" \"600\"\n\"classname\" \"logic_auto\"\nconnections\n{\n",
        );
        for to in to.split(' ') {
            out += &format!("\"OnMapSpawn\" \"{to},TurnOn,,0,-1\"\n");
        }
        out += "}\n}\n";
        let lamp = LIGHT.replace("_light", "targetname\" \"Hall_Lamp\"\n\"_light");
        see(&room(None, &(lamp + &out), WALL))
    };
    assert!(button("hall_lamp hall_* light !self").is_empty());
    let lost = button("hall_lmp hall_lamp hall_lmp yard_*");
    assert_eq!(lost, ["Nothing in the map is called hall_lmp, yard_*"]);
}

#[test]
fn compiler_messages_become_plain_words() {
    let map = room(None, LIGHT, WALL);
    let scene = scene::build(&map);
    let mut out = Vec::new();
    let text = "Brush 9: WARNING, microbrush\nBrush 16: WARNING, microbrush\nBrush 9, Side 3: bad\n\
                Too many faces in map, max = 65536\nWarning: odd thing\nWarning: odd thing\nfine: 1\n";
    log::read(text, &scene, &mut out);
    let short: Vec<_> = out
        .iter()
        .map(|p| (p.level, p.title.as_str(), p.keys.len()))
        .collect();
    assert_eq!(
        short,
        [
            (Level::Stop, "The map is too big or too detailed", 0),
            (Level::Warn, "A brush is too small", 2),
            (Level::Warn, "The compiler refused a brush", 1),
            (Level::Warn, "The compiler warned about something", 0),
        ]
    );
    assert_eq!(log::tenths(b"a\nBuilding: 0...1...2...3."), Some(2));
    assert_eq!(log::tenths(b"Building: 0...1\nnext"), None);
}

#[test]
fn a_map_that_is_not_ours_is_never_replaced() {
    let f = folder("install");
    let (maps, list, built) = (f.join("maps"), f.join("list.json"), f.join("built.bsp"));
    fs::create_dir_all(&maps).unwrap();
    fs::write(maps.join("gm_mine.bsp"), "theirs").unwrap();
    let put = |text: &str| {
        fs::write(&built, text).unwrap();
        install(&built, &maps, "gm_mine", &list).unwrap()
    };
    let read = |n: &str| fs::read_to_string(maps.join(n)).unwrap();
    assert_eq!(put("one"), "gm_mine_test");
    assert_eq!(put("second"), "gm_mine_test", "our own may be replaced");
    fs::write(maps.join("gm_mine_test.bsp"), "changed by hand").unwrap();
    assert_eq!(put("third"), "gm_mine_test2");
    let free = build::install::free_name(&maps, "gm_mine", &list).unwrap();
    assert_eq!(free, "gm_mine_test2", "known before it is built");
    assert_eq!(read("gm_mine.bsp"), "theirs");
    assert_eq!(read("gm_mine_test.bsp"), "changed by hand");
    assert_eq!(read("gm_mine_test2.bsp"), "third");
    assert_eq!(fs::read_dir(&maps).unwrap().count(), 3);
    fs::remove_dir_all(f).unwrap();
}

#[test]
fn names_are_safe() {
    let name = |p: &str| map_name(Some(Path::new(p)));
    assert_eq!(name("C:/My Maps/GM_Café; quit.vmf"), "gm_caf___quit");
    assert_eq!(name("äö.vmf"), "new_map");
    assert_eq!(map_name(None), "new_map");
}

/// Script shapes stand at odd angles, off the grid. The game must still take them.
#[test]
fn shapes_made_by_scripts_compile() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let c = Content::game(&gmod);
    let mut map = room(None, LIGHT, WALL);
    for (name, at, facing) in [
        ("spiral_stairs", [[-100.0, -100.0], [0.0, 0.0]], 45),
        ("arch", [[110.0, 60.0], [0.0, 0.0]], 30),
        ("fence", [[-200.0, 100.0], [30.0, 230.0]], 0),
        ("scatter_props", [[60.0, -230.0], [230.0, -90.0]], 0),
    ] {
        let code = script::BUILT_IN.iter().find(|b| b.0 == name).unwrap().1;
        let call = script::Call {
            at: at.map(|[x, y]| [x, y, -256.0]).to_vec(),
            values: [("Facing".to_string(), facing.into())].into(),
            ..Default::default()
        };
        let own = Content::game(&gmod);
        let models = move |path: &str| {
            let m = content::model::Model::load(&own, path, 0)?;
            Some(script::Model {
                low: 0.0,
                still: m.still,
                moves: m.moves,
            })
        };
        let game = script::Game {
            model: std::rc::Rc::new(models),
            texture: std::rc::Rc::new(|_| None),
            parts: std::rc::Rc::new(|_| None),
            settle: std::rc::Rc::new(|_, _, _| Err("Not here.".into())),
        };
        let done = script::run(code, &map, &call, game, false);
        map = done.unwrap_or_else(|p| panic!("{name}: {p}")).applied.map;
    }
    let out = compile(&gmod, &c, "scripts", &map, false);
    assert!(out.problems.is_empty() && out.leak.is_empty());
    let data = fs::read(out.map.as_ref().unwrap()).unwrap();
    let n = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    // Brushes, 12 bytes each: the room, stairs, arch and fence. None may be dropped.
    let brushes = scene::build(&map)
        .items
        .iter()
        .filter(|i| i.sides > 0)
        .count();
    assert!(brushes > 40 && n(12 + 18 * 16) / 12 >= brushes, "{brushes}");
    fs::remove_file(out.map.unwrap()).unwrap();
}

/// We say which models may be `prop_static`. The game's compiler has the last word.
#[test]
fn models_that_stand_still_are_taken_by_the_game() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let c = Content::game(&gmod);
    let names = c.list("models", ".mdl");
    let still = |name: &&String| {
        let m = content::model::Model::load(&c, &format!("models/{name}.mdl"), 0);
        m.is_some_and(|m| m.still)
    };
    let some = names.iter().filter(|n| n.starts_with("props")).step_by(9);
    let props = some.filter(still).enumerate().map(|(i, name)| {
        let id = 1000 + i;
        format!("entity\n{{\n\"id\" \"{id}\"\n\"classname\" \"prop_static\"\n\"model\" \"models/{name}.mdl\"\n\"origin\" \"0 0 0\"\n\"solid\" \"6\"\n}}\n")
    });
    let props: Vec<String> = props.collect();
    println!("{} models", props.len());
    assert!(props.len() > 50);
    let extra = LIGHT.to_string() + &props.concat();
    let out = compile(&gmod, &c, "still", &room(None, &extra, WALL), false);
    let wrong = |p: &&build::check::Problem| p.title.contains("Wrong kind");
    assert_eq!(out.problems.iter().filter(wrong).count(), 0);
    fs::remove_file(out.map.unwrap()).unwrap();
}

#[test]
fn only_too_many_joins_are_left_open() {
    let limit = "FixTjuncs...\nToo many t-junctions to fix up! (3762 prims, max 32768 :: 65553 indices, max 65536)\n";
    assert!(log::too_many_joins(limit));
    assert!(log::too_many_joins(
        "Edge with too many vertices due to t-junctions.  Max 256 verts along an edge!"
    ));
    assert!(!log::too_many_joins("FixTjuncs...\nPutBrushes...\n"));
    assert_eq!(log::open_joins().level, Level::Warn);
}

#[test]
fn forgotten_folders_do_not_spoil_a_finished_map() {
    let end = "\nOpen find handle: C:\\a\\*.*\nFound 1 unclosed file find handles at shutdown! Something is leaking! Check the debug log.\n\n";
    assert!(log::finished_anyway(&format!(
        "Writing a.bsp\n0 seconds elapsed{end}"
    )));
    assert!(!log::finished_anyway(&format!("Brush 12: bad{end}")));
    assert!(log::finished_anyway(&format!("1 second elapsed{end}")));
    assert!(!log::finished_anyway("0 seconds elapsed\n"));
}

/// A zip that is not squeezed, as maps have.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut data, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let size = (text.len() as u32).to_le_bytes();
        let name_len = (name.len() as u16).to_le_bytes();
        let start = (data.len() as u32).to_le_bytes();
        data.extend(
            [
                b"PK\x03\x04",
                &[0; 14][..],
                &size,
                &size,
                &name_len,
                &[0; 2],
            ]
            .concat(),
        );
        data.extend([name.as_bytes(), text].concat());
        list.extend(
            [
                b"PK\x01\x02",
                &[0; 16][..],
                &size,
                &size,
                &name_len,
                &[0; 12],
            ]
            .concat(),
        );
        list.extend([&start, name.as_bytes()].concat());
    }
    let (from, size) = (data.len() as u32, list.len() as u32);
    data.extend(list);
    data.extend([b"PK\x05\x06", &[0; 8][..]].concat());
    data.extend([size.to_le_bytes(), from.to_le_bytes()].concat());
    data.extend([0; 2]);
    data
}

#[test]
fn what_came_inside_another_map_goes_along() {
    let Some(gmod) = content::find_gmod() else {
        return;
    };
    let mut c = Content::game(&gmod);
    let f = folder("kept");
    let texture = c.read("materials/brick/brickwall001a.vtf").unwrap();
    let kept = zip(&[
        (
            "materials/brushwork_test/wall.vmt",
            b"LightmappedGeneric { $basetexture brushwork_test/wall $bottommaterial brushwork_test/below }",
        ),
        ("materials/brushwork_test/wall.vtf", &texture),
        ("sound/brushwork_test/hum.wav", b"RIFF"),
        ("materials/brushwork_test/unused.vmt", b"Unused { }"),
        (
            "scripts/soundscapes_gm_old.txt",
            b"old.cave { playlooping { wave brushwork_test/drip.wav } }",
        ),
        ("sound/brushwork_test/drip.wav", b"RIFF"),
        (
            "particles/old.pcf",
            b"<!-- dmx encoding binary 2 format pcf 1 -->\n\0\x01\0DmeParticleSystemDefinition\0\x01\0\0\0\0\0old_fog\x000123456789abcdef\0\0\0\0brushwork_test/fog.vmt\0",
        ),
        ("materials/brushwork_test/fog.vmt", b"SpriteCard { }"),
        ("materials/brushwork_test/below.vmt", b"Water { }"),
        ("materials/brushwork_test/line.vmt", b"UnlitGeneric { }"),
        ("materials/skybox/brushwork_testft.vmt", b"Sky { }"),
    ]);
    fs::write(f.join("gm_old.12345678.zip"), kept).unwrap();
    c.add_kept(&f);
    let sound = "entity\n{\n\"id\" \"600\"\n\"classname\" \"ambient_generic\"\n\"message\" \"brushwork_test/hum.wav\"\n\"origin\" \"0 0 0\"\n}\n";
    let more = "entity { \"id\" \"601\" \"classname\" \"env_soundscape\" \"soundscape\" \"Old.Cave\" \"radius\" \"128\" \"origin\" \"0 0 0\" }
entity { \"id\" \"602\" \"classname\" \"info_particle_system\" \"effect_name\" \"old_fog\" \"origin\" \"0 0 0\" }\n";
    let extra = LIGHT.to_string() + sound + more;
    let extra = extra + "entity { \"id\" \"603\" \"classname\" \"infodecal\" \"texture\" \"brushwork_test/line\" \"origin\" \"0 0 0\" }\n";
    let mut map = room(None, &extra, "brushwork_test/wall");
    map.section_mut("world").set("skyname", "brushwork_test");
    let out = compile(&gmod, &c, "carried", &map, false);
    let file = out.map.unwrap();
    let data = fs::read(&file).unwrap();
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    // Part 40 of a map holds its files.
    let (start, len) = (word(8 + 40 * 16), word(12 + 40 * 16));
    let pack = content::Pack::zip(&file, start.into(), len.into()).unwrap();
    for name in ["wall.vmt", "wall.vtf"] {
        assert!(
            pack.has(&format!("materials/brushwork_test/{name}")),
            "{name}"
        );
    }
    for name in [
        "sound/brushwork_test/hum.wav",
        "sound/brushwork_test/drip.wav",
        "particles/old.pcf",
        "materials/brushwork_test/fog.vmt",
        "materials/brushwork_test/below.vmt",
        "materials/brushwork_test/line.vmt",
        "materials/skybox/brushwork_testft.vmt",
    ] {
        assert!(pack.has(name), "{name}");
    }
    // The game looks for these two under the new name of the map.
    let whole = String::from_utf8_lossy(&data);
    for text in [
        "maps/carried_particles.txt",
        "\"particles/old.pcf\"",
        "scripts/soundscapes_carried.txt",
        "old.cave {",
    ] {
        assert!(whole.contains(text), "{text}");
    }
    assert!(!pack.has("materials/brushwork_test/unused.vmt"));
    fs::remove_file(file).unwrap();
    fs::remove_dir_all(f).unwrap();
}

/// What you only put out of sight is in the game, a wall as well as a lamp.
#[test]
fn hidden_things_are_built_unless_you_say_so() {
    let mut map = room(None, LIGHT, WALL);
    let items = scene::build(&map).items;
    for id in ["2", "501"] {
        let key = items.iter().find(|i| i.id == id).unwrap().key;
        assert_eq!(map.hide(key), Some(true));
    }
    // As it comes back from the file.
    let mut map = Document::parse(&map.to_bytes()).unwrap();
    let open = |map: &Document| build::leak::is_open(map, &|_| false);
    assert_eq!(build::room::look(&map).counts[0].used, {
        let plain = build::room::look(&room(None, LIGHT, WALL));
        plain.counts[0].used
    });
    assert!(!open(&map));
    let gmod = content::find_gmod();
    let c = gmod.as_deref().map(Content::game).unwrap_or_default();
    if let Some(gmod) = &gmod {
        let built = compile(gmod, &c, "unseen", &map, false);
        assert!(built.problems.is_empty() && built.leak.is_empty());
        assert!(light(built.map.as_ref().unwrap()) > 1000);
        fs::remove_file(built.map.unwrap()).unwrap();
    }
    map.leave_hidden_out(true);
    assert!(open(&map));
    if let Some(gmod) = &gmod {
        let built = compile(gmod, &c, "leftout", &map, false);
        assert!(built.map.is_none() && built.problems.iter().any(|p| p.leak));
    }
}
